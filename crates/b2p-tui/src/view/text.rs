//! Text helpers shared by the views: making untrusted text safe to draw, and
//! wrapping it to a width measured in terminal columns.

use ratatui::text::Line;

use crate::input::is_bidi_control;

/// Width of `text` in terminal columns: wide characters count for two.
pub(super) fn width(text: &str) -> usize {
    Line::from(text).width()
}

/// Make text from a Bug Tracker safe to draw.
///
/// A Comment can contain escape sequences or other control characters that
/// would corrupt the terminal, and characters that reverse the direction of
/// the text around them: they become a visible `�`. A tab becomes four
/// spaces; line and paragraph separators become newlines; newlines are kept
/// for [`wrap`] to handle.
pub(super) fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push('\n'),
            '\t' => out.push_str("    "),
            '\r' => {}
            '\u{2028}' | '\u{2029}' => out.push('\n'),
            c if c.is_control() || is_bidi_control(c) => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}

/// Make a one-line field (a summary, a name) safe to draw.
pub(super) fn one_line(text: &str) -> String {
    sanitize(text).replace('\n', " ")
}

/// Break `text` into lines of at most `max_width` columns.
///
/// Newlines are kept (a blank line stays blank), words are never split
/// unless one alone is wider than a line, and the result is never empty.
/// `max_width` below 1 is treated as 1.
pub(super) fn wrap(text: &str, max_width: usize) -> Vec<String> {
    let max_width = max_width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut line_width = 0;
        for word in paragraph.split_whitespace() {
            let word_width = width(word);
            if word_width > max_width {
                // Flush, then cut the long word into full lines.
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                let mut pieces = split_word(word, max_width);
                line = pieces.pop().unwrap_or_default();
                line_width = width(&line);
                lines.extend(pieces);
            } else if line.is_empty() {
                line.push_str(word);
                line_width = word_width;
            } else if line_width + 1 + word_width <= max_width {
                line.push(' ');
                line.push_str(word);
                line_width += 1 + word_width;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
                line_width = word_width;
            }
        }
        lines.push(line);
    }
    lines
}

/// Cut a word into pieces of at most `max_width` columns.
fn split_word(word: &str, max_width: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut piece_width = 0;
    for c in word.chars() {
        let w = width(c.encode_utf8(&mut [0; 4]));
        if piece_width + w > max_width && !piece.is_empty() {
            pieces.push(std::mem::take(&mut piece));
            piece_width = 0;
        }
        piece.push(c);
        piece_width += w;
    }
    pieces.push(piece);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_one_line() {
        assert_eq!(wrap("hello world", 20), ["hello world"]);
    }

    #[test]
    fn words_wrap_greedily() {
        assert_eq!(
            wrap("the quick brown fox jumps", 10),
            ["the quick", "brown fox", "jumps"]
        );
    }

    #[test]
    fn newlines_and_blank_lines_are_kept() {
        assert_eq!(wrap("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(wrap("", 10), [""]);
    }

    #[test]
    fn extra_spaces_collapse() {
        assert_eq!(wrap("  a    b  ", 10), ["a b"]);
    }

    #[test]
    fn a_word_longer_than_a_line_is_cut() {
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("ab abcdefghij c", 4), ["ab", "abcd", "efgh", "ij c"]);
    }

    #[test]
    fn wide_characters_count_for_two_columns() {
        // Each of these characters is 2 columns wide.
        assert_eq!(wrap("日本語日本語", 6), ["日本語", "日本語"]);
        assert!(wrap("日本語 日本語", 6).iter().all(|l| width(l) <= 6));
    }

    #[test]
    fn a_zero_width_is_treated_as_one() {
        assert_eq!(wrap("ab", 0), ["a", "b"]);
    }

    #[test]
    fn no_line_is_ever_wider_than_requested() {
        let text = "Zażółć gęślą jaźń — ünïcödé 🚀 中文 العربية \
                    averyveryverylongwordwithoutanyspaces end";
        for w in 1..40 {
            assert!(wrap(text, w).iter().all(|l| width(l) <= w.max(2)));
        }
    }

    #[test]
    fn control_characters_are_made_visible_and_harmless() {
        let hostile = "ok\u{1b}[31mred\u{7}\u{0}\ttab\r\nnext";
        let clean = sanitize(hostile);
        assert!(!clean.chars().any(|c| c.is_control() && c != '\n'));
        assert_eq!(clean, "ok\u{fffd}[31mred\u{fffd}\u{fffd}    tab\nnext");
    }

    #[test]
    fn text_direction_overrides_cannot_reorder_what_is_shown() {
        // "evil.txt" followed by an override that would show it as "txt.live".
        let hostile = "invoice\u{202e}fdp.exe\u{202c} \u{2066}x\u{2069}";
        let clean = sanitize(hostile);
        assert_eq!(clean, "invoice\u{fffd}fdp.exe\u{fffd} \u{fffd}x\u{fffd}");
        assert!(!clean.chars().any(is_bidi_control));
        // Real right-to-left text is untouched.
        assert_eq!(sanitize("שלום العربية"), "שלום العربية");
    }

    #[test]
    fn line_and_paragraph_separators_become_newlines() {
        assert_eq!(sanitize("a\u{2028}b\u{2029}c"), "a\nb\nc");
        assert_eq!(one_line("a\u{2028}b"), "a b");
    }

    #[test]
    fn one_line_fields_never_contain_a_newline() {
        assert_eq!(one_line("a\nb\u{1b}c"), "a b\u{fffd}c");
    }
}

//! [`TextInput`]: a text field with a cursor, on one line or on several.

use std::cell::Cell;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// The longest text a one-line field accepts, in characters.
const MAX_CHARS: usize = 512;

/// The longest text a multi-line field accepts, in characters.
const MAX_CHARS_MULTILINE: usize = 20_000;

/// Is `c` one of the Unicode characters that change the direction of the
/// text around them (the embeddings, overrides and isolates)? A terminal
/// obeys them, so a hostile text can use them to make what is shown differ
/// from what is there (`txt.exe` shown as `exe.txt`).
#[must_use]
pub fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Display width of one character.
fn char_width(c: char) -> usize {
    Span::raw(c.to_string()).width()
}

fn cursor_style() -> Style {
    Style::new()
        .bg(Color::Rgb(0x30, 0xBA, 0x78))
        .fg(Color::Black)
}

/// A text field, on one line by default. The cursor is a byte index that
/// always sits on a character boundary, so every operation is safe on any
/// Unicode text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    cursor: usize,
    multiline: bool,
    /// Columns a row may use when the view wraps the text; zero means the
    /// lines are not wrapped. Set by the view that draws the field.
    wrap: Cell<usize>,
}

impl TextInput {
    /// An empty field.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty field that takes several lines: Enter starts a new line,
    /// Up and Down move between lines, Home and End stay on the line.
    #[must_use]
    pub fn multiline() -> Self {
        Self {
            multiline: true,
            ..Self::default()
        }
    }

    /// Whether the field takes several lines.
    #[must_use]
    pub const fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// The whole text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text before the cursor, to compute where to draw it.
    #[must_use]
    pub fn before_cursor(&self) -> &str {
        &self.text[..self.cursor]
    }

    /// Is the field empty?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Insert `c` at the cursor. Control characters, the characters that
    /// change the text direction, and anything beyond the length limit are
    /// ignored.
    pub fn insert(&mut self, c: char) {
        let limit = if self.multiline {
            MAX_CHARS_MULTILINE
        } else {
            MAX_CHARS
        };
        if (c.is_control() && !(self.multiline && c == '\n'))
            || is_bidi_control(c)
            || self.text.chars().count() >= limit
        {
            return;
        }
        self.text.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }

    /// Delete the character before the cursor.
    pub fn backspace(&mut self) {
        if let Some(start) = self.previous_boundary() {
            self.text.replace_range(start..self.cursor, "");
            self.cursor = start;
        }
    }

    /// Delete the character under the cursor.
    pub fn delete(&mut self) {
        if let Some(end) = self.next_boundary() {
            self.text.replace_range(self.cursor..end, "");
        }
    }

    /// Move the cursor one character left.
    pub fn left(&mut self) {
        if let Some(start) = self.previous_boundary() {
            self.cursor = start;
        }
    }

    /// Move the cursor one character right.
    pub fn right(&mut self) {
        if let Some(end) = self.next_boundary() {
            self.cursor = end;
        }
    }

    /// Move the cursor to the start of its line.
    pub fn home(&mut self) {
        self.cursor = self.line_start();
    }

    /// Move the cursor to the end of its line.
    pub fn end(&mut self) {
        self.cursor = self.line_end();
    }

    /// Tell the field how many columns a row has, so that long lines are
    /// wrapped the same way when drawn and when the cursor moves.
    pub fn set_wrap_width(&self, columns: usize) {
        self.wrap.set(columns);
    }

    /// The rows the text is shown on: byte ranges, and whether the row is
    /// the last one of its line. A line longer than the wrap width is cut
    /// into several rows.
    fn rows(&self) -> Vec<(usize, usize, bool)> {
        let wrap = self.wrap.get();
        let mut rows = Vec::new();
        let mut offset = 0;
        for line in self.text.split('\n') {
            let line_end = offset + line.len();
            if wrap == 0 || line.is_empty() {
                rows.push((offset, line_end, true));
            } else {
                let (mut start, mut used) = (offset, 0);
                for (i, c) in line.char_indices() {
                    let at = offset + i;
                    let width = char_width(c);
                    if used + width > wrap && at > start {
                        rows.push((start, at, false));
                        (start, used) = (at, 0);
                    }
                    used += width;
                }
                rows.push((start, line_end, true));
            }
            offset = line_end + 1;
        }
        rows
    }

    /// The index of the row the cursor is on.
    fn cursor_row(&self, rows: &[(usize, usize, bool)]) -> usize {
        rows.iter()
            .position(|&(_, end, last)| {
                self.cursor < end || (self.cursor == end && last)
            })
            .unwrap_or(rows.len().saturating_sub(1))
    }

    /// The byte index `column` columns into `row`, or its end.
    fn at_column(&self, row: (usize, usize, bool), column: usize) -> usize {
        let (start, end, last) = row;
        let mut used = 0;
        let mut final_start = start;
        for (i, c) in self.text[start..end].char_indices() {
            if used >= column {
                return start + i;
            }
            used += char_width(c);
            final_start = start + i;
        }
        // Past the text: the end, but not the start of the next row.
        if last { end } else { final_start }
    }

    fn move_rows(&mut self, down: bool) {
        let rows = self.rows();
        let at = self.cursor_row(&rows);
        let target = if down {
            if at + 1 >= rows.len() {
                return;
            }
            at + 1
        } else {
            if at == 0 {
                return;
            }
            at - 1
        };
        let column = Line::from(&self.text[rows[at].0..self.cursor]).width();
        self.cursor = self.at_column(rows[target], column);
    }

    /// Move the cursor one row up, keeping its column when it can.
    pub fn up(&mut self) {
        self.move_rows(false);
    }

    /// Move the cursor one row down, keeping its column when it can.
    pub fn down(&mut self) {
        self.move_rows(true);
    }

    /// Start a new line at the cursor (multi-line fields only).
    pub fn newline(&mut self) {
        self.insert('\n');
    }

    /// The (row, display column) of the cursor, both from zero. A long
    /// line is several rows once the wrap width is set.
    #[must_use]
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let rows = self.rows();
        let at = self.cursor_row(&rows);
        let start = rows[at].0;
        (at, Line::from(&self.text[start..self.cursor]).width())
    }

    /// The text as rows, the cursor drawn when `focused`.
    #[must_use]
    pub fn lines(&self, focused: bool) -> Vec<Line<'static>> {
        let rows = self.rows();
        let on = self.cursor_row(&rows);
        rows.iter()
            .enumerate()
            .map(|(n, &(start, end, _))| {
                let row = &self.text[start..end];
                if !focused || n != on {
                    return Line::from(row.to_owned());
                }
                let at = self.cursor - start;
                let mut spans = Vec::new();
                if at > 0 {
                    spans.push(Span::raw(row[..at].to_owned()));
                }
                if let Some(c) = row[at..].chars().next() {
                    spans.push(Span::styled(c.to_string(), cursor_style()));
                    spans.push(Span::raw(row[at + c.len_utf8()..].to_owned()));
                } else {
                    spans.push(Span::styled(
                        "█",
                        Style::new().fg(Color::Rgb(0x30, 0xBA, 0x78)),
                    ));
                }
                Line::from(spans)
            })
            .collect()
    }

    /// Remove all the text.
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// Delete from the cursor to the end of the line (Ctrl-K).
    pub fn kill_to_end(&mut self) {
        let end = self.line_end();
        self.text.replace_range(self.cursor..end, "");
    }

    /// Byte index of the cursor.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Display width of the text before the cursor.
    #[must_use]
    pub fn cursor_width(&self) -> usize {
        Line::from(self.before_cursor()).width()
    }

    /// The character currently under the cursor, if not at the end.
    #[must_use]
    pub fn char_under_cursor(&self) -> Option<char> {
        self.text[self.cursor..].chars().next()
    }

    /// The text after the character under the cursor.
    #[must_use]
    pub fn after_cursor(&self) -> &str {
        if let Some(next) = self.next_boundary() {
            &self.text[next..]
        } else {
            ""
        }
    }

    /// Render the text and the cursor as styled spans.
    ///
    /// When `focused` is true, the character under the cursor is drawn with an
    /// inverted highlight (or a block cursor `█` at the end), showing the
    /// exact editing position as the Maintainer moves with the arrow keys.
    #[must_use]
    pub fn spans(&self, focused: bool) -> Vec<Span<'static>> {
        let before = self.before_cursor().to_owned();
        if !focused {
            return vec![Span::raw(self.text.clone())];
        }
        let mut spans = Vec::new();
        if !before.is_empty() {
            spans.push(Span::raw(before));
        }
        if let Some(c) = self.char_under_cursor() {
            spans.push(Span::styled(c.to_string(), cursor_style()));
            let after = self.after_cursor().to_owned();
            if !after.is_empty() {
                spans.push(Span::raw(after));
            }
        } else {
            spans.push(Span::styled(
                "█",
                Style::new().fg(Color::Rgb(0x30, 0xBA, 0x78)),
            ));
        }
        spans
    }

    /// Process standard editing keys.
    pub fn on_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char(c) if !ctrl => self.insert(c),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Left => self.left(),
            KeyCode::Right => self.right(),
            KeyCode::Enter if self.multiline && !ctrl => self.newline(),
            KeyCode::Up if self.multiline => self.up(),
            KeyCode::Down if self.multiline => self.down(),
            KeyCode::Home => self.home(),
            KeyCode::End => self.end(),
            KeyCode::Char('u') if ctrl => self.clear(),
            KeyCode::Char('k') if ctrl => self.kill_to_end(),
            KeyCode::Char('a') if ctrl => self.home(),
            KeyCode::Char('e') if ctrl => self.end(),
            _ => {}
        }
    }

    /// Replace all content with `text` and place the cursor at the end of
    /// the text.
    pub fn set_text(&mut self, text: &str) {
        self.clear();
        for c in text.chars() {
            self.insert(c);
        }
    }

    /// Byte index where the cursor's line starts.
    fn line_start(&self) -> usize {
        self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1)
    }

    /// Byte index where the cursor's line ends.
    fn line_end(&self) -> usize {
        self.text[self.cursor..]
            .find('\n')
            .map_or(self.text.len(), |i| self.cursor + i)
    }

    /// Byte index of the character before the cursor, if any.
    fn previous_boundary(&self) -> Option<usize> {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
    }

    /// Byte index just after the character under the cursor, if any.
    fn next_boundary(&self) -> Option<usize> {
        self.text[self.cursor..]
            .chars()
            .next()
            .map(|c| self.cursor + c.len_utf8())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(text: &str) -> TextInput {
        let mut input = TextInput::new();
        text.chars().for_each(|c| input.insert(c));
        input
    }

    #[test]
    fn typing_appends_and_moves_the_cursor() {
        let i = input("curl");
        assert_eq!((i.text(), i.before_cursor()), ("curl", "curl"));
    }

    #[test]
    fn editing_in_the_middle() {
        let mut i = input("bsc#12");
        i.left();
        i.left();
        i.insert('X');
        assert_eq!((i.text(), i.before_cursor()), ("bsc#X12", "bsc#X"));
        i.backspace();
        i.delete();
        assert_eq!(i.text(), "bsc#2");
    }

    #[test]
    fn multibyte_characters_are_edited_whole() {
        let mut i = input("é日🐛a");
        i.left();
        i.left();
        assert_eq!(i.before_cursor(), "é日");
        i.backspace();
        assert_eq!(i.text(), "é🐛a");
        i.delete();
        assert_eq!(i.text(), "éa");
        i.home();
        i.delete();
        assert_eq!(i.text(), "a");
    }

    #[test]
    fn the_ends_are_safe() {
        let mut i = TextInput::new();
        i.backspace();
        i.delete();
        i.left();
        i.right();
        assert!(i.is_empty());
        i.insert('a');
        i.right();
        i.delete();
        i.home();
        i.backspace();
        assert_eq!(i.text(), "a");
    }

    #[test]
    fn home_end_and_clear() {
        let mut i = input("abc");
        i.home();
        assert_eq!(i.before_cursor(), "");
        i.end();
        assert_eq!(i.before_cursor(), "abc");
        i.clear();
        assert!(i.is_empty() && i.before_cursor().is_empty());
    }

    #[test]
    fn direction_overrides_are_ignored_but_ordinary_rtl_text_is_not() {
        let i = input("a\u{202e}b\u{2066}c\u{202a}d\u{2069}e");
        assert_eq!(i.text(), "abcde");
        // Arabic and Hebrew letters are text, and are kept.
        assert_eq!(input("שלום العربية").text(), "שלום العربية");
        assert!(is_bidi_control('\u{202e}') && !is_bidi_control('א'));
    }

    #[test]
    fn control_characters_and_overlong_text_are_ignored() {
        let mut i = input("a\tb\n\u{1b}c");
        assert_eq!(i.text(), "abc");
        for _ in 0..1000 {
            i.insert('x');
        }
        assert_eq!(i.text().chars().count(), MAX_CHARS);
    }

    fn lines(text: &str) -> TextInput {
        let mut input = TextInput::multiline();
        text.chars().for_each(|c| {
            if c == '\n' {
                input.newline();
            } else {
                input.insert(c);
            }
        });
        input
    }

    #[test]
    fn a_one_line_field_ignores_a_new_line() {
        let mut i = TextInput::new();
        i.insert('a');
        i.newline();
        i.on_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(i.text(), "a");
    }

    #[test]
    fn enter_starts_a_line_and_the_cursor_follows() {
        let mut i = lines("one\ntwo");
        assert_eq!(i.cursor_line_col(), (1, 3));
        i.on_key(KeyEvent::from(KeyCode::Enter));
        i.insert('x');
        assert_eq!(i.text(), "one\ntwo\nx");
        assert_eq!(i.cursor_line_col(), (2, 1));
    }

    #[test]
    fn up_and_down_keep_the_column_when_they_can() {
        let mut i = lines("abcdef\nab\nabcd");
        i.up();
        assert_eq!(i.cursor_line_col(), (1, 2));
        i.up();
        assert_eq!(i.cursor_line_col(), (0, 2));
        i.up();
        assert_eq!(i.cursor_line_col(), (0, 2));
        i.down();
        i.down();
        assert_eq!(i.cursor_line_col(), (2, 2));
        i.down();
        assert_eq!(i.cursor_line_col(), (2, 2));
    }

    #[test]
    fn home_end_and_kill_stay_on_the_line() {
        let mut i = lines("one\ntwo three\nfour");
        i.up();
        i.home();
        assert_eq!(i.cursor_line_col(), (1, 0));
        i.end();
        assert_eq!(i.cursor_line_col(), (1, 9));
        i.home();
        i.right();
        i.right();
        i.right();
        i.right();
        i.kill_to_end();
        assert_eq!(i.text(), "one\ntwo \nfour");
    }

    #[test]
    fn the_cursor_is_drawn_on_its_own_line_only() {
        let mut i = lines("ab\ncd");
        i.up();
        let lines = i.lines(true);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].spans.iter().any(|s| s.content == "█"));
        assert!(lines[1].spans.iter().all(|s| s.content != "█"));
        assert_eq!(i.lines(false)[1].to_string(), "cd");
    }

    #[test]
    fn multibyte_lines_move_by_character() {
        let mut i = lines("日本語\n🐛a");
        i.up();
        assert_eq!(i.cursor_line_col().0, 0);
        i.end();
        i.down();
        assert_eq!(i.text()[..i.cursor()].chars().last(), Some('a'));
    }

    #[test]
    fn a_long_line_is_moved_through_row_by_row_with_one_cursor() {
        let mut i = lines("aaaaaaaaaa\nbbbb");
        i.set_wrap_width(4);
        // "aaaa" "aaaa" "aa" "bbbb"
        assert_eq!(i.lines(false).len(), 4);
        assert_eq!(i.cursor_line_col(), (3, 4));
        i.up();
        assert_eq!(i.cursor_line_col(), (2, 2));
        i.up();
        assert_eq!(i.cursor_line_col(), (1, 2));
        i.up();
        assert_eq!(i.cursor_line_col(), (0, 2));
        i.up();
        assert_eq!(i.cursor_line_col(), (0, 2));
        i.down();
        i.down();
        i.down();
        assert_eq!(i.cursor_line_col(), (3, 2));
        // Exactly one cursor is drawn, whatever the row.
        for _ in 0..3 {
            i.up();
            let drawn = i
                .lines(true)
                .iter()
                .flat_map(|l| l.spans.iter())
                .filter(|s| s.style.bg.is_some() || s.content == "█")
                .count();
            assert_eq!(drawn, 1);
        }
    }

    #[test]
    fn a_row_cut_in_the_middle_never_puts_the_cursor_on_the_next_row() {
        let mut i = lines("abcdefgh");
        i.set_wrap_width(4);
        i.home();
        i.right();
        i.right();
        i.right();
        i.right();
        assert_eq!(i.cursor_line_col(), (1, 0));
        i.up();
        i.end();
        assert!(i.cursor_line_col().0 <= 1);
    }
}

//! [`TextInput`]: a single-line text field with a cursor.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// The longest text the field accepts, in characters.
const MAX_CHARS: usize = 512;

/// Is `c` one of the Unicode characters that change the direction of the
/// text around them (the embeddings, overrides and isolates)? A terminal
/// obeys them, so a hostile text can use them to make what is shown differ
/// from what is there (`txt.exe` shown as `exe.txt`).
#[must_use]
pub fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A single-line text field. The cursor is a byte index that always sits on
/// a character boundary, so every operation is safe on any Unicode text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    cursor: usize,
}

impl TextInput {
    /// An empty field.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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
        if c.is_control()
            || is_bidi_control(c)
            || self.text.chars().count() >= MAX_CHARS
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

    /// Move the cursor to the start.
    pub fn home(&mut self) {
        self.cursor = 0;
    }

    /// Move the cursor to the end.
    pub fn end(&mut self) {
        self.cursor = self.text.len();
    }

    /// Remove all the text.
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// Delete from the cursor to the end of the line (Ctrl-K).
    pub fn kill_to_end(&mut self) {
        self.text.truncate(self.cursor);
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
            spans.push(Span::styled(
                c.to_string(),
                Style::new()
                    .bg(Color::Rgb(0x30, 0xBA, 0x78))
                    .fg(Color::Black),
            ));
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
            KeyCode::Home => self.home(),
            KeyCode::End => self.end(),
            KeyCode::Char('u') if ctrl => self.clear(),
            KeyCode::Char('k') if ctrl => self.kill_to_end(),
            KeyCode::Char('a') if ctrl => self.home(),
            KeyCode::Char('e') if ctrl => self.end(),
            _ => {}
        }
    }

    /// Replace all content with `text` and place the cursor at the end.
    pub fn set_text(&mut self, text: &str) {
        self.clear();
        for c in text.chars() {
            self.insert(c);
        }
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
}

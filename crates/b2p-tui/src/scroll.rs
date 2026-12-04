//! [`Scroller`]: the position of a scrollable text, shared by the screens
//! that scroll by lines and pages (the details and the help).

use std::cell::Cell;

use crate::keymap::Action;

/// The height assumed before the first draw: a plain terminal page.
const DEFAULT_VIEWPORT: u16 = 11;

/// A scroll position and the height of the window it was last drawn in.
///
/// The position is set by [`Scroller::apply`] from key presses and clamped by
/// [`Scroller::fit`] when the view draws, because only the view knows how
/// long the content is. The cells let the view do this through a shared
/// reference: it is a cache of what was drawn, not part of the logic.
#[derive(Debug, Clone)]
pub struct Scroller {
    offset: Cell<u16>,
    viewport: Cell<u16>,
}

impl Default for Scroller {
    fn default() -> Self {
        Self::new()
    }
}

impl Scroller {
    /// A scroller at the top.
    #[must_use]
    pub fn new() -> Self {
        Self {
            offset: Cell::new(0),
            viewport: Cell::new(DEFAULT_VIEWPORT),
        }
    }

    /// The first line shown.
    #[must_use]
    pub fn offset(&self) -> u16 {
        self.offset.get()
    }

    /// How many lines the window showed when it was last drawn.
    #[must_use]
    pub fn viewport(&self) -> u16 {
        self.viewport.get()
    }

    /// How far a page moves: the window minus one line, so that the last
    /// line of a page is the first of the next and none is skipped.
    #[must_use]
    pub fn page(&self) -> u16 {
        self.viewport.get().saturating_sub(1).max(1)
    }

    /// Reset the scroll position back to the top.
    pub fn reset(&self) {
        self.offset.set(0);
    }

    /// Move for one of the scrolling actions; `false` for any other action.
    pub fn apply(&self, action: Action) -> bool {
        let now = self.offset.get();
        let next = match action {
            Action::Up => now.saturating_sub(1),
            Action::Down => now.saturating_add(1),
            Action::PageUp => now.saturating_sub(self.page()),
            Action::PageDown => now.saturating_add(self.page()),
            Action::Top => 0,
            // `fit` clamps this to the end of the content.
            Action::Bottom => u16::MAX,
            _ => return false,
        };
        self.offset.set(next);
        true
    }

    /// Record a draw of `content` lines in a window of `height` lines: clamp
    /// the position to the content and return it. Scrolling back from the
    /// end therefore moves at once, instead of first undoing an overshoot.
    pub fn fit(&self, content: usize, height: u16) -> u16 {
        self.viewport.set(height);
        let hidden = content.saturating_sub(usize::from(height));
        let max = u16::try_from(hidden).unwrap_or(u16::MAX);
        let offset = self.offset.get().min(max);
        self.offset.set(offset);
        offset
    }

    /// Scroll so that `start..end` is visible in the viewport.
    pub fn reveal(&self, start: u16, end: u16) {
        let now = self.offset.get();
        let viewport = self.viewport.get();
        if start < now || end > now.saturating_add(viewport) {
            self.offset.set(start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_scrolls_to_make_range_visible() {
        let s = Scroller::new();
        s.fit(100, 20);
        assert_eq!(s.offset(), 0);

        s.reveal(5, 15);
        assert_eq!(s.offset(), 0);

        s.reveal(25, 35);
        assert_eq!(s.offset(), 25);

        s.reveal(5, 15);
        assert_eq!(s.offset(), 5);
    }

    #[test]
    fn it_starts_at_the_top_with_a_default_page() {
        let s = Scroller::new();
        assert_eq!((s.offset(), s.viewport(), s.page()), (0, 11, 10));
    }

    #[test]
    fn lines_pages_and_ends() {
        let s = Scroller::new();
        assert!(s.apply(Action::Down) && s.apply(Action::Down));
        assert_eq!(s.offset(), 2);
        assert!(s.apply(Action::Up));
        assert_eq!(s.offset(), 1);
        assert!(s.apply(Action::PageDown));
        assert_eq!(s.offset(), 11);
        assert!(s.apply(Action::PageUp));
        assert_eq!(s.offset(), 1);
        assert!(s.apply(Action::Bottom));
        assert_eq!(s.offset(), u16::MAX);
        assert!(s.apply(Action::Top));
        assert_eq!(s.offset(), 0);
    }

    #[test]
    fn it_never_goes_above_the_top_or_wraps_at_the_bottom() {
        let s = Scroller::new();
        s.apply(Action::Up);
        s.apply(Action::PageUp);
        assert_eq!(s.offset(), 0);
        s.apply(Action::Bottom);
        s.apply(Action::Down);
        s.apply(Action::PageDown);
        assert_eq!(s.offset(), u16::MAX);
    }

    #[test]
    fn other_actions_are_not_scrolling() {
        let s = Scroller::new();
        for action in [Action::Quit, Action::Back, Action::Open, Action::Help] {
            assert!(!s.apply(action), "{action:?}");
        }
        assert_eq!(s.offset(), 0);
    }

    #[test]
    fn fit_clamps_to_the_content_and_remembers_the_window() {
        let s = Scroller::new();
        s.apply(Action::Bottom);
        assert_eq!(s.fit(30, 10), 20);
        assert_eq!((s.offset(), s.viewport()), (20, 10));
        // Scrolling back from the end moves at once.
        s.apply(Action::Up);
        assert_eq!(s.fit(30, 10), 19);
        // Content that fits needs no scrolling.
        assert_eq!(s.fit(5, 10), 0);
    }

    #[test]
    fn a_page_is_one_line_shorter_than_the_window_and_never_zero() {
        let s = Scroller::new();
        s.fit(100, 9);
        assert_eq!(s.page(), 8);
        s.fit(100, 1);
        assert_eq!(s.page(), 1);
        s.fit(100, 0);
        assert_eq!(s.page(), 1);
    }
}

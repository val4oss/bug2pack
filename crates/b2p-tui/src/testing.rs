//! Helpers for testing views against Ratatui's `TestBackend`.
//!
//! A view test renders into an in-memory terminal of a fixed size and
//! compares the text with a snapshot stored under `snapshots/` (see
//! `docs/TESTING.md`). Colours and styles are not part of the snapshot.

use ratatui::backend::TestBackend;
use ratatui::{Frame, Terminal};

/// Render `draw` into a `width` x `height` terminal and return the screen as
/// text, one quoted line per row so that trailing spaces stay visible.
///
/// Always use a fixed size so that snapshots are reproducible.
pub(crate) fn render(
    width: u16,
    height: u16,
    draw: impl FnOnce(&mut Frame),
) -> String {
    // `TestBackend` cannot fail: its error type is `Infallible`, so these
    // `Ok` patterns always match.
    let Ok(mut terminal) = Terminal::new(TestBackend::new(width, height));
    let Ok(_) = terminal.draw(draw);
    terminal.backend().to_string()
}

#[cfg(test)]
mod tests {
    use ratatui::widgets::{Block, Paragraph};

    use super::*;

    /// Example view test: the pattern every view will follow. It renders a
    /// stand-in widget; real views replace it from Slice 1 on.
    #[test]
    fn example_view_snapshot() {
        let screen = render(24, 4, |frame| {
            let view = Paragraph::new("Hello, b2p")
                .block(Block::bordered().title("Example"));
            frame.render_widget(view, frame.area());
        });
        insta::assert_snapshot!(screen);
    }

    #[test]
    fn render_uses_exactly_the_requested_size() {
        let screen = render(10, 3, |_| {});
        assert_eq!(screen.lines().count(), 3);
    }
}

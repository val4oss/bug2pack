//! Helpers for testing views against Ratatui's `TestBackend`.
//!
//! A view test renders into an in-memory terminal of a fixed size and
//! compares the text with a snapshot stored under `snapshots/` (see
//! `docs/TESTING.md`). Colours and styles are not part of the snapshot.

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{App, AppHandle, TrackerRegistry};
use b2p_fake::FakeBugTracker;
use ratatui::backend::TestBackend;
use ratatui::{Frame, Terminal};

/// An application backed by the bundled fake data, for tests. Must be
/// called inside a Tokio runtime.
pub(crate) fn test_handle() -> AppHandle {
    let registry = TrackerRegistry::new()
        .with(Tracker::Bugzilla, Arc::new(FakeBugTracker::bundled()));
    AppHandle::spawn(App::new(Arc::new(registry), Tracker::Bugzilla))
}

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
    if width == 0 || height == 0 {
        // `TestBackend`'s text output cannot handle an empty screen.
        return String::new();
    }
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

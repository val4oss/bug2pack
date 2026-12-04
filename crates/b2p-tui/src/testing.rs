//! Helpers for testing views against Ratatui's `TestBackend`.
//!
//! A view test renders into an in-memory terminal of a fixed size and
//! compares the text with a snapshot stored under `snapshots/` (see
//! `docs/TESTING.md`). Colours and styles are not part of the snapshot.

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{App, AppHandle, BuildServiceRegistry, Command, TrackerRegistry};
use b2p_fake::{FakeBugTracker, FakeBuildService};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Position;
use ratatui::{Frame, Terminal};

use crate::model::Model;
use crate::update::{Msg, update};

/// An application backed by the bundled fake data, for tests.
pub(crate) fn test_app() -> App {
    test_app_with(FakeBugTracker::bundled())
}

/// An application backed by `tracker`, for tests that slow it down or make
/// it fail.
pub(crate) fn test_app_with(tracker: FakeBugTracker) -> App {
    let registry =
        TrackerRegistry::new().with(Tracker::Bugzilla, Arc::new(tracker));
    let annotations = Arc::new(b2p_fake::InMemoryAnnotationStore::new());
    let build_services = Arc::new(
        BuildServiceRegistry::new()
            .with("obs", Arc::new(FakeBuildService::bundled("obs")))
            .with("ibs", Arc::new(FakeBuildService::bundled("ibs"))),
    );
    App::new(Arc::new(registry), annotations, Tracker::Bugzilla)
        .with_build_services(build_services)
}

/// [`test_app`] running behind a handle. Must be called inside a Tokio
/// runtime.
pub(crate) fn test_handle() -> AppHandle {
    AppHandle::spawn(test_app())
}

/// A key press without modifiers.
pub(crate) fn press(code: KeyCode) -> Msg {
    Msg::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Type `text` into the model, one key press per character.
pub(crate) fn type_text(model: &mut Model, text: &str) {
    for c in text.chars() {
        update(model, press(KeyCode::Char(c)));
    }
}

/// Search for `text` against the fake data, as the event loop would, and
/// return the model together with the commands the answer triggered.
pub(crate) async fn searched(text: &str) -> (Model, Vec<Command>) {
    let mut model = typed(text);
    let command = update(&mut model, press(KeyCode::Enter)).remove(0);
    let event = test_app().handle(command).await;
    let follow_up = update(&mut model, Msg::App(event));
    (model, follow_up)
}

/// Answer every `OpenBug` command with the fake data, feeding the events
/// back to the model.
pub(crate) async fn answer_all(model: &mut Model, commands: Vec<Command>) {
    for command in commands {
        let event = test_app().handle(command).await;
        update(model, Msg::App(event));
    }
}

/// A model with `text` typed in the search box.
pub(crate) fn typed(text: &str) -> Model {
    let mut model = Model::new();
    type_text(&mut model, text);
    model
}

/// The cells (symbols and colours) after drawing, to test what a text
/// snapshot cannot show.
pub(crate) fn buffer_after(
    width: u16,
    height: u16,
    draw: impl FnOnce(&mut Frame),
) -> Buffer {
    let Ok(mut terminal) = Terminal::new(TestBackend::new(width, height));
    let Ok(_) = terminal.draw(draw);
    terminal.backend().buffer().clone()
}

/// The key presses that type `text`.
pub(crate) fn typing(text: &str) -> Vec<Msg> {
    text.chars().map(|c| press(KeyCode::Char(c))).collect()
}

/// Play `msgs` as the event loop would, against `app`: every command that
/// a key or an answer triggers is run, and its answer fed back, until
/// nothing is left to send.
pub(crate) async fn drive_with(
    app: &App,
    model: &mut Model,
    msgs: impl IntoIterator<Item = Msg>,
) {
    for msg in msgs {
        let mut pending = update(model, msg);
        while let Some(command) = pending.pop() {
            let event = app.handle(command).await;
            pending.extend(update(model, Msg::App(event)));
        }
    }
}

/// [`drive_with`] on the bundled fake data.
pub(crate) async fn drive(
    model: &mut Model,
    msgs: impl IntoIterator<Item = Msg>,
) {
    drive_with(&test_app(), model, msgs).await;
}

/// Assert what must hold of the model after any sequence of messages.
///
/// These are the promises the views rely on: a screen has its data, the
/// selection is inside the list, exactly one row is selected, a hidden panel
/// never has the focus. A key sequence that breaks one is a bug even when
/// nothing panics.
pub(crate) fn check_invariants(model: &Model) {
    use crate::model::Screen;
    use crate::results::{DisplayRow, Panel};

    match model.screen() {
        Screen::Results => assert!(model.results.is_some(), "no results"),
        Screen::Details => assert!(model.details.is_some(), "no details"),
        Screen::Search | Screen::Groups | Screen::Packages => {}
    }
    if let Some(details) = &model.details {
        assert_eq!(details.bug_id, details.fallback.id);
    }
    let Some(r) = &model.results else {
        return;
    };
    assert!(r.len() <= r.total(), "more Bugs listed than found");
    assert!(r.selected() < r.len().max(1), "selection out of the list");
    assert_eq!(r.selected_hit().is_some(), !r.is_empty());

    let rows = r.display_rows();
    let bugs = rows
        .iter()
        .filter(|row| matches!(row, DisplayRow::Bug { .. }));
    assert_eq!(bugs.count(), r.len(), "a Bug is missing from the rows");
    let selected = rows
        .iter()
        .filter(|row| matches!(row, DisplayRow::Bug { selected: true, .. }))
        .count();
    assert_eq!(selected, usize::from(!r.is_empty()), "selected rows");
    // A heading is never last, and never followed by another heading.
    for pair in rows.windows(2) {
        let both = matches!(pair[0], DisplayRow::Group { .. })
            && matches!(pair[1], DisplayRow::Group { .. });
        assert!(!both, "two headings in a row");
    }
    assert!(!matches!(rows.last(), Some(DisplayRow::Group { .. })));

    assert!(r.show_list || r.show_preview, "both panels are hidden");
    match r.focus {
        Panel::List => assert!(r.show_list, "focus on the hidden list"),
        Panel::Preview => assert!(r.show_preview, "focus on a hidden preview"),
    }
    if r.filtering {
        assert!(r.show_list, "filtering without the list");
    }
}

/// Where the terminal cursor ends up after drawing.
pub(crate) fn cursor_after(
    width: u16,
    height: u16,
    draw: impl FnOnce(&mut Frame),
) -> Position {
    let Ok(mut terminal) = Terminal::new(TestBackend::new(width, height));
    let Ok(_) = terminal.draw(draw);
    let Ok(position) = terminal.get_cursor_position();
    position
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

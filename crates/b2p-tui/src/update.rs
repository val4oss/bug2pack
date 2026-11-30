//! The only place where the [`Model`] changes (the Update of the Elm
//! architecture). A pure function: it does no I/O, it returns the
//! [`Command`]s the caller must send to the application.

use b2p_app::domain::SearchQuery;
use b2p_app::{Command, Event, SearchOutcome};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};

use crate::keymap::Action;
use crate::model::{Model, Notice, Screen};

/// Something that happened: input from the terminal or an answer from the
/// application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// A key was pressed.
    Key(KeyEvent),
    /// The application answered a command.
    App(Event),
}

/// Apply `msg` to the model; return the commands to send.
pub fn update(model: &mut Model, msg: Msg) -> Vec<Command> {
    match msg {
        Msg::Key(key) => on_key(model, key),
        Msg::App(event) => {
            on_app_event(model, event);
            Vec::new()
        }
    }
}

fn on_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    // Terminals that report key releases would otherwise act twice.
    if key.kind != KeyEventKind::Press {
        return Vec::new();
    }
    // A notice lasts until the next key press.
    model.notice = None;
    match model.screen() {
        Screen::Search => on_search_key(model, key),
    }
}

/// Keys on the search screen. The box always has the focus, so printable
/// keys are typed (`q` types a `q`); only then do editing keys and, last,
/// the key bindings apply.
fn on_search_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let input = &mut model.search.input;
    match key.code {
        KeyCode::Char(c) if !ctrl && !alt => input.insert(c),
        KeyCode::Char('u') if ctrl => input.clear(),
        KeyCode::Char('a') if ctrl => input.home(),
        KeyCode::Char('e') if ctrl => input.end(),
        KeyCode::Left => input.left(),
        KeyCode::Right => input.right(),
        KeyCode::Home => input.home(),
        KeyCode::End => input.end(),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete(),
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.back(),
            Some(Action::Open) => return submit_search(model),
            _ => {}
        },
    }
    Vec::new()
}

/// Send the search box content to the application.
fn submit_search(model: &mut Model) -> Vec<Command> {
    let text = model.search.input.text().trim().to_owned();
    if SearchQuery::classify(&text, model.default_tracker).is_none() {
        model.notice =
            Some(Notice::info("Type a Bug ID, an email or keywords first"));
        return Vec::new();
    }
    // A new request replaces a pending one: the old answer will be ignored.
    let id = model.next_request_id();
    model.search.pending = Some(id);
    vec![Command::Search { id, input: text }]
}

fn on_app_event(model: &mut Model, event: Event) {
    match event {
        Event::SearchDone { id, result } => {
            if model.search.pending != Some(id) {
                return; // superseded by a newer search
            }
            model.search.pending = None;
            match result {
                Ok(outcome) => {
                    model.notice = Some(Notice::info(describe(&outcome)));
                    model.search.last = Some(outcome);
                }
                Err(e) => model.notice = Some(Notice::error(e.to_string())),
            }
        }
        // Opening a Bug from the list comes with the details view.
        Event::BugLoaded { .. } => {}
    }
}

/// One line telling what a finished search found.
fn describe(outcome: &SearchOutcome) -> String {
    match outcome {
        SearchOutcome::Bug(bug) => {
            format!("Opened {}: {}", bug.id, bug.summary)
        }
        SearchOutcome::Hits(found) => {
            let n = found.hits.len();
            let mut text =
                format!("{n} {} found", if n == 1 { "Bug" } else { "Bugs" });
            if !found.unavailable.is_empty() {
                let names: Vec<String> = found
                    .unavailable
                    .iter()
                    .map(|(tracker, _)| tracker.to_string())
                    .collect();
                text.push_str(&format!(" ({} unavailable)", names.join(", ")));
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::{AppError, SearchHits};

    use super::*;
    use crate::model::NoticeKind;
    use crate::testing::{press, test_app, type_text, typed};

    fn ctrl(c: char) -> Msg {
        Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }

    fn text(model: &Model) -> &str {
        model.search.input.text()
    }

    /// Run a command through the real use cases on the fake data, and feed
    /// the answer back to the model, as the event loop does.
    async fn answer(model: &mut Model, command: Command) {
        let event = test_app().handle(command).await;
        assert!(update(model, Msg::App(event)).is_empty());
    }

    // --- typing and editing ------------------------------------------

    #[test]
    fn printable_keys_are_typed_even_when_they_are_bindings() {
        let mut model = Model::new();
        type_text(&mut model, "q?jk/r:");
        assert_eq!(text(&model), "q?jk/r:");
        assert!(!model.should_quit);
    }

    #[test]
    fn editing_keys_edit_the_box() {
        let mut model = typed("bsc#12");
        update(&mut model, press(KeyCode::Left));
        update(&mut model, press(KeyCode::Backspace));
        assert_eq!(text(&model), "bsc#2");
        update(&mut model, press(KeyCode::Home));
        update(&mut model, press(KeyCode::Delete));
        assert_eq!(text(&model), "sc#2");
        update(&mut model, press(KeyCode::End));
        update(&mut model, press(KeyCode::Char('!')));
        assert_eq!(text(&model), "sc#2!");
        update(&mut model, ctrl('a'));
        type_text(&mut model, ">");
        assert_eq!(text(&model), ">sc#2!");
        update(&mut model, ctrl('e'));
        type_text(&mut model, "<");
        assert_eq!(text(&model), ">sc#2!<");
        update(&mut model, ctrl('u'));
        assert_eq!(text(&model), "");
    }

    #[test]
    fn other_keys_change_nothing() {
        let mut model = typed("abc");
        update(&mut model, press(KeyCode::F(5)));
        update(&mut model, press(KeyCode::Tab));
        let alt_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT);
        update(&mut model, Msg::Key(alt_x));
        assert_eq!(text(&model), "abc");
        assert!(!model.should_quit);
    }

    #[test]
    fn key_releases_are_ignored() {
        let mut model = Model::new();
        let mut release = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        update(&mut model, Msg::Key(release));
        assert_eq!(text(&model), "");
    }

    // --- leaving -----------------------------------------------------

    #[test]
    fn esc_leaves_from_the_first_screen() {
        let mut model = typed("abc");
        update(&mut model, press(KeyCode::Esc));
        assert!(model.should_quit);
    }

    #[test]
    fn ctrl_c_always_quits() {
        let mut model = typed("abc");
        update(&mut model, ctrl('c'));
        assert!(model.should_quit);
    }

    // --- searching ---------------------------------------------------

    #[test]
    fn enter_on_a_blank_box_only_explains() {
        let mut model = typed("   ");
        let commands = update(&mut model, press(KeyCode::Enter));
        assert!(commands.is_empty() && model.search.pending.is_none());
        assert!(model.notice.is_some_and(|n| n.kind == NoticeKind::Info));
    }

    #[test]
    fn enter_sends_a_search_and_waits_for_the_answer() {
        let mut model = typed("  curl crash ");
        let commands = update(&mut model, press(KeyCode::Enter));
        let [Command::Search { id, input }] = commands.as_slice() else {
            panic!("expected one search, got {commands:?}");
        };
        assert_eq!(input, "curl crash");
        assert_eq!(model.search.pending, Some(*id));
    }

    #[test]
    fn a_newer_search_supersedes_the_pending_one() {
        let mut model = typed("curl");
        let first = update(&mut model, press(KeyCode::Enter));
        let second = update(&mut model, press(KeyCode::Enter));
        let (Command::Search { id: old, .. }, Command::Search { id: new, .. }) =
            (&first[0], &second[0])
        else {
            panic!("expected searches");
        };
        assert_ne!(old, new);

        // The answer to the old request is ignored...
        let stale = Event::SearchDone {
            id: *old,
            result: Err(AppError::InvalidInput("old".into())),
        };
        update(&mut model, Msg::App(stale));
        assert_eq!(model.search.pending, Some(*new));
        assert!(model.notice.is_none());

        // ...the answer to the new one is applied.
        let fresh = Event::SearchDone {
            id: *new,
            result: Err(AppError::InvalidInput("new".into())),
        };
        update(&mut model, Msg::App(fresh));
        assert_eq!(model.search.pending, None);
        assert!(model.notice.is_some_and(|n| n.text.contains("new")));
    }

    #[tokio::test]
    async fn a_bug_id_opens_the_bug() {
        let mut model = typed("boo#1000001");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        answer(&mut model, command).await;

        let notice = model.notice.clone().unwrap();
        assert_eq!(notice.kind, NoticeKind::Info);
        assert!(notice.text.starts_with("Opened bsc#1000001: curl:"));
        assert!(matches!(model.search.last, Some(SearchOutcome::Bug(_))));
        assert_eq!(model.search.pending, None);
    }

    #[tokio::test]
    async fn keywords_list_the_matching_bugs() {
        let mut model = typed("curl");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        answer(&mut model, command).await;

        let Some(SearchOutcome::Hits(found)) = &model.search.last else {
            panic!("expected hits");
        };
        let n = found.hits.len();
        assert!(n > 1);
        let expected = format!("{n} Bugs found");
        assert_eq!(model.notice, Some(Notice::info(expected)));
    }

    #[tokio::test]
    async fn an_email_lists_bugs_with_their_roles() {
        let mut model = typed("alice@example.com");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        answer(&mut model, command).await;

        let Some(SearchOutcome::Hits(found)) = &model.search.last else {
            panic!("expected hits");
        };
        assert!(found.hits.iter().all(|h| !h.roles.is_empty()));
    }

    #[tokio::test]
    async fn a_failed_search_shows_an_error_and_keeps_the_text() {
        let mut model = typed("bsc#1000098");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        answer(&mut model, command).await;

        assert_eq!(model.notice, Some(Notice::error("bsc#1000098 not found")));
        assert_eq!(text(&model), "bsc#1000098");
        assert_eq!(model.search.pending, None);
    }

    #[test]
    fn unavailable_trackers_are_named_in_the_summary() {
        let found = SearchHits {
            hits: Vec::new(),
            unavailable: vec![(
                b2p_app::domain::Tracker::Jira,
                AppError::NoTracker(b2p_app::domain::Tracker::Jira),
            )],
        };
        assert_eq!(
            describe(&SearchOutcome::Hits(found)),
            "0 Bugs found (jsc unavailable)"
        );
    }

    #[test]
    fn a_notice_lasts_until_the_next_key() {
        let mut model = typed(" ");
        update(&mut model, press(KeyCode::Enter));
        assert!(model.notice.is_some());
        update(&mut model, press(KeyCode::Char('a')));
        assert!(model.notice.is_none());
    }

    /// Tiny deterministic generator (an LCG): no `rand` dependency needed.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            let n = u64::try_from(items.len()).unwrap_or(1);
            let i = usize::try_from(self.next() % n).unwrap_or(0);
            items[i]
        }
    }

    /// Plan, Slice 1: no panic on any key in any view. Feeds long random key
    /// sequences, drawing the screen at several sizes along the way.
    #[test]
    fn random_key_sequences_never_panic() {
        use crate::testing::render;
        use crate::view::view;

        let codes = [
            KeyCode::Char('j'),
            KeyCode::Char('k'),
            KeyCode::Char('g'),
            KeyCode::Char('G'),
            KeyCode::Char('/'),
            KeyCode::Char('?'),
            KeyCode::Char(':'),
            KeyCode::Char('r'),
            KeyCode::Char('é'),
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Tab,
            KeyCode::BackTab,
            KeyCode::Backspace,
            KeyCode::Delete,
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageUp,
            KeyCode::PageDown,
            KeyCode::F(5),
            KeyCode::Char('q'),
            KeyCode::Null,
        ];
        let mods = [
            KeyModifiers::NONE,
            KeyModifiers::SHIFT,
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ];
        let sizes = [(80, 24), (20, 5), (1, 1), (120, 3)];

        let mut rng = Lcg(42);
        let mut model = Model::new();
        for step in 0..20_000 {
            let key = KeyEvent::new(rng.pick(&codes), rng.pick(&mods));
            update(&mut model, Msg::Key(key));
            if step % 97 == 0 {
                let (w, h) = rng.pick(&sizes);
                render(w, h, |f| view(&model, f));
            }
            if model.should_quit {
                model = Model::new();
            }
        }
    }
}

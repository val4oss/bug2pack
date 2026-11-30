//! The only place where the [`Model`] changes (the Update of the Elm
//! architecture). A pure function: it does no I/O, it returns the
//! [`Command`]s the caller must send to the application.

use b2p_app::{Command, Event};
use ratatui::crossterm::event::{KeyEvent, KeyEventKind};

use crate::keymap::Action;
use crate::model::Model;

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
        Msg::App(_) => Vec::new(),
    }
}

fn on_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    // Terminals that report key releases would otherwise act twice.
    if key.kind != KeyEventKind::Press {
        return Vec::new();
    }
    match model.keymap.action(key) {
        Some(Action::Quit) => model.should_quit = true,
        Some(Action::Back) => model.back(),
        _ => {}
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    use super::*;

    fn press(code: KeyCode) -> Msg {
        Msg::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn q_and_esc_leave_from_the_first_screen() {
        for code in [KeyCode::Char('q'), KeyCode::Esc] {
            let mut model = Model::new();
            assert!(update(&mut model, press(code)).is_empty());
            assert!(model.should_quit);
        }
    }

    #[test]
    fn ctrl_c_always_quits() {
        let mut model = Model::new();
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        update(&mut model, Msg::Key(ctrl_c));
        assert!(model.should_quit);
    }

    #[test]
    fn unbound_keys_change_nothing() {
        let mut model = Model::new();
        update(&mut model, press(KeyCode::Char('x')));
        assert!(!model.should_quit);
    }

    #[test]
    fn key_releases_are_ignored() {
        let mut model = Model::new();
        let mut release = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        update(&mut model, Msg::Key(release));
        assert!(!model.should_quit);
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

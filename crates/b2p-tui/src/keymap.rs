//! Key bindings: which key triggers which [`Action`].
//!
//! The bindings are data in a table, so they can be remapped from
//! `config.toml` later (Slice 2) without touching the views.

use std::collections::HashMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Something the Maintainer can ask for, independent of the key used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Leave the application from anywhere.
    Quit,
    /// Go back one screen; on the first screen, leave the application.
    Back,
    /// Move the selection up.
    Up,
    /// Move the selection down.
    Down,
    /// Move a page up.
    PageUp,
    /// Move a page down.
    PageDown,
    /// Jump to the first item.
    Top,
    /// Jump to the last item.
    Bottom,
    /// Open the selected item.
    Open,
    /// Filter the displayed list.
    Filter,
    /// Show the help.
    Help,
    /// Re-fetch what is displayed.
    Refresh,
    /// Move the focus to the other panel.
    NextPanel,
    /// Sort by the next column.
    Sort,
    /// Reverse the sort order.
    ReverseSort,
    /// Split the list by the next field.
    SplitBy,
    /// Remove the split of the list.
    ClearSplit,
    /// Show or hide the preview panel.
    TogglePreview,
    /// Show or hide the list panel.
    ToggleList,
    /// Select the next Bug, whichever panel has the focus.
    NextBug,
    /// Select the previous Bug, whichever panel has the focus.
    PrevBug,
    /// Manage Tags on the selected Bug.
    Tag,
    /// Manage Notes on the selected Bug.
    Note,
    /// Manage Package Links on the selected Bug.
    Link,
    /// Update the selected Bug: fields, CC, Needinfo, Comment.
    Update,
    /// Add a Comment to the selected Bug.
    Comment,
    /// Switch to Search screen (tab 1).
    TabSearch,
    /// Switch to Results screen (tab 2).
    TabResults,
    /// Switch to Packages screen (tab 3).
    TabPackages,
    /// Accept a suggested Package Link (`L`).
    AcceptSuggestion,
    /// Add a Tracked Package (`a`).
    AddPackage,
    /// Remove a Tracked Package (`d`).
    RemovePackage,
}

impl Action {
    /// Every action, for the help and for tests that check all of them.
    pub const ALL: [Self; 32] = [
        Self::Quit,
        Self::Back,
        Self::Up,
        Self::Down,
        Self::PageUp,
        Self::PageDown,
        Self::Top,
        Self::Bottom,
        Self::Open,
        Self::Filter,
        Self::Help,
        Self::Refresh,
        Self::NextPanel,
        Self::Sort,
        Self::ReverseSort,
        Self::SplitBy,
        Self::ClearSplit,
        Self::TogglePreview,
        Self::ToggleList,
        Self::NextBug,
        Self::PrevBug,
        Self::Tag,
        Self::Note,
        Self::Link,
        Self::Update,
        Self::Comment,
        Self::TabSearch,
        Self::TabResults,
        Self::TabPackages,
        Self::AcceptSuggestion,
        Self::AddPackage,
        Self::RemovePackage,
    ];
}

/// The table of key bindings.
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: HashMap<(KeyCode, KeyModifiers), Action>,
}

impl Keymap {
    /// The default bindings of the TDD: vim keys and arrow keys together.
    ///
    /// `:` is deliberately unbound: it is reserved for the command palette.
    #[must_use]
    pub fn standard() -> Self {
        let mut keymap = Self {
            bindings: HashMap::new(),
        };
        let none = KeyModifiers::NONE;
        let keys = [
            (KeyCode::Char('j'), Action::Down),
            (KeyCode::Down, Action::Down),
            (KeyCode::Char('k'), Action::Up),
            (KeyCode::Up, Action::Up),
            (KeyCode::PageUp, Action::PageUp),
            (KeyCode::PageDown, Action::PageDown),
            (KeyCode::Char('g'), Action::Top),
            (KeyCode::Home, Action::Top),
            (KeyCode::Char('G'), Action::Bottom),
            (KeyCode::End, Action::Bottom),
            (KeyCode::Char('/'), Action::Filter),
            (KeyCode::Char('?'), Action::Help),
            (KeyCode::F(1), Action::Help),
            (KeyCode::Enter, Action::Open),
            (KeyCode::Esc, Action::Back),
            (KeyCode::Char('q'), Action::Back),
            (KeyCode::Char('r'), Action::Refresh),
            (KeyCode::Tab, Action::NextPanel),
            (KeyCode::Char('s'), Action::Sort),
            (KeyCode::Char('S'), Action::ReverseSort),
            (KeyCode::Char('b'), Action::SplitBy),
            (KeyCode::Char('B'), Action::ClearSplit),
            (KeyCode::Char('p'), Action::TogglePreview),
            (KeyCode::Char('P'), Action::ToggleList),
            (KeyCode::Char(']'), Action::NextBug),
            (KeyCode::Char('['), Action::PrevBug),
            (KeyCode::Char('t'), Action::Tag),
            (KeyCode::Char('n'), Action::Note),
            (KeyCode::Char('l'), Action::Link),
            (KeyCode::Char('u'), Action::Update),
            (KeyCode::Char('c'), Action::Comment),
            (KeyCode::F(5), Action::Refresh),
            (KeyCode::Char('1'), Action::TabSearch),
            (KeyCode::Char('2'), Action::TabResults),
            (KeyCode::Char('3'), Action::TabPackages),
            (KeyCode::Char('L'), Action::AcceptSuggestion),
            (KeyCode::Char('a'), Action::AddPackage),
            (KeyCode::Char('d'), Action::RemovePackage),
        ];
        for (code, action) in keys {
            keymap.bind(code, none, action);
        }
        keymap.bind(KeyCode::Char('c'), KeyModifiers::CONTROL, Action::Quit);
        keymap
    }

    /// Bind a key to an action, replacing any previous binding of that key.
    pub fn bind(
        &mut self,
        code: KeyCode,
        modifiers: KeyModifiers,
        action: Action,
    ) {
        self.bindings.insert(normalise(code, modifiers), action);
    }

    /// The keys bound to `action`, as they are written in the help: the
    /// characters first, then the named keys, each group in alphabetical
    /// order, so that the list is the same on every run.
    #[must_use]
    pub fn keys(&self, action: Action) -> Vec<String> {
        let mut keys: Vec<(bool, String)> = self
            .bindings
            .iter()
            .filter(|(_, bound)| **bound == action)
            .map(|((code, modifiers), _)| {
                let named =
                    !matches!(code, KeyCode::Char(_)) || !modifiers.is_empty();
                (named, key_name(*code, *modifiers))
            })
            .collect();
        keys.sort();
        keys.into_iter().map(|(_, name)| name).collect()
    }

    /// The action bound to `key`, if any.
    #[must_use]
    pub fn action(&self, key: KeyEvent) -> Option<Action> {
        self.bindings
            .get(&normalise(key.code, key.modifiers))
            .copied()
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::standard()
    }
}

/// How a key is written in the help: `j`, `Enter`, `↓`, `Ctrl-C`.
#[must_use]
pub fn key_name(code: KeyCode, modifiers: KeyModifiers) -> String {
    let base = match code {
        KeyCode::Char(' ') => "Space".to_owned(),
        KeyCode::Char(c) if modifiers.contains(KeyModifiers::CONTROL) => {
            c.to_uppercase().collect()
        }
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".to_owned(),
        KeyCode::Esc => "Esc".to_owned(),
        KeyCode::Tab => "Tab".to_owned(),
        KeyCode::Backspace => "Backspace".to_owned(),
        KeyCode::Delete => "Delete".to_owned(),
        KeyCode::Up => "↑".to_owned(),
        KeyCode::Down => "↓".to_owned(),
        KeyCode::Left => "←".to_owned(),
        KeyCode::Right => "→".to_owned(),
        KeyCode::Home => "Home".to_owned(),
        KeyCode::End => "End".to_owned(),
        KeyCode::PageUp => "PgUp".to_owned(),
        KeyCode::PageDown => "PgDn".to_owned(),
        KeyCode::F(n) => format!("F{n}"),
        other => format!("{other:?}"),
    };
    let mut name = String::new();
    if modifiers.contains(KeyModifiers::CONTROL) {
        name.push_str("Ctrl-");
    }
    if modifiers.contains(KeyModifiers::ALT) {
        name.push_str("Alt-");
    }
    name.push_str(&base);
    name
}

/// Terminals disagree on whether `G` arrives as `Char('G')` with or without
/// the shift flag: ignore Shift for character keys, the case already says it.
fn normalise(
    code: KeyCode,
    modifiers: KeyModifiers,
) -> (KeyCode, KeyModifiers) {
    match code {
        KeyCode::Char(_) => (code, modifiers - KeyModifiers::SHIFT),
        _ => (code, modifiers),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn vim_and_arrow_keys_do_the_same() {
        let map = Keymap::standard();
        for (a, b, action) in [
            (KeyCode::Char('j'), KeyCode::Down, Action::Down),
            (KeyCode::Char('k'), KeyCode::Up, Action::Up),
            (KeyCode::Char('g'), KeyCode::Home, Action::Top),
            (KeyCode::Char('G'), KeyCode::End, Action::Bottom),
            (KeyCode::Esc, KeyCode::Char('q'), Action::Back),
        ] {
            assert_eq!(map.action(key(a)), Some(action));
            assert_eq!(map.action(key(b)), Some(action));
        }
    }

    #[test]
    fn the_other_defaults_of_the_tdd() {
        let map = Keymap::standard();
        assert_eq!(map.action(key(KeyCode::Char('/'))), Some(Action::Filter));
        assert_eq!(map.action(key(KeyCode::Char('?'))), Some(Action::Help));
        assert_eq!(map.action(key(KeyCode::Enter)), Some(Action::Open));
        assert_eq!(map.action(key(KeyCode::Char('r'))), Some(Action::Refresh));
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(map.action(ctrl_c), Some(Action::Quit));
        assert_eq!(map.action(key(KeyCode::Tab)), Some(Action::NextPanel));
        assert_eq!(map.action(key(KeyCode::PageUp)), Some(Action::PageUp));
        assert_eq!(map.action(key(KeyCode::PageDown)), Some(Action::PageDown));
        assert_eq!(map.action(key(KeyCode::Char('s'))), Some(Action::Sort));
        let shift_s = KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT);
        assert_eq!(map.action(shift_s), Some(Action::ReverseSort));
        for (c, action) in [
            ('b', Action::SplitBy),
            ('B', Action::ClearSplit),
            ('p', Action::TogglePreview),
            ('P', Action::ToggleList),
            (']', Action::NextBug),
            ('[', Action::PrevBug),
        ] {
            assert_eq!(map.action(key(KeyCode::Char(c))), Some(action), "{c}");
        }
    }

    #[test]
    fn shift_is_ignored_for_characters() {
        let shifted = KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT);
        assert_eq!(Keymap::standard().action(shifted), Some(Action::Bottom));
    }

    #[test]
    fn the_command_palette_key_stays_free() {
        assert_eq!(Keymap::standard().action(key(KeyCode::Char(':'))), None);
    }

    #[test]
    fn a_binding_can_be_remapped() {
        let mut map = Keymap::standard();
        map.bind(KeyCode::Char('j'), KeyModifiers::NONE, Action::Up);
        assert_eq!(map.action(key(KeyCode::Char('j'))), Some(Action::Up));
    }

    #[test]
    fn a_plain_c_is_not_quit() {
        assert_ne!(
            Keymap::standard().action(key(KeyCode::Char('c'))),
            Some(Action::Quit)
        );
    }

    #[test]
    fn f1_and_question_mark_both_open_the_help() {
        let map = Keymap::standard();
        assert_eq!(map.action(key(KeyCode::F(1))), Some(Action::Help));
        assert_eq!(map.keys(Action::Help), ["?", "F1"]);
    }

    #[test]
    fn keys_lists_characters_first_then_named_keys() {
        let map = Keymap::standard();
        assert_eq!(map.keys(Action::Down), ["j", "↓"]);
        assert_eq!(map.keys(Action::Up), ["k", "↑"]);
        assert_eq!(map.keys(Action::Top), ["g", "Home"]);
        assert_eq!(map.keys(Action::Back), ["q", "Esc"]);
        assert_eq!(map.keys(Action::Quit), ["Ctrl-C"]);
        assert_eq!(map.keys(Action::PageDown), ["PgDn"]);
        assert_eq!(map.keys(Action::Open), ["Enter"]);
    }

    #[test]
    fn keys_follow_a_remapping() {
        let mut map = Keymap::standard();
        map.bind(KeyCode::Char('j'), KeyModifiers::NONE, Action::Up);
        assert_eq!(map.keys(Action::Down), ["↓"]);
        assert_eq!(map.keys(Action::Up), ["j", "k", "↑"]);
        // An action with no key left has nothing to list.
        let mut empty = Keymap::standard();
        empty.bind(KeyCode::Char('r'), KeyModifiers::NONE, Action::Help);
        empty.bind(KeyCode::F(5), KeyModifiers::NONE, Action::Help);
        assert!(empty.keys(Action::Refresh).is_empty());
    }

    #[test]
    fn key_names_are_readable() {
        let none = KeyModifiers::NONE;
        assert_eq!(key_name(KeyCode::Char(' '), none), "Space");
        assert_eq!(key_name(KeyCode::Char('G'), none), "G");
        assert_eq!(key_name(KeyCode::F(12), none), "F12");
        assert_eq!(
            key_name(KeyCode::Char('c'), KeyModifiers::CONTROL),
            "Ctrl-C"
        );
        assert_eq!(key_name(KeyCode::Up, KeyModifiers::ALT), "Alt-↑");
    }
}

//! The content of the help: which keys do what on each screen.
//!
//! The keys are read from the [`Keymap`], so the help stays true when a
//! binding is changed. Only the keys of text boxes, which are not in the
//! keymap, are written here.

use crate::keymap::{Action, Keymap};
use crate::model::Screen;

/// One line of the help: some keys, and what they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpRow {
    /// The keys, as written in the help (`j/↓, k/↑`).
    pub keys: String,
    /// What they do.
    pub text: &'static str,
}

/// A titled group of [`HelpRow`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpSection {
    /// The heading.
    pub title: &'static str,
    /// The rows.
    pub rows: Vec<HelpRow>,
}

/// The rows for `actions`: the keys of each action joined by `/`, the
/// actions joined by `, `. `None` when none of them has a key any more.
fn bound(
    keymap: &Keymap,
    actions: &[Action],
    text: &'static str,
) -> Option<HelpRow> {
    let groups: Vec<String> = actions
        .iter()
        .map(|action| keymap.keys(*action).join("/"))
        .filter(|keys| !keys.is_empty())
        .collect();
    (!groups.is_empty()).then(|| HelpRow {
        keys: groups.join(", "),
        text,
    })
}

/// Like [`bound`], but without the keys that a text box types as text: a
/// plain character such as `q` does not quit while the search box has the
/// keyboard. Named keys (`Esc`, `Ctrl-C`, the arrows) still count.
fn bound_in_box(
    keymap: &Keymap,
    actions: &[Action],
    text: &'static str,
) -> Option<HelpRow> {
    let groups: Vec<String> = actions
        .iter()
        .map(|action| {
            let keys = keymap.keys(*action);
            let named: Vec<&str> = keys
                .iter()
                .map(String::as_str)
                .filter(|key| !(key.is_ascii() && key.chars().count() == 1))
                .collect();
            named.join("/")
        })
        .filter(|keys| !keys.is_empty())
        .collect();
    (!groups.is_empty()).then(|| HelpRow {
        keys: groups.join(", "),
        text,
    })
}

/// A row for keys that are not in the keymap (the editing keys of a box).
fn fixed(keys: &str, text: &'static str) -> Option<HelpRow> {
    Some(HelpRow {
        keys: keys.to_owned(),
        text,
    })
}

fn section(
    title: &'static str,
    rows: impl IntoIterator<Item = Option<HelpRow>>,
) -> HelpSection {
    HelpSection {
        title,
        rows: rows.into_iter().flatten().collect(),
    }
}

/// The help of `screen`, then what holds everywhere.
#[must_use]
pub fn sections(screen: Screen, keymap: &Keymap) -> Vec<HelpSection> {
    use Action::{
        AcceptSuggestion, Back, Bottom, ClearSplit, Comment, Down, Filter,
        Help, Link, NextBug, NextPanel, Note, Open, PageDown, PageUp, PrevBug,
        Quit, Refresh, ReverseSort, Sort, SplitBy, TabGroups, TabPackages,
        TabResults, TabSearch, Tag, ToggleList, TogglePreview, Top, Up, Update,
    };
    let k = keymap;
    let mut sections = match screen {
        Screen::Search => vec![section(
            "Search",
            [
                fixed("type", "A Bug ID, an email or keywords"),
                bound_in_box(k, &[Open], "Run the search"),
                fixed("Tab / Shift-Tab", "Switch panel (Input, Saved, Recent)"),
                fixed("j/↓, k/↑", "Select Saved / Recent search"),
                fixed("Ctrl-U", "Clear the box"),
                fixed("Ctrl-A, Ctrl-E", "Start, end of the line"),
                fixed("←/→, Home, End", "Move the cursor"),
                fixed("Backspace, Delete", "Erase a character"),
                bound_in_box(k, &[Back], "Quit"),
            ],
        )],
        Screen::Results => vec![
            section(
                "Results",
                [
                    bound(k, &[Down, Up], "Move the selection or scroll"),
                    bound(k, &[Top, Bottom], "First, last Bug"),
                    bound(k, &[NextBug, PrevBug], "Next, previous Bug"),
                    bound(k, &[Open], "Open the Bug in full"),
                    bound(k, &[NextPanel], "Move the focus to the other panel"),
                    bound(k, &[Sort, ReverseSort], "Sort on the next column"),
                    bound(k, &[Filter], "Filter the list"),
                    bound(
                        k,
                        &[SplitBy, ClearSplit],
                        "Split by a field, remove",
                    ),
                    bound(
                        k,
                        &[TogglePreview, ToggleList],
                        "Hide the preview, list",
                    ),
                    bound(k, &[Tag], "Add or remove Tags"),
                    bound(k, &[Note], "Add or edit a local Note"),
                    bound(k, &[Link], "Add or remove Package Links"),
                    bound(
                        k,
                        &[AcceptSuggestion],
                        "Accept suggested Package Link",
                    ),
                    bound(k, &[Update], "Change fields, CC, Needinfo"),
                    bound(k, &[Comment], "Add a Comment"),
                    bound(k, &[Back], "Go back; first removes the filter"),
                ],
            ),
            section(
                "Filter box",
                [
                    fixed("type", "Narrow the list as you type"),
                    fixed("Enter", "Keep the filter"),
                    fixed("Esc", "Remove the filter"),
                    fixed("↑/↓", "Move the selection"),
                ],
            ),
        ],
        Screen::Details => vec![section(
            "Details",
            [
                bound(k, &[Down, Up], "Scroll a line"),
                bound(k, &[PageDown, PageUp], "Scroll a page"),
                bound(k, &[Top, Bottom], "Top, bottom"),
                fixed("Tab / Shift-Tab", "Switch between boxes"),
                bound(k, &[TogglePreview], "Toggle package preview"),
                bound(k, &[Tag], "Add or remove Tags"),
                bound(k, &[Note], "Add or edit a local Note"),
                bound(k, &[Link], "Add or remove Package Links"),
                bound(k, &[AcceptSuggestion], "Accept suggested Package Link"),
                bound(k, &[Update], "Change fields, CC, Needinfo"),
                bound(k, &[Comment], "Add a Comment"),
                fixed("r", "Reply: choose which Comment"),
                fixed("F5", "Re-fetch the Bug"),
                bound(k, &[Back], "Go back"),
            ],
        )],
        Screen::Groups => vec![section(
            "Groups",
            [
                bound(k, &[Down, Up], "Move the selection"),
                bound(k, &[NextPanel], "Switch between Groups and Bugs"),
                bound(k, &[Open], "Open the selected Bug in full"),
                fixed("a, +", "Add a new Group"),
                fixed("e", "Edit selected Group"),
                fixed("d, x", "Delete selected Group"),
                bound(k, &[Tag], "Add or remove Tags"),
                bound(k, &[Note], "Add or edit a local Note"),
                bound(k, &[Link], "Add or remove Package Links"),
                bound(k, &[Update], "Change fields, CC, Needinfo"),
                bound(k, &[Comment], "Add a Comment"),
                bound(k, &[TabSearch], "Switch to Search screen"),
                bound(k, &[TabResults], "Switch to Results screen"),
                bound(k, &[TabGroups], "Switch to Groups screen"),
                bound(k, &[TabPackages], "Switch to Packages screen"),
                bound(k, &[Refresh], "Re-evaluate and refresh Groups"),
                bound(k, &[Back], "Go back"),
            ],
        )],
        Screen::Packages => vec![section(
            "Packages",
            [
                bound(k, &[Down, Up], "Move selection or scroll"),
                bound(k, &[NextPanel], "Switch between list and details"),
                fixed("r", "Refresh package info"),
                bound(k, &[Open], "Open package"),
                bound(k, &[TabSearch], "Switch to Search screen"),
                bound(k, &[TabResults], "Switch to Results screen"),
                bound(k, &[TabGroups], "Switch to Groups screen"),
                bound(k, &[TabPackages], "Switch to Packages screen"),
                bound(k, &[AcceptSuggestion], "Accept suggested Package Link"),
                bound(k, &[Back], "Go back"),
            ],
        )],
    };
    sections.push(section(
        "Everywhere",
        [
            bound(k, &[Help], "Show or hide this help (F1 in a text box)"),
            bound(k, &[Quit], "Quit"),
        ],
    ));
    sections
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    use super::*;

    fn keys_of(sections: &[HelpSection], text: &str) -> Option<String> {
        sections
            .iter()
            .flat_map(|s| &s.rows)
            .find(|row| row.text.starts_with(text))
            .map(|row| row.keys.clone())
    }

    #[test]
    fn each_screen_starts_with_its_own_section_and_ends_with_everywhere() {
        let map = Keymap::standard();
        for (screen, first) in [
            (Screen::Search, "Search"),
            (Screen::Results, "Results"),
            (Screen::Details, "Details"),
            (Screen::Groups, "Groups"),
            (Screen::Packages, "Packages"),
        ] {
            let sections = sections(screen, &map);
            assert_eq!(sections[0].title, first);
            assert_eq!(sections.last().map(|s| s.title), Some("Everywhere"));
        }
    }

    #[test]
    fn the_search_box_does_not_claim_keys_it_types() {
        let map = Keymap::standard();
        let search = sections(Screen::Search, &map);
        // `q` quits elsewhere, but here it is typed: only Esc is listed.
        assert_eq!(keys_of(&search, "Quit"), Some("Esc".into()));
        // The same keys are all listed where nothing swallows them.
        let results = sections(Screen::Results, &map);
        assert_eq!(keys_of(&results, "Go back"), Some("q/Esc".into()));
    }

    #[test]
    fn the_keys_come_from_the_keymap() {
        let map = Keymap::standard();
        let results = sections(Screen::Results, &map);
        assert_eq!(
            keys_of(&results, "Move the selection"),
            Some("j/↓, k/↑".into())
        );
        assert_eq!(keys_of(&results, "Filter the list"), Some("/".into()));
        assert_eq!(
            keys_of(&results, "Show or hide this help"),
            Some("?/F1".into())
        );
        let details = sections(Screen::Details, &map);
        assert_eq!(
            keys_of(&details, "Scroll a page"),
            Some("PgDn, PgUp".into())
        );
    }

    #[test]
    fn the_help_follows_a_remapping() {
        let mut map = Keymap::standard();
        map.bind(KeyCode::Char('/'), KeyModifiers::NONE, Action::Help);
        map.bind(KeyCode::Char('f'), KeyModifiers::NONE, Action::Filter);
        let results = sections(Screen::Results, &map);
        assert_eq!(keys_of(&results, "Filter the list"), Some("f".into()));
    }

    #[test]
    fn a_row_whose_keys_were_all_removed_is_left_out() {
        let mut map = Keymap::standard();
        // Take over the only key of the filter.
        map.bind(KeyCode::Char('/'), KeyModifiers::NONE, Action::Help);
        let results = sections(Screen::Results, &map);
        assert_eq!(keys_of(&results, "Filter the list"), None);
        assert!(
            results
                .iter()
                .flat_map(|s| &s.rows)
                .all(|r| !r.keys.is_empty())
        );
    }

    #[test]
    fn every_documented_action_has_a_row_on_some_screen() {
        let map = Keymap::standard();
        let all: Vec<HelpSection> = [
            Screen::Search,
            Screen::Results,
            Screen::Details,
            Screen::Groups,
            Screen::Packages,
        ]
        .into_iter()
        .flat_map(|screen| sections(screen, &map))
        .collect();
        // Keys of one action are joined by `/`, except the key `/` itself.
        let split = |group: &str| -> Vec<String> {
            if group == "/" {
                vec![group.to_owned()]
            } else {
                group.split('/').map(str::to_owned).collect()
            }
        };
        let documented: Vec<String> = all
            .iter()
            .flat_map(|s| &s.rows)
            .flat_map(|row| row.keys.split(", "))
            .flat_map(split)
            .collect();
        for action in Action::ALL {
            // The refresh key arrives with the cache (Slice 3).
            if action == Action::Refresh {
                continue;
            }
            let keys = map.keys(action);
            assert!(!keys.is_empty(), "{action:?} has no key");
            assert!(
                keys.iter().any(|key| documented.contains(key)),
                "{action:?} ({keys:?}) is not in the help"
            );
        }
    }

    #[test]
    fn every_row_is_short_enough_for_a_small_terminal() {
        let map = Keymap::standard();
        for screen in [
            Screen::Search,
            Screen::Results,
            Screen::Details,
            Screen::Groups,
        ] {
            for section in sections(screen, &map) {
                for row in section.rows {
                    assert!(row.keys.chars().count() <= 22, "{row:?}");
                    assert!(row.text.chars().count() <= 50, "{row:?}");
                }
            }
        }
    }
}

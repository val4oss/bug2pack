//! The status bar at the bottom: what is happening or what to press on the
//! left, and on the right the mode (`MOCK`), whether Bugs are loading, and
//! how to get help.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};

use super::spinner;
use super::text::one_line;
use crate::model::{Model, NoticeKind, Screen};

/// The left part is never given less than this many columns; if the right
/// part would take them, the right part is left out.
const MIN_LEFT: u16 = 24;

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let right = right_line(model);
    let right_width = u16::try_from(right.width()).unwrap_or(u16::MAX);
    if right_width > 0 && area.width >= right_width.saturating_add(MIN_LEFT) {
        let split = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(right_width),
        ]);
        let [left_area, right_area] = area.layout(&split);
        frame.render_widget(left_line(model), left_area);
        frame.render_widget(right, right_area);
    } else {
        frame.render_widget(left_line(model), area);
    }
}

/// What is happening: a search in progress, a message, or the keys that
/// matter on the screen.
fn left_line(model: &Model) -> Line<'static> {
    if model.search.pending.is_some() {
        return Line::from(format!("{} Searching…", spinner(model))).yellow();
    }
    if let Some(notice) = &model.notice {
        // The text can come from a server (an error reason): make it safe.
        let text = one_line(&notice.text);
        return match notice.kind {
            NoticeKind::Info => Line::from(text),
            NoticeKind::Error => {
                Line::from(format!("Error: {text}")).red().bold()
            }
        };
    }
    Line::from(hint(model)).dim()
}

/// The mode, the loading indicator and the way to the help.
fn right_line(model: &Model) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for tracker in &model.offline_trackers {
        let name = match tracker {
            b2p_app::domain::Tracker::Bugzilla => "SUSE Bugzilla",
            b2p_app::domain::Tracker::Jira => "SUSE Jira",
            b2p_app::domain::Tracker::GitHub => "GitHub",
        };
        spans.push(Span::styled(
            format!(" {name}: offline "),
            Style::new().bg(Color::Red).fg(Color::White).bold(),
        ));
        spans.push(Span::raw(" "));
    }
    for instance in &model.offline_build_services {
        spans.push(Span::styled(
            format!(" {instance}: offline "),
            Style::new().bg(Color::Red).fg(Color::White).bold(),
        ));
        spans.push(Span::raw(" "));
    }
    if model.mock {
        spans.push(Span::styled(
            " MOCK ",
            Style::new().bg(Color::Yellow).fg(Color::Black).bold(),
        ));
        spans.push(Span::raw(" "));
    } else if model.anonymous {
        spans.push(Span::styled(
            " READ-ONLY ",
            Style::new().bg(Color::DarkGray).fg(Color::White).bold(),
        ));
        spans.push(Span::raw(" "));
    }
    // A search shows its own message on the left.
    if (!model.bug_requests.is_empty() || model.groups.loading)
        && model.search.pending.is_none()
    {
        spans.push(Span::styled(
            format!("{} loading", spinner(model)),
            Style::new().fg(Color::Yellow),
        ));
        spans.push(Span::raw("  "));
    }
    let help = model.keymap.keys(crate::keymap::Action::Help);
    // F1 works everywhere, even in a text box where `?` is typed.
    let key = if help.iter().any(|k| k == "F1") {
        "F1".to_owned()
    } else {
        help.first().cloned().unwrap_or_default()
    };
    if !key.is_empty() && model.help.is_none() {
        spans.push(Span::styled(format!("{key} help"), Style::new().dim()));
    }
    Line::from(spans)
}

/// The keys of the update dialog, by its stage.
fn dialog_hint(dialog: &crate::edit::UpdateDialog) -> &'static str {
    use crate::edit::Stage;
    match dialog.stage {
        Stage::Editing => "Tab field · p private · Ctrl-S review · Esc draft",
        Stage::Checking(_) => "Esc stop waiting",
        Stage::Confirm(_) => "Enter write · p private · F force · Esc back",
        Stage::ForceConfirm { .. } => "Y force the write · Esc back",
        Stage::Submitting(_) => "writing…",
        Stage::Collision(_) => "F force · r rework · Esc cancel",
    }
}

/// The keys that matter on the visible screen.
fn hint(model: &Model) -> &'static str {
    if model.tag_dialog.is_some() {
        return "type tag · Enter toggle · Esc close";
    }
    if model.package_dialog.is_some() {
        return "type package · Enter toggle · Esc close";
    }
    if model.note_dialog.is_some() {
        return "Enter newline · Ctrl-Enter / Ctrl-S save · Esc cancel";
    }
    if model.group_dialog.is_some() {
        return "Tab field · Enter save · Esc cancel";
    }
    if model.reply_picker.is_some() {
        return "j/k choose · Enter reply · Esc cancel";
    }
    if let Some(dialog) = &model.update_dialog {
        return dialog_hint(dialog);
    }
    if model.help.is_some() {
        return "j/k scroll · PgUp/PgDn page · Esc close";
    }
    match model.screen() {
        Screen::Search => "Enter search · Ctrl-U clear · Esc quit",
        Screen::Details => {
            "j/k scroll · Tab box · u update · c comment · r reply · Esc back"
        }
        Screen::Results => {
            if model.results.as_ref().is_some_and(|r| r.filtering) {
                "type to filter · Enter keep · Esc clear"
            } else {
                "j/k move · u update · c comment · / filter · Enter open"
            }
        }
        Screen::Groups => {
            "j/k move · u update · c comment · a add · Enter open"
        }
        Screen::Packages => "j/k move · r refresh · Enter open · Esc back",
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::RequestId;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::style::Color;

    use super::*;
    use crate::model::{Notice, Settings};
    use crate::testing::{buffer_after, press, render};
    use crate::update::{Msg, update};
    use crate::view::view;

    fn last_row(model: &Model, w: u16) -> String {
        let shown = render(w, 6, |f| view(model, f));
        shown
            .lines()
            .last()
            .unwrap_or_default()
            .trim_matches('"')
            .to_owned()
    }

    #[test]
    fn the_help_key_is_always_announced_on_the_right() {
        let row = last_row(&Model::new(), 100);
        assert!(row.ends_with("F1 help"), "{row:?}");
        assert!(row.starts_with("Enter search"), "{row:?}");
    }

    #[test]
    fn the_mock_mode_is_a_yellow_chip_before_the_help_key() {
        let model = Model::with_settings(Settings {
            mock: true,
            anonymous: false,
            ..Default::default()
        });
        let row = last_row(&model, 100);
        assert!(row.ends_with(" MOCK  F1 help"), "{row:?}");
        let buffer = buffer_after(100, 6, |f| view(&model, f));
        let at = u16::try_from(row.chars().position(|c| c == 'M').unwrap_or(0))
            .unwrap_or(0);
        assert_eq!(buffer[(at, 5)].bg, Color::Yellow);
        assert_eq!(buffer[(at, 5)].fg, Color::Black);
        // A real run has no chip.
        assert!(!last_row(&Model::new(), 100).contains("MOCK"));
    }

    #[test]
    fn the_anonymous_mode_is_a_read_only_chip_before_the_help_key() {
        let model = Model::with_settings(Settings {
            mock: false,
            anonymous: true,
            ..Default::default()
        });
        let row = last_row(&model, 100);
        assert!(row.ends_with(" READ-ONLY  F1 help"), "{row:?}");
        let buffer = buffer_after(100, 6, |f| view(&model, f));
        let at = u16::try_from(row.chars().position(|c| c == 'R').unwrap_or(0))
            .unwrap_or(0);
        assert_eq!(buffer[(at, 5)].bg, Color::DarkGray);
        assert_eq!(buffer[(at, 5)].fg, Color::White);
    }

    #[test]
    fn the_right_side_gives_way_before_the_left_gets_too_small() {
        let model = Model::with_settings(Settings {
            mock: true,
            anonymous: false,
            ..Default::default()
        });
        // 24 columns for the left plus 14 for the right.
        assert!(last_row(&model, 38).ends_with("F1 help"));
        let row = last_row(&model, 37);
        assert!(!row.contains("MOCK") && !row.contains("F1"), "{row:?}");
        assert!(row.starts_with("Enter search"));
        // Even at 0 and 1 columns nothing breaks.
        for w in [0, 1, 5] {
            render(w, 3, |f| view(&model, f));
        }
    }

    #[test]
    fn a_search_in_progress_shows_a_turning_spinner_on_the_left() {
        let mut model = Model::new();
        model.search.pending = Some(RequestId(1));
        let first = last_row(&model, 100);
        assert!(first.starts_with("⠋ Searching…"), "{first:?}");
        update(&mut model, Msg::Tick);
        assert!(last_row(&model, 100).starts_with("⠙ Searching…"));
        // The search says so on the left, so the right does not repeat it.
        assert!(!last_row(&model, 100).contains("loading"));
    }

    #[test]
    fn the_spinner_cycles_through_ten_frames_and_wraps() {
        let mut model = Model::new();
        model.search.pending = Some(RequestId(1));
        let frames: Vec<char> = (0..11)
            .map(|_| {
                let c = last_row(&model, 100).chars().next().unwrap_or(' ');
                update(&mut model, Msg::Tick);
                c
            })
            .collect();
        assert_eq!(frames[0], frames[10]);
        let distinct: std::collections::HashSet<_> =
            frames[..10].iter().collect();
        assert_eq!(distinct.len(), 10);
    }

    #[test]
    fn fetching_a_bug_shows_loading_on_the_right() {
        let mut model = Model::new();
        model
            .bug_requests
            .insert(RequestId(1), b2p_app::domain::BugId::Bugzilla(1));
        let row = last_row(&model, 100);
        assert!(row.ends_with("⠋ loading  F1 help"), "{row:?}");
    }

    #[test]
    fn an_error_is_red_and_replaces_the_hint_until_the_next_key() {
        let mut model = Model::new();
        model.notice = Some(Notice::error("bsc#1 not found"));
        let row = last_row(&model, 100);
        assert!(row.starts_with("Error: bsc#1 not found"), "{row:?}");
        let buffer = buffer_after(100, 6, |f| view(&model, f));
        assert_eq!(buffer[(0, 5)].fg, Color::Red);
        update(&mut model, press(KeyCode::Char('a')));
        assert!(last_row(&model, 100).starts_with("Enter search"));
    }

    #[test]
    fn the_help_key_is_not_announced_while_the_help_is_open() {
        let mut model = Model::new();
        update(&mut model, press(KeyCode::F(1)));
        let row = last_row(&model, 100);
        assert!(row.starts_with("j/k scroll"), "{row:?}");
        assert!(!row.contains("F1 help"));
    }

    #[test]
    fn a_remapped_help_key_is_what_the_bar_announces() {
        let mut model = Model::new();
        // Without F1 the bar falls back to the first key that is left.
        model.keymap.bind(
            KeyCode::F(1),
            ratatui::crossterm::event::KeyModifiers::NONE,
            crate::keymap::Action::Quit,
        );
        let row = last_row(&model, 100);
        assert!(row.ends_with("? help"), "{row:?}");
    }

    #[test]
    fn every_hint_fits_next_to_the_right_side_on_an_80_column_terminal() {
        let model = Model::with_settings(Settings {
            mock: true,
            anonymous: false,
            ..Default::default()
        });
        let right = right_line(&model).width();
        for screen in [Screen::Search, Screen::Results, Screen::Details] {
            let mut model = model.clone();
            model.push(screen);
            let hint = hint(&model);
            assert!(
                hint.chars().count() + right <= 80,
                "{screen:?}: {hint:?} is too long"
            );
        }
    }

    #[test]
    fn offline_tracker_is_announced_in_the_bar() {
        let mut model = Model::new();
        model
            .offline_trackers
            .push(b2p_app::domain::Tracker::Bugzilla);
        let row = last_row(&model, 100);
        assert!(row.contains("SUSE Bugzilla: offline"), "{row:?}");
    }
}

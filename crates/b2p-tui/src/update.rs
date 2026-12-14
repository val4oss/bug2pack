//! The only place where the [`Model`] changes (the Update of the Elm
//! architecture). A pure function: it does no I/O, it returns the
//! [`Command`]s the caller must send to the application.

use std::time::Duration;

use b2p_app::domain::{
    Bug, BugId, Note, Package, PackageLink, RecentSearch, Role, RoleFilter,
    SearchQuery, StatusFilter, Tag,
};
use b2p_app::{Command, Event, SearchOutcome};
use jiff::Timestamp;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};

use crate::edit::Field;
use crate::input::TextInput;
use crate::keymap::Action;
use crate::model::{
    DetailsFocus, DetailsState, GroupDialogField, GroupDialogState,
    GroupsFocus, HelpState, Model, NoteDialogState, Notice, PackageDialogState,
    PackagesFocus, Screen, SearchFocus, TagDialogState, TextSelection, Zone,
};
use crate::results::{Panel, ResultsState};
use crate::view::is_email;

/// Something that happened: input from the terminal or an answer from the
/// application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// A key was pressed.
    Key(KeyEvent),
    /// The mouse moved, was pressed, released or scrolled.
    Mouse(MouseEvent),
    /// The application answered a command.
    App(Event),
    /// Time passed while something was loading: turn the spinner.
    Tick,
}

/// How long an inline error is shown under the search box (3 to 5 seconds).
const INLINE_ERROR_DURATION: Duration = Duration::from_secs(4);

/// Apply `msg` to the model; return the commands to send.
pub fn update(model: &mut Model, msg: Msg) -> Vec<Command> {
    match msg {
        Msg::Key(key) => on_key(model, key),
        Msg::Mouse(mouse) => {
            on_mouse(model, mouse);
            Vec::new()
        }
        Msg::App(event) => on_app_event(model, event),
        Msg::Tick => {
            if model.is_loading() {
                model.spinner = model.spinner.wrapping_add(1);
            }
            if let Some((_, until)) = model.search.inline_error
                && tokio::time::Instant::now() >= until
            {
                model.search.clear_inline_error();
            }
            Vec::new()
        }
    }
}

/// Lines moved by one notch of the mouse wheel.
const WHEEL_LINES: u16 = 3;

/// Select text inside the box under the pointer, and copy it on release.
/// The selection is clamped to the box, so it never spills into the
/// neighbouring columns.
fn on_mouse(model: &mut Model, mouse: MouseEvent) {
    if model.help.is_some() {
        return;
    }
    let (col, row) = (mouse.column, mouse.row);
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            model.selection = model.region_at(col, row).map(|region| {
                TextSelection::new(region.bounds, col, row, region.label)
            });
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some(sel) = model.selection.as_mut()
                && sel.dragging
            {
                sel.current =
                    (sel.bounds.clamp_col(col), sel.bounds.clamp_row(row));
            }
        }
        MouseEventKind::Up(MouseButton::Left) => {
            let Some(sel) = model.selection.as_mut() else {
                return;
            };
            sel.dragging = false;
            if sel.has_range() {
                model.request_copy();
            } else {
                model.selection = None;
            }
        }
        MouseEventKind::ScrollUp => wheel(model, col, row, false),
        MouseEventKind::ScrollDown => wheel(model, col, row, true),
        _ => {}
    }
}

/// Scroll the preview or the details under the pointer.
fn wheel(model: &mut Model, col: u16, row: u16, down: bool) {
    let Some(region) = model.region_at(col, row) else {
        return;
    };
    model.selection = None;
    match region.zone {
        Zone::Details => {
            if let Some(details) = model.details.as_ref() {
                let action = if down { Action::Down } else { Action::Up };
                for _ in 0..WHEEL_LINES {
                    details.scroll.apply(action);
                }
            }
        }
        Zone::Preview => {
            if let Some(results) = model.results.as_ref() {
                let now = results.preview_scroll.get();
                results.preview_scroll.set(if down {
                    now.saturating_add(WHEEL_LINES)
                } else {
                    now.saturating_sub(WHEEL_LINES)
                });
            }
        }
        Zone::Packages => {
            let action = if down { Action::Down } else { Action::Up };
            for _ in 0..WHEEL_LINES {
                model.packages.scroll.apply(action);
            }
        }
        Zone::Plain => {}
    }
}

fn on_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    // A release would act a second time; a repeat (a held key) is a press.
    if key.kind == KeyEventKind::Release {
        return Vec::new();
    }
    // A notice and a selection last until the next key press.
    model.notice = None;
    model.selection = None;
    if model.help.is_some() {
        return on_help_key(model, key);
    }
    if model.tag_dialog.is_some() {
        return on_tag_dialog_key(model, key);
    }
    if model.package_dialog.is_some() {
        return on_package_dialog_key(model, key);
    }
    if model.note_dialog.is_some() {
        return on_note_dialog_key(model, key);
    }
    if model.group_dialog.is_some() {
        return on_group_dialog_key(model, key);
    }
    if model.reply_picker.is_some() {
        return crate::edit::on_picker_key(model, key);
    }
    if model.update_dialog.is_some() {
        return crate::edit::on_key(model, key);
    }

    let alt = key.modifiers.contains(KeyModifiers::ALT);
    if alt {
        match key.code {
            KeyCode::Char('1') => {
                model.switch_to(Screen::Search);
                return Vec::new();
            }
            KeyCode::Char('2') => {
                if model.results.is_some() {
                    model.switch_to(Screen::Results);
                    return Vec::new();
                }
            }
            KeyCode::Char('3') => {
                return switch_to_groups(model);
            }
            KeyCode::Char('4') => {
                return switch_to_packages(model);
            }
            _ => {}
        }
    }

    let in_text_input = match model.screen() {
        Screen::Search => {
            model.search.focus == SearchFocus::Input
                || model.search.focus == SearchFocus::Status
        }
        Screen::Results => model.results.as_ref().is_some_and(|r| r.filtering),
        _ => false,
    };
    if !in_text_input && !key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('1') => {
                model.switch_to(Screen::Search);
                return Vec::new();
            }
            KeyCode::Char('2') => {
                if model.results.is_some() {
                    model.switch_to(Screen::Results);
                    return Vec::new();
                }
            }
            KeyCode::Char('3') => {
                return switch_to_groups(model);
            }
            KeyCode::Char('4') => {
                return switch_to_packages(model);
            }
            _ => {}
        }
    }

    match model.screen() {
        Screen::Search => on_search_key(model, key),
        Screen::Results => on_results_key(model, key),
        Screen::Details => on_details_key(model, key),
        Screen::Groups => on_groups_key(model, key),
        Screen::Packages => on_packages_key(model, key),
    }
}

/// Keys on the search screen. Dispatches based on which panel has focus.
fn on_search_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match model.search.focus {
        SearchFocus::Input => on_search_input_key(model, key),
        SearchFocus::Role if is_email(model) => on_search_role_key(model, key),
        SearchFocus::Role => {
            model.search.focus = SearchFocus::Input;
            on_search_input_key(model, key)
        }
        SearchFocus::Status => on_search_status_key(model, key),
        SearchFocus::Saved => on_search_saved_key(model, key),
        SearchFocus::Recent => on_search_recent_key(model, key),
    }
}

fn on_search_input_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char('r') if ctrl => {
            model.search.role_filter = model.search.role_filter.next();
        }
        KeyCode::Char('s') if ctrl => {
            model.search.status_filter = model.search.status_filter.next();
        }
        KeyCode::Down => {
            model.search.focus = SearchFocus::Status;
        }
        KeyCode::Tab => {
            if !model.search.saved.is_empty() {
                model.search.focus = SearchFocus::Saved;
            } else if !model.search.recent.is_empty() {
                model.search.focus = SearchFocus::Recent;
            }
        }
        KeyCode::BackTab => {
            if !model.search.recent.is_empty() {
                model.search.focus = SearchFocus::Recent;
            } else if !model.search.saved.is_empty() {
                model.search.focus = SearchFocus::Saved;
            }
        }
        KeyCode::Char(c) if !ctrl && !alt => {
            model.search.clear_inline_error();
            model.search.input.insert(c);
        }
        KeyCode::Char('u') if ctrl => {
            model.search.clear_inline_error();
            model.search.input.clear();
            model.search.role_filter = model.search.default_role.into();
        }
        KeyCode::Char('a') if ctrl => model.search.input.home(),
        KeyCode::Char('e') if ctrl => model.search.input.end(),
        KeyCode::Left => model.search.input.left(),
        KeyCode::Right => model.search.input.right(),
        KeyCode::Home => model.search.input.home(),
        KeyCode::End => model.search.input.end(),
        KeyCode::Backspace => {
            model.search.clear_inline_error();
            model.search.input.backspace();
            if !is_email(model) {
                model.search.role_filter = model.search.default_role.into();
            }
        }
        KeyCode::Delete => {
            model.search.clear_inline_error();
            model.search.input.delete();
            if !is_email(model) {
                model.search.role_filter = model.search.default_role.into();
            }
        }
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.back(),
            Some(Action::Open) => return submit_search(model),
            Some(Action::Help) => open_help(model),
            _ => {}
        },
    }
    Vec::new()
}

fn on_search_role_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Left | KeyCode::Char('h') => {
            model.search.role_filter = model.search.role_filter.prev();
        }
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
            model.search.role_filter = model.search.role_filter.next();
        }
        KeyCode::Char('1') => model.search.role_filter = RoleFilter::All,
        KeyCode::Char('2') => {
            model.search.role_filter = RoleFilter::Role(Role::Assignee);
        }
        KeyCode::Char('3') => {
            model.search.role_filter = RoleFilter::Role(Role::Reporter);
        }
        KeyCode::Char('4') => {
            model.search.role_filter = RoleFilter::Role(Role::Cc);
        }
        KeyCode::Char('5') => {
            model.search.role_filter = RoleFilter::Role(Role::Needinfo);
        }
        KeyCode::Char('r') if ctrl => {
            model.search.role_filter = model.search.role_filter.next();
        }
        KeyCode::Char('s') if ctrl => {
            model.search.status_filter = model.search.status_filter.next();
        }
        KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
            model.search.focus = SearchFocus::Status;
        }
        KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
            if !model.search.saved.is_empty() {
                model.search.focus = SearchFocus::Saved;
            } else if !model.search.recent.is_empty() {
                model.search.focus = SearchFocus::Recent;
            } else {
                model.search.focus = SearchFocus::Input;
            }
        }
        KeyCode::Enter => return submit_search(model),
        KeyCode::Esc => model.search.focus = SearchFocus::Input,
        KeyCode::Char(c) if !ctrl && !alt => {
            model.search.focus = SearchFocus::Input;
            model.search.input.insert(c);
        }
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.search.focus = SearchFocus::Input,
            Some(Action::Open) => return submit_search(model),
            Some(Action::Help) => open_help(model),
            _ => {}
        },
    }
    Vec::new()
}

fn on_search_status_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Left | KeyCode::Char('h') => {
            model.search.status_filter = model.search.status_filter.prev();
        }
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
            model.search.status_filter = model.search.status_filter.next();
        }
        KeyCode::Char('1') => model.search.status_filter = StatusFilter::All,
        KeyCode::Char('2') => model.search.status_filter = StatusFilter::Open,
        KeyCode::Char('3') => {
            model.search.status_filter = StatusFilter::Closed;
        }
        KeyCode::Char('r') if ctrl => {
            model.search.role_filter = model.search.role_filter.next();
        }
        KeyCode::Char('s') if ctrl => {
            model.search.status_filter = model.search.status_filter.next();
        }
        KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
            model.search.focus = SearchFocus::Input;
        }
        KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
            if is_email(model) {
                model.search.focus = SearchFocus::Role;
            } else if !model.search.saved.is_empty() {
                model.search.focus = SearchFocus::Saved;
            } else if !model.search.recent.is_empty() {
                model.search.focus = SearchFocus::Recent;
            } else {
                model.search.focus = SearchFocus::Input;
            }
        }
        KeyCode::Enter => return submit_search(model),
        KeyCode::Esc => model.search.focus = SearchFocus::Input,
        KeyCode::Char(c) if !ctrl && !alt => {
            model.search.focus = SearchFocus::Input;
            model.search.input.insert(c);
        }
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.search.focus = SearchFocus::Input,
            Some(Action::Open) => return submit_search(model),
            Some(Action::Help) => open_help(model),
            _ => {}
        },
    }
    Vec::new()
}

fn on_search_saved_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match key.code {
        KeyCode::Tab => {
            if !model.search.recent.is_empty() {
                model.search.focus = SearchFocus::Recent;
            } else {
                model.search.focus = SearchFocus::Input;
            }
        }
        KeyCode::BackTab | KeyCode::Esc => {
            model.search.focus = SearchFocus::Input;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if model.search.saved_selected > 0 {
                model.search.saved_selected -= 1;
            } else if is_email(model) {
                model.search.focus = SearchFocus::Role;
            } else {
                model.search.focus = SearchFocus::Status;
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if model.search.saved_selected + 1 < model.search.saved.len() {
                model.search.saved_selected += 1;
            }
        }
        KeyCode::Enter => return submit_saved_search(model),
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.search.focus = SearchFocus::Input,
            Some(Action::Open) => return submit_saved_search(model),
            Some(Action::Help) => open_help(model),
            _ => {}
        },
    }
    Vec::new()
}

fn on_search_recent_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match key.code {
        KeyCode::Tab => {
            model.search.focus = SearchFocus::Input;
        }
        KeyCode::BackTab => {
            if !model.search.saved.is_empty() {
                model.search.focus = SearchFocus::Saved;
            } else {
                model.search.focus = SearchFocus::Input;
            }
        }
        KeyCode::Esc => {
            model.search.focus = SearchFocus::Input;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if model.search.recent_selected > 0 {
                model.search.recent_selected -= 1;
            } else if is_email(model) {
                model.search.focus = SearchFocus::Role;
            } else {
                model.search.focus = SearchFocus::Status;
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if model.search.recent_selected + 1 < model.search.recent.len() {
                model.search.recent_selected += 1;
            }
        }
        KeyCode::Enter => return submit_recent_search(model),
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => model.should_quit = true,
            Some(Action::Back) => model.search.focus = SearchFocus::Input,
            Some(Action::Open) => return submit_recent_search(model),
            Some(Action::Help) => open_help(model),
            _ => {}
        },
    }
    Vec::new()
}

/// Keys on the results screen: the key bindings apply directly, except while
/// the filter box is open, when printable keys are typed in it.
fn on_results_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    if model.results.as_ref().is_some_and(|r| r.filtering) {
        return on_filter_key(model, key);
    }
    let Some(action) = model.keymap.action(key) else {
        return Vec::new();
    };
    if action == Action::Open {
        let mut cmds = open_details(model);
        cmds.extend(request_details(model));
        return cmds;
    }
    let Some(results) = model.results.as_mut() else {
        return Vec::new();
    };
    match action {
        Action::Quit => model.should_quit = true,
        // Esc first removes the filter; only then does it leave the screen.
        Action::Back if !results.filter_text().is_empty() => {
            results.clear_filter();
        }
        Action::Back => model.back(),
        Action::Up | Action::Down | Action::Top | Action::Bottom => {
            return move_selection(model, action);
        }
        Action::NextBug => {
            return select_other(model, ResultsState::down);
        }
        Action::PrevBug => {
            return select_other(model, ResultsState::up);
        }
        Action::NextPanel => {
            if results.show_list && results.show_preview {
                results.focus = match results.focus {
                    Panel::List => Panel::Preview,
                    Panel::Preview => Panel::List,
                };
            }
        }
        Action::Sort => results.sort_next_column(),
        Action::ReverseSort => results.reverse_sort(),
        Action::Help => model.help = Some(HelpState::default()),
        Action::SplitBy => results.cycle_split(),
        Action::ClearSplit => results.clear_split(),
        Action::Filter => {
            // The filter box is part of the list: show the list first.
            results.show_list = true;
            results.focus = Panel::List;
            results.filtering = true;
        }
        Action::TogglePreview | Action::ToggleList => {
            let done = toggle_panel(results, action == Action::ToggleList);
            if !done {
                model.notice = Some(Notice::info("One panel must stay shown"));
            }
        }
        Action::Refresh => {
            let hit_id = results.selected_hit().map(|h| h.bug.id.clone());
            let id = model.next_request_id();
            model.search.pending = Some(id);
            model.search.pending_status = match &model.search.last_query {
                Some(SearchQuery::Role {
                    status: Some(s), ..
                }) => *s,
                _ => model.search.status_filter,
            };
            if let Some(hit_id) = hit_id {
                model.bugs.remove(&hit_id);
                model.failed.remove(&hit_id);
            }
            tracing::debug!(
                id = id.0,
                last_query = ?model.search.last_query,
                pending_status = ?model.search.pending_status,
                "TUI: Action::Refresh triggered"
            );
            if let Some(query @ SearchQuery::Role { .. }) =
                &model.search.last_query
            {
                return vec![Command::search_query_fresh(id, query.clone())];
            }
            let text = model.search.input.text().trim().to_owned();
            if !text.is_empty() {
                return vec![Command::search_fresh(id, text)];
            }
            if let Some(query) = &model.search.last_query {
                return vec![Command::search_query_fresh(id, query.clone())];
            }
        }
        Action::Tag => {
            if let Some(bug_id) = model.selected_bug_id() {
                model.tag_dialog = Some(TagDialogState {
                    bug_id,
                    input: TextInput::new(),
                });
            }
        }
        Action::Note => {
            if let Some(bug_id) = model.selected_bug_id() {
                open_note_dialog(model, bug_id);
            }
        }
        Action::Update => return open_update(model, Field::Status),
        Action::Comment => return open_comment(model),
        Action::Link => {
            if let Some(bug_id) = model.selected_bug_id() {
                model.package_dialog = Some(PackageDialogState {
                    bug_id,
                    input: TextInput::new(),
                });
            }
        }
        Action::TabSearch => {
            model.switch_to(Screen::Search);
        }
        Action::TabResults => {
            if model.results.is_some() {
                model.switch_to(Screen::Results);
            }
        }
        Action::TabGroups => {
            return switch_to_groups(model);
        }
        Action::TabPackages => {
            return switch_to_packages(model);
        }
        Action::AcceptSuggestion => {
            return accept_suggestion(model);
        }
        _ => {}
    }
    // Sorting, splitting and filtering can change the selected Bug.
    request_details(model)
}

/// Open the help over the current screen.
fn open_help(model: &mut Model) {
    model.help = Some(HelpState::default());
}

/// Keys while the help is open: it scrolls and closes, nothing else reacts.
fn on_help_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match model.keymap.action(key) {
        Some(Action::Quit) => model.should_quit = true,
        Some(Action::Back | Action::Help) => model.help = None,
        Some(scrolling) => {
            if let Some(help) = model.help.as_ref() {
                help.scroll.apply(scrolling);
            }
        }
        None => {}
    }
    Vec::new()
}

/// Open the details of the selected Bug on top of the results.
fn open_details(model: &mut Model) -> Vec<Command> {
    let Some(hit) = model.results.as_ref().and_then(ResultsState::selected_hit)
    else {
        return Vec::new();
    };
    let bug_id = hit.bug.id.clone();
    model.details = Some(DetailsState::new(hit.bug.clone(), hit.roles.clone()));
    model.push(Screen::Details);
    prefetch_package_info_for_bug(model, &bug_id)
}

/// Cycle the focused box on the details screen.
fn cycle_details_focus(model: &mut Model, forward: bool) {
    let Some(details) = model.details.as_ref() else {
        return;
    };
    let bug_id = details.bug_id.clone();
    let has_notes = model
        .annotations
        .get(&bug_id)
        .is_some_and(|a| !a.notes.is_empty());
    let has_activity = model.bugs.contains_key(&bug_id);
    if let Some(details) = model.details.as_mut() {
        details.cycle_focus(has_notes, has_activity, forward);
    }
}

/// Keys on the details screen: scrolling, and leaving.
fn on_details_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    // Tab / Shift+Tab cycles focus between boxes.
    if key.code == KeyCode::Tab && !key.modifiers.contains(KeyModifiers::SHIFT)
    {
        cycle_details_focus(model, true);
        return Vec::new();
    }
    if key.code == KeyCode::BackTab
        || (key.code == KeyCode::Tab
            && key.modifiers.contains(KeyModifiers::SHIFT))
    {
        cycle_details_focus(model, false);
        return Vec::new();
    }
    // `r` replies here, where the Comments are; F5 re-fetches.
    if key.code == KeyCode::Char('r') && key.modifiers.is_empty() {
        if let Some(bug) = selected_bug(model) {
            crate::edit::open_picker(model, bug);
        }
        return Vec::new();
    }
    let Some(action) = model.keymap.action(key) else {
        return Vec::new();
    };
    match action {
        Action::Quit => model.should_quit = true,
        Action::Back => {
            model.back();
            model.details = None;
        }
        Action::NextPanel => cycle_details_focus(model, true),
        Action::Help => open_help(model),
        Action::Refresh => {
            if let Some(details) = &model.details {
                let id = details.bug_id.clone();
                model.bugs.remove(&id);
                model.failed.remove(&id);
                let request = model.next_request_id();
                model.bug_requests.insert(request, id.clone());
                let mut cmds =
                    vec![Command::open_bug_fresh(request, id.clone())];
                let pkgs: Vec<b2p_app::domain::Package> = model
                    .annotations
                    .get(&id)
                    .map(|a| {
                        a.package_links
                            .iter()
                            .map(|l| l.package.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                for pkg in pkgs {
                    cmds.extend(request_versions_for_package(
                        model, &pkg, true,
                    ));
                }
                return cmds;
            }
        }
        Action::TogglePreview => {
            if let Some(details) = model.details.as_mut() {
                if details.terminal_width.get() > 0
                    && details.terminal_width.get()
                        < DetailsState::MIN_PREVIEW_WIDTH
                {
                    model.notice = Some(Notice::info(format!(
                        "Window too narrow for package preview \
                         (minimum {} columns)",
                        DetailsState::MIN_PREVIEW_WIDTH
                    )));
                } else {
                    details.show_package_preview =
                        !details.show_package_preview;
                    if !details.show_package_preview
                        && details.focus == DetailsFocus::Packages
                    {
                        details.focus = DetailsFocus::Fields;
                    }
                }
            }
        }
        Action::Tag => {
            if let Some(bug_id) = model.selected_bug_id() {
                model.tag_dialog = Some(TagDialogState {
                    bug_id,
                    input: TextInput::new(),
                });
            }
        }
        Action::Note => {
            if let Some(bug_id) = model.selected_bug_id() {
                open_note_dialog(model, bug_id);
            }
        }
        Action::Update => return open_update(model, Field::Status),
        Action::Comment => return open_comment(model),
        Action::Link => {
            if let Some(bug_id) = model.selected_bug_id() {
                model.package_dialog = Some(PackageDialogState {
                    bug_id,
                    input: TextInput::new(),
                });
            }
        }
        Action::TabSearch => {
            model.switch_to(Screen::Search);
        }
        Action::TabResults => {
            if model.results.is_some() {
                model.switch_to(Screen::Results);
            }
        }
        Action::TabGroups => {
            return switch_to_groups(model);
        }
        Action::TabPackages => {
            return switch_to_packages(model);
        }
        Action::Open => {
            if let Some(details) = &model.details {
                let pkg = model
                    .annotations
                    .get(&details.bug_id)
                    .and_then(|a| a.package_links.first())
                    .map(|l| l.package.clone());
                if let Some(pkg) = pkg {
                    return switch_to_packages_with(model, pkg);
                }
            }
        }
        Action::AcceptSuggestion => {
            return accept_suggestion(model);
        }
        scrolling => {
            if let Some(details) = model.details.as_ref() {
                if details.focus == DetailsFocus::Packages {
                    details.preview_scroll.apply(scrolling);
                } else {
                    details.scroll.apply(scrolling);
                }
            }
        }
    }
    Vec::new()
}

/// Show or hide a panel; `false` if that would hide both.
fn toggle_panel(results: &mut ResultsState, list: bool) -> bool {
    let (this, other) = if list {
        (&mut results.show_list, results.show_preview)
    } else {
        (&mut results.show_preview, results.show_list)
    };
    if *this && !other {
        return false;
    }
    *this = !*this;
    // The focus never stays on a hidden panel.
    if !results.show_list {
        results.focus = Panel::Preview;
        results.filtering = false;
    } else if !results.show_preview {
        results.focus = Panel::List;
    }
    true
}

/// Move to the next or previous Bug whichever panel has the focus.
fn select_other(
    model: &mut Model,
    step: fn(&mut ResultsState) -> bool,
) -> Vec<Command> {
    if let Some(results) = model.results.as_mut() {
        step(results);
    }
    request_details(model)
}

/// Keys while the filter box is open. Printable keys are typed; Up and Down
/// still move the selection; Enter keeps the filter and Esc removes it.
fn on_filter_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let Some(results) = model.results.as_mut() else {
        return Vec::new();
    };
    match key.code {
        KeyCode::Char('c') if ctrl => model.should_quit = true,
        KeyCode::Char(c) if !ctrl && !alt => {
            results.edit_filter(|input| input.insert(c));
        }
        KeyCode::Char('u') if ctrl => results.edit_filter(TextInput::clear),
        KeyCode::Char('a') if ctrl => results.edit_filter(TextInput::home),
        KeyCode::Char('e') if ctrl => results.edit_filter(TextInput::end),
        KeyCode::Left => results.edit_filter(TextInput::left),
        KeyCode::Right => results.edit_filter(TextInput::right),
        KeyCode::Home => results.edit_filter(TextInput::home),
        KeyCode::End => results.edit_filter(TextInput::end),
        KeyCode::Backspace => results.edit_filter(TextInput::backspace),
        KeyCode::Delete => results.edit_filter(TextInput::delete),
        KeyCode::Up => {
            results.up();
        }
        KeyCode::Down => {
            results.down();
        }
        KeyCode::Enter => results.filtering = false,
        KeyCode::Esc => results.clear_filter(),
        // `?` is typed in the box, so F1 is the way to the help here.
        KeyCode::F(1) => model.help = Some(HelpState::default()),
        _ => {}
    }
    request_details(model)
}

/// Move the selection in the list, or scroll the preview, depending on
/// which panel has the focus.
fn move_selection(model: &mut Model, action: Action) -> Vec<Command> {
    let Some(results) = model.results.as_mut() else {
        return Vec::new();
    };
    let changed = match results.focus {
        Panel::List => match action {
            Action::Up => results.up(),
            Action::Down => results.down(),
            Action::Top => results.top(),
            _ => results.bottom(),
        },
        Panel::Preview => {
            let scroll = &results.preview_scroll;
            match action {
                Action::Up => scroll.set(scroll.get().saturating_sub(1)),
                Action::Down => scroll.set(scroll.get().saturating_add(1)),
                Action::Top => scroll.set(0),
                // The view clamps this to the end of the content.
                _ => scroll.set(u16::MAX),
            }
            false
        }
    };
    if changed {
        request_details(model)
    } else {
        Vec::new()
    }
}

/// Ask for the full selected Bug (with its Comments) unless it is already
/// loaded, loading, or known to be unavailable.
fn request_details(model: &mut Model) -> Vec<Command> {
    let Some(id) = model
        .results
        .as_ref()
        .and_then(ResultsState::selected_hit)
        .map(|hit| hit.bug.id.clone())
    else {
        return Vec::new();
    };
    let known = model.bugs.contains_key(&id)
        || model.failed.contains_key(&id)
        || model.bug_requests.values().any(|pending| *pending == id);
    if known {
        return Vec::new();
    }
    let request = model.next_request_id();
    model.bug_requests.insert(request, id.clone());
    vec![Command::open_bug(request, id)]
}

/// Construct the [`RecentSearch`] representation of the current search box
/// state.
fn recent_search_for(model: &Model) -> RecentSearch {
    let text = model.search.input.text().trim().to_owned();
    let role = if is_email(model) {
        model.search.role_filter
    } else {
        RoleFilter::All
    };
    RecentSearch::new(text, role, model.search.status_filter)
}

/// Send the search box content to the application.
fn submit_search(model: &mut Model) -> Vec<Command> {
    let text = model.search.input.text().trim().to_owned();
    let Some(classified) = SearchQuery::classify(&text, model.default_tracker)
    else {
        model.notice =
            Some(Notice::info("Type a Bug ID, an email or keywords first"));
        return Vec::new();
    };
    let query = match classified {
        SearchQuery::Email(email) => match model.search.role_filter {
            RoleFilter::All => SearchQuery::Email(email),
            RoleFilter::Role(role) => SearchQuery::Role {
                role,
                email,
                status: Some(model.search.status_filter),
            },
        },
        other => other,
    };
    let record_str = recent_search_for(model).to_query_string();
    model.search.focus = SearchFocus::Input;
    model.search.clear_inline_error();
    model.search.last_query = Some(query.clone());
    let id = model.next_request_id();
    model.search.pending = Some(id);
    model.search.pending_status = model.search.status_filter;
    model.search.pending_record = Some(record_str.clone());
    tracing::debug!(
        input = %text,
        role_filter = ?model.search.role_filter,
        status_filter = ?model.search.status_filter,
        query = ?query,
        id = id.0,
        "TUI: submitting search"
    );
    if let SearchQuery::Role { .. } = &query {
        vec![Command::search_query(id, query).with_record(record_str)]
    } else {
        vec![Command::search(id, text).with_record(record_str)]
    }
}

/// Run the currently selected Saved Search.
fn submit_saved_search(model: &mut Model) -> Vec<Command> {
    let Some(saved) =
        model.search.saved.get(model.search.saved_selected).cloned()
    else {
        return Vec::new();
    };
    model.search.last_query = Some(saved.query.clone());
    let id = model.next_request_id();
    model.search.pending = Some(id);
    model.search.pending_status = match &saved.query {
        SearchQuery::Role {
            status: Some(s), ..
        } => *s,
        _ => StatusFilter::All,
    };
    model.search.pending_record = None;
    vec![Command::search_query(id, saved.query)]
}

/// Run the currently selected recent search.
fn submit_recent_search(model: &mut Model) -> Vec<Command> {
    let Some(raw_str) = model
        .search
        .recent
        .get(model.search.recent_selected)
        .cloned()
    else {
        return Vec::new();
    };
    let parsed = RecentSearch::parse(&raw_str);
    model.search.input.set_text(&parsed.text);
    model.search.role_filter = parsed.role;
    model.search.status_filter = parsed.status;
    model.search.focus = SearchFocus::Input;
    submit_search(model)
}

fn switch_to_groups(model: &mut Model) -> Vec<Command> {
    model.push(Screen::Groups);
    model.groups.loading = true;
    model.groups.list_offset.set(0);
    let id = model.next_request_id();
    vec![Command::PopulateGroups {
        id,
        groups: model
            .groups
            .groups
            .iter()
            .map(|gb| gb.group.clone())
            .collect(),
        saved_searches: model.search.saved.clone(),
        bypass_cache: false,
    }]
}

fn switch_to_packages(model: &mut Model) -> Vec<Command> {
    model.push(Screen::Packages);
    Vec::new()
}

fn switch_to_packages_with(
    model: &mut Model,
    pkg: b2p_app::domain::Package,
) -> Vec<Command> {
    model.push(Screen::Packages);
    let linked = model.linked_packages();
    if let Some(pos) = linked.iter().position(|(p, _)| p == &pkg) {
        model.packages.selected = pos;
    }
    model.packages.active_package = Some(pkg);
    request_package_info(model, false)
}

pub(crate) fn prefetch_linked_bug_summaries(
    model: &mut Model,
    pkg: &b2p_app::domain::Package,
    fresh: bool,
) -> Vec<Command> {
    let mut commands = Vec::new();
    let mut bug_ids = Vec::new();
    for (bug_id, ann) in &model.annotations {
        if ann.package_links.iter().any(|l| &l.package == pkg) {
            bug_ids.push(bug_id.clone());
        }
    }
    for bug_id in bug_ids {
        if fresh {
            model.bugs.remove(&bug_id);
            model.failed.remove(&bug_id);
        }
        let known = model.bugs.contains_key(&bug_id)
            || model.failed.contains_key(&bug_id)
            || model
                .bug_requests
                .values()
                .any(|pending| *pending == bug_id);
        if !known {
            let id = model.next_request_id();
            model.bug_requests.insert(id, bug_id.clone());
            if fresh {
                commands.push(Command::open_bug_fresh(id, bug_id));
            } else {
                commands.push(Command::open_bug(id, bug_id));
            }
        }
    }
    commands
}

pub(crate) fn request_versions_for_package(
    model: &mut Model,
    pkg: &b2p_app::domain::Package,
    fresh: bool,
) -> Vec<Command> {
    let mut commands = Vec::new();
    commands.extend(prefetch_linked_bug_summaries(model, pkg, fresh));
    for cs in model.codestreams.clone() {
        let key = (pkg.clone(), cs.clone());
        if !fresh
            && (model
                .packages
                .package_info
                .get(&key)
                .is_some_and(|i| !i.version.is_empty())
                || model.packages.not_found.contains(&key))
        {
            continue;
        }
        if fresh {
            model.packages.not_found.remove(&key);
            model.packages.errors.remove(&key);
        }
        model.packages.package_info.entry(key).or_insert_with(|| {
            b2p_app::PackageInfo::empty(pkg.clone(), cs.clone())
        });
        let id = model.next_request_id();
        model.packages.pending.insert(id);
        if fresh {
            commands.push(Command::load_package_version_fresh(
                id,
                pkg.clone(),
                cs,
            ));
        } else {
            commands.push(Command::load_package_version(id, pkg.clone(), cs));
        }
    }
    commands
}

pub(crate) fn request_info_for_package(
    model: &mut Model,
    pkg: &b2p_app::domain::Package,
    fresh: bool,
) -> Vec<Command> {
    let mut commands = Vec::new();
    commands.extend(prefetch_linked_bug_summaries(model, pkg, fresh));
    for cs in model.codestreams.clone() {
        let key = (pkg.clone(), cs.clone());
        if !fresh
            && (model.packages.details_loaded.contains(&key)
                || model.packages.not_found.contains(&key))
        {
            continue;
        }
        if fresh {
            model.packages.not_found.remove(&key);
            model.packages.errors.remove(&key);
            model.packages.details_loaded.remove(&key);
        }

        let has_version = model
            .packages
            .package_info
            .get(&key)
            .is_some_and(|i| !i.version.is_empty());

        let id = model.next_request_id();
        model.packages.pending.insert(id);

        if has_version {
            if fresh {
                commands.push(Command::load_package_details_fresh(
                    id,
                    pkg.clone(),
                    cs,
                ));
            } else {
                commands.push(Command::load_package_details(
                    id,
                    pkg.clone(),
                    cs,
                ));
            }
        } else {
            model.packages.package_info.entry(key).or_insert_with(|| {
                b2p_app::PackageInfo::empty(pkg.clone(), cs.clone())
            });
            if fresh {
                commands.push(Command::load_package_info_fresh(
                    id,
                    pkg.clone(),
                    cs,
                ));
            } else {
                commands.push(Command::load_package_info(id, pkg.clone(), cs));
            }
        }
    }
    commands
}

fn request_package_info(model: &mut Model, fresh: bool) -> Vec<Command> {
    let Some(pkg) = model.packages.active_package.clone() else {
        return Vec::new();
    };
    request_info_for_package(model, &pkg, fresh)
}

fn prefetch_package_info_for_bug(
    model: &mut Model,
    bug_id: &b2p_app::domain::BugId,
) -> Vec<Command> {
    let mut commands = Vec::new();
    let pkgs: Vec<b2p_app::domain::Package> = model
        .annotations
        .get(bug_id)
        .map(|a| a.package_links.iter().map(|l| l.package.clone()).collect())
        .unwrap_or_default();
    for pkg in pkgs {
        commands.extend(request_versions_for_package(model, &pkg, false));
    }
    commands
}

fn accept_suggestion(model: &mut Model) -> Vec<Command> {
    let Some(bug) = selected_bug(model) else {
        return Vec::new();
    };
    let Some(pkg) = b2p_app::domain::suggest_package(&bug.summary) else {
        return Vec::new();
    };
    let bug_id = bug.id.clone();
    let already = model
        .annotations
        .get(&bug_id)
        .is_some_and(|a| a.package_links.iter().any(|l| l.package == pkg));
    if already {
        return Vec::new();
    }
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    let entry = model.annotations.entry(bug_id).or_default();
    entry.package_links.push(link.clone());
    model.notice = Some(Notice::info(format!("Linked Package `{pkg}`")));
    let id = model.next_request_id();
    let mut cmds = vec![Command::AddPackageLink { id, link }];
    cmds.extend(request_versions_for_package(model, &pkg, false));
    cmds
}

fn cycle_packages_focus(model: &mut Model, forward: bool) {
    let sorted = crate::view::sorted_codestreams(&model.codestreams);
    model.packages.cycle_focus(&sorted, forward);
}

fn on_packages_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    // Tab / Shift+Tab cycles focus between boxes.
    if key.code == KeyCode::Tab && !key.modifiers.contains(KeyModifiers::SHIFT)
    {
        cycle_packages_focus(model, true);
        return Vec::new();
    }
    if key.code == KeyCode::BackTab
        || (key.code == KeyCode::Tab
            && key.modifiers.contains(KeyModifiers::SHIFT))
    {
        cycle_packages_focus(model, false);
        return Vec::new();
    }

    let action = model.keymap.action(key);
    match action {
        Some(Action::Quit) => {
            model.should_quit = true;
            Vec::new()
        }
        Some(Action::Help) => {
            open_help(model);
            Vec::new()
        }
        Some(Action::TabSearch) => {
            model.switch_to(Screen::Search);
            Vec::new()
        }
        Some(Action::TabResults) => {
            if model.results.is_some() {
                model.switch_to(Screen::Results);
            }
            Vec::new()
        }
        Some(Action::TabGroups) => switch_to_groups(model),
        Some(Action::TabPackages) => Vec::new(),
        Some(Action::NextPanel) => {
            cycle_packages_focus(model, true);
            Vec::new()
        }
        Some(Action::Refresh) => request_package_info(model, true),
        Some(Action::Back) => {
            if model.packages.focus != PackagesFocus::List {
                model.packages.focus = PackagesFocus::List;
            } else {
                model.back();
            }
            Vec::new()
        }
        Some(Action::Open) => match model.packages.focus {
            PackagesFocus::List => {
                let linked = model.linked_packages();
                if !linked.is_empty() {
                    let idx = model.packages.selected.min(linked.len() - 1);
                    let pkg = linked[idx].0.clone();
                    model.packages.active_package = Some(pkg);
                    model.packages.selected_bug = 0;
                    model.packages.focus = PackagesFocus::Overview;
                    request_package_info(model, false)
                } else {
                    Vec::new()
                }
            }
            PackagesFocus::Overview => {
                if let Some(pkg) = &model.packages.active_package {
                    let linked_bugs = model.linked_bugs_for_package(pkg);
                    let idx = model.packages.selected_bug;
                    if let Some(bug_id) = linked_bugs.get(idx).cloned() {
                        let fallback =
                            model.bugs.get(&bug_id).cloned().unwrap_or_else(
                                || {
                                    Bug::new(
                                        bug_id.clone(),
                                        String::new(),
                                        b2p_app::domain::Status::new(
                                            "UNKNOWN",
                                            b2p_app::domain::Openness::Open,
                                        ),
                                    )
                                },
                            );
                        model.details =
                            Some(DetailsState::new_popup(fallback, Vec::new()));
                        model.push(Screen::Details);
                        let request_id = model.next_request_id();
                        model.bug_requests.insert(request_id, bug_id.clone());
                        vec![
                            Command::open_bug(request_id, bug_id.clone()),
                            Command::LoadAnnotations {
                                id: model.next_request_id(),
                                bug_id,
                            },
                        ]
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            }
            PackagesFocus::Project(ref cs) => {
                if model.packages.expanded_projects.contains(cs) {
                    model.packages.expanded_projects.remove(cs);
                } else {
                    model.packages.expanded_projects.insert(cs.clone());
                }
                Vec::new()
            }
        },
        Some(Action::Up) => {
            match model.packages.focus {
                PackagesFocus::List => {
                    model.packages.up();
                }
                PackagesFocus::Overview => {
                    model.packages.bug_up();
                }
                PackagesFocus::Project(_) => {
                    model.packages.scroll.apply(Action::Up);
                }
            }
            Vec::new()
        }
        Some(Action::Down) => {
            match model.packages.focus {
                PackagesFocus::List => {
                    let total = model.linked_packages().len();
                    model.packages.down(total);
                }
                PackagesFocus::Overview => {
                    if let Some(pkg) = &model.packages.active_package {
                        let total = model.linked_bugs_for_package(pkg).len();
                        model.packages.bug_down(total);
                    }
                }
                PackagesFocus::Project(_) => {
                    model.packages.scroll.apply(Action::Down);
                }
            }
            Vec::new()
        }
        Some(Action::PageUp) => {
            model.packages.scroll.apply(Action::PageUp);
            Vec::new()
        }
        Some(Action::PageDown) => {
            model.packages.scroll.apply(Action::PageDown);
            Vec::new()
        }
        Some(Action::Top) => {
            match model.packages.focus {
                PackagesFocus::List => {
                    model.packages.selected = 0;
                }
                PackagesFocus::Overview => {
                    model.packages.selected_bug = 0;
                }
                PackagesFocus::Project(_) => {
                    model.packages.scroll.apply(Action::Top);
                }
            }
            Vec::new()
        }
        Some(Action::Bottom) => {
            match model.packages.focus {
                PackagesFocus::List => {
                    let linked = model.linked_packages();
                    model.packages.selected = linked.len().saturating_sub(1);
                }
                PackagesFocus::Overview => {
                    if let Some(pkg) = &model.packages.active_package {
                        let total = model.linked_bugs_for_package(pkg).len();
                        model.packages.selected_bug = total.saturating_sub(1);
                    }
                }
                PackagesFocus::Project(_) => {
                    model.packages.scroll.apply(Action::Bottom);
                }
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The Bug selected on the current screen, as fully as it is known.
fn selected_bug(model: &Model) -> Option<Bug> {
    let id = model.selected_bug_id()?;
    model
        .bugs
        .get(&id)
        .cloned()
        .or_else(|| match model.screen() {
            Screen::Results => model
                .results
                .as_ref()
                .and_then(|r| r.selected_hit())
                .map(|h| h.bug.clone()),
            Screen::Groups => {
                model.groups.selected_hit().map(|h| h.bug.clone())
            }
            Screen::Details => {
                model.details.as_ref().map(|d| d.fallback.clone())
            }
            Screen::Packages => model
                .results
                .as_ref()
                .and_then(|r| r.rows().find(|h| h.bug.id == id))
                .map(|h| h.bug.clone()),
            Screen::Search => None,
        })
}

fn open_comment(model: &mut Model) -> Vec<Command> {
    match selected_bug(model) {
        Some(bug) => crate::edit::open_comment(model, bug, None),
        None => Vec::new(),
    }
}

fn open_update(model: &mut Model, field: Field) -> Vec<Command> {
    match selected_bug(model) {
        Some(bug) => crate::edit::open(model, bug, field),
        None => Vec::new(),
    }
}

fn open_note_dialog(model: &mut Model, bug_id: BugId) {
    let existing = model.annotations.get(&bug_id).and_then(|a| a.notes.last());
    let (existing_created, text) = if let Some(n) = existing {
        (Some(n.created()), n.text().to_owned())
    } else {
        (None, String::new())
    };
    let mut input = TextInput::multiline();
    input.set_text(&text);
    model.note_dialog = Some(NoteDialogState {
        bug_id,
        existing_created,
        input,
    });
}

fn on_tag_dialog_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match key.code {
        KeyCode::Esc => {
            model.tag_dialog = None;
            Vec::new()
        }
        KeyCode::Enter => {
            let Some(dlg) = model.tag_dialog.take() else {
                return Vec::new();
            };
            let text = dlg.input.text().trim().to_lowercase();
            if text.is_empty() {
                return Vec::new();
            }
            let already = model
                .annotations
                .get(&dlg.bug_id)
                .is_some_and(|a| a.tags.iter().any(|t| t.name() == text));
            let id = model.next_request_id();
            if already {
                vec![Command::RemoveTag {
                    id,
                    bug_id: dlg.bug_id,
                    name: text,
                }]
            } else {
                match Tag::new(dlg.bug_id, &text) {
                    Ok(tag) => vec![Command::AddTag { id, tag }],
                    Err(e) => {
                        model.notice = Some(Notice::error(e.to_string()));
                        Vec::new()
                    }
                }
            }
        }
        _ => {
            if let Some(dlg) = model.tag_dialog.as_mut() {
                dlg.input.on_key(key);
            }
            Vec::new()
        }
    }
}

fn on_package_dialog_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match key.code {
        KeyCode::Esc => {
            model.package_dialog = None;
            Vec::new()
        }
        KeyCode::Enter => {
            let Some(dlg) = model.package_dialog.take() else {
                return Vec::new();
            };
            let text = dlg.input.text().trim();
            if text.is_empty() {
                return Vec::new();
            }
            let package = match text.parse::<Package>() {
                Ok(p) => p,
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                    return Vec::new();
                }
            };
            let already = model.annotations.get(&dlg.bug_id).is_some_and(|a| {
                a.package_links.iter().any(|l| l.package == package)
            });
            let id = model.next_request_id();
            if already {
                vec![Command::RemovePackageLink {
                    id,
                    bug_id: dlg.bug_id,
                    package,
                }]
            } else {
                let link = PackageLink::new(
                    dlg.bug_id,
                    package.clone(),
                    Timestamp::now(),
                );
                let mut cmds = vec![Command::AddPackageLink { id, link }];
                cmds.extend(request_versions_for_package(
                    model, &package, false,
                ));
                cmds
            }
        }
        _ => {
            if let Some(dlg) = model.package_dialog.as_mut() {
                dlg.input.on_key(key);
            }
            Vec::new()
        }
    }
}

fn on_note_dialog_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => {
            model.note_dialog = None;
            Vec::new()
        }
        KeyCode::Char('s')
        | KeyCode::Enter
        | KeyCode::Char('j')
        | KeyCode::Char('\n')
        | KeyCode::Char('\r')
            if ctrl =>
        {
            let Some(dlg) = model.note_dialog.take() else {
                return Vec::new();
            };
            let text = dlg.input.text().trim().to_owned();
            let id = model.next_request_id();
            if text.is_empty() {
                if let Some(created) = dlg.existing_created {
                    return vec![Command::DeleteNote {
                        id,
                        bug_id: dlg.bug_id,
                        created,
                    }];
                }
                return Vec::new();
            }
            let now = Timestamp::now();
            let note = if let Some(created) = dlg.existing_created {
                Note::from_parts(dlg.bug_id, text, created, now)
            } else {
                match Note::new(dlg.bug_id, text, now) {
                    Ok(n) => n,
                    Err(e) => {
                        model.notice = Some(Notice::error(e.to_string()));
                        return Vec::new();
                    }
                }
            };
            vec![Command::SaveNote { id, note }]
        }
        _ => {
            if let Some(dlg) = model.note_dialog.as_mut() {
                dlg.input.on_key(key);
            }
            Vec::new()
        }
    }
}

fn on_group_dialog_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    let Some(dlg) = model.group_dialog.as_mut() else {
        return Vec::new();
    };

    if dlg.from_open {
        match key.code {
            KeyCode::Esc => {
                dlg.from_open = false;
                return Vec::new();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                dlg.from_cursor = dlg.from_cursor.saturating_sub(1);
                return Vec::new();
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let max = dlg.from_options.len().saturating_sub(1);
                dlg.from_cursor = (dlg.from_cursor + 1).min(max);
                return Vec::new();
            }
            KeyCode::Char(' ') => {
                if dlg.from_cursor == 0 {
                    dlg.from_selected.clear();
                } else if let Some(opt) = dlg.from_options.get(dlg.from_cursor)
                {
                    if dlg.from_selected.contains(opt) {
                        dlg.from_selected.retain(|s| s != opt);
                    } else {
                        dlg.from_selected.push(opt.clone());
                    }
                }
                return Vec::new();
            }
            KeyCode::Enter => {
                dlg.from_open = false;
                return Vec::new();
            }
            KeyCode::Tab => {
                dlg.from_open = false;
                dlg.field = GroupDialogField::Name;
                return Vec::new();
            }
            KeyCode::BackTab => {
                dlg.from_open = false;
                dlg.field = GroupDialogField::Rule;
                return Vec::new();
            }
            _ => return Vec::new(),
        }
    }

    match key.code {
        KeyCode::Esc => {
            model.group_dialog = None;
            Vec::new()
        }
        KeyCode::Tab => {
            if let Some(dlg) = model.group_dialog.as_mut() {
                if dlg.field == GroupDialogField::Rule {
                    let r = dlg.rule.text().trim();
                    if !r.is_empty() {
                        if let Err(e) = r.parse::<b2p_app::domain::Rule>() {
                            dlg.error = Some(format!("{e}"));
                        } else {
                            dlg.error = None;
                        }
                    }
                }
                dlg.field = match dlg.field {
                    GroupDialogField::Name => GroupDialogField::Rule,
                    GroupDialogField::Rule => GroupDialogField::From,
                    GroupDialogField::From => GroupDialogField::Name,
                };
            }
            Vec::new()
        }
        KeyCode::BackTab => {
            if let Some(dlg) = model.group_dialog.as_mut() {
                if dlg.field == GroupDialogField::Rule {
                    let r = dlg.rule.text().trim();
                    if !r.is_empty() {
                        if let Err(e) = r.parse::<b2p_app::domain::Rule>() {
                            dlg.error = Some(format!("{e}"));
                        } else {
                            dlg.error = None;
                        }
                    }
                }
                dlg.field = match dlg.field {
                    GroupDialogField::Name => GroupDialogField::From,
                    GroupDialogField::Rule => GroupDialogField::Name,
                    GroupDialogField::From => GroupDialogField::Rule,
                };
            }
            Vec::new()
        }
        KeyCode::Down => {
            if let Some(dlg) = model.group_dialog.as_mut() {
                if dlg.field == GroupDialogField::From {
                    dlg.from_open = true;
                    return Vec::new();
                }
                dlg.field = match dlg.field {
                    GroupDialogField::Name => GroupDialogField::Rule,
                    GroupDialogField::Rule => GroupDialogField::From,
                    GroupDialogField::From => GroupDialogField::Name,
                };
            }
            Vec::new()
        }
        KeyCode::Up => {
            if let Some(dlg) = model.group_dialog.as_mut() {
                dlg.field = match dlg.field {
                    GroupDialogField::Name => GroupDialogField::From,
                    GroupDialogField::Rule => GroupDialogField::Name,
                    GroupDialogField::From => GroupDialogField::Rule,
                };
            }
            Vec::new()
        }
        KeyCode::Char(' ')
            if model
                .group_dialog
                .as_ref()
                .is_some_and(|d| d.field == GroupDialogField::From) =>
        {
            if let Some(dlg) = model.group_dialog.as_mut() {
                dlg.from_open = true;
            }
            Vec::new()
        }
        KeyCode::Enter => {
            let Some(dlg) = model.group_dialog.as_mut() else {
                return Vec::new();
            };
            if dlg.field == GroupDialogField::Name {
                let name = dlg.name.text().trim().to_owned();
                if name.is_empty() {
                    dlg.error = Some("Name cannot be empty".into());
                } else {
                    dlg.error = None;
                    dlg.field = GroupDialogField::Rule;
                }
                return Vec::new();
            }
            let name = dlg.name.text().trim().to_owned();
            if name.is_empty() {
                dlg.field = GroupDialogField::Name;
                dlg.error = Some("Name cannot be empty".into());
                return Vec::new();
            }
            let rule_str = dlg.rule.text().trim();
            if rule_str.is_empty() {
                dlg.field = GroupDialogField::Rule;
                dlg.error = Some("Rule cannot be empty".into());
                return Vec::new();
            }
            let rule = match rule_str.parse::<b2p_app::domain::Rule>() {
                Ok(r) => r,
                Err(e) => {
                    dlg.field = GroupDialogField::Rule;
                    dlg.error = Some(e.to_string());
                    return Vec::new();
                }
            };
            let from = if dlg.from_selected.is_empty() {
                None
            } else {
                Some(dlg.from_selected.clone())
            };

            let edit_idx = dlg.editing_index;
            let group = b2p_app::domain::Group { name, rule, from };

            if let Some(idx) = edit_idx {
                if let Some(gb) = model.groups.groups.get_mut(idx) {
                    gb.group = group;
                }
                model.notice = Some(Notice::info("Group updated"));
            } else {
                model.groups.groups.push(b2p_app::GroupBugs {
                    group,
                    hits: Vec::new(),
                });
                model.groups.selected_group =
                    model.groups.groups.len().saturating_sub(1);
                model.groups.selected_bug = 0;
                model.notice = Some(Notice::info("Group added"));
            }
            model.group_dialog = None;

            let all_groups: Vec<_> = model
                .groups
                .groups
                .iter()
                .map(|gb| gb.group.clone())
                .collect();
            let id = model.next_request_id();
            vec![
                Command::SaveGroups {
                    id,
                    groups: all_groups.clone(),
                },
                Command::PopulateGroups {
                    id: model.next_request_id(),
                    groups: all_groups,
                    saved_searches: model.search.saved.clone(),
                    bypass_cache: false,
                },
            ]
        }
        _ => {
            if let Some(dlg) = model.group_dialog.as_mut() {
                match dlg.field {
                    GroupDialogField::Name => dlg.name.on_key(key),
                    GroupDialogField::Rule => {
                        let is_connector = matches!(
                            key.code,
                            KeyCode::Char('&') | KeyCode::Char('|')
                        );
                        dlg.rule.on_key(key);
                        if is_connector {
                            let text = dlg.rule.text();
                            let cur = dlg.rule.cursor();
                            let before =
                                text[..cur].trim_end_matches(['&', '|', ' ']);
                            if !before.is_empty() {
                                if let Err(e) =
                                    before.parse::<b2p_app::domain::Rule>()
                                {
                                    dlg.error = Some(format!("{e}"));
                                } else {
                                    dlg.error = None;
                                }
                            }
                        } else if dlg.error.is_some() {
                            let r = dlg.rule.text().trim();
                            if !r.is_empty()
                                && r.parse::<b2p_app::domain::Rule>().is_ok()
                            {
                                dlg.error = None;
                            }
                        }
                    }
                    GroupDialogField::From => {}
                }
            }
            Vec::new()
        }
    }
}

fn on_groups_key(model: &mut Model, key: KeyEvent) -> Vec<Command> {
    match key.code {
        KeyCode::Tab => {
            model.groups.focus = match model.groups.focus {
                GroupsFocus::Groups => GroupsFocus::Bugs,
                GroupsFocus::Bugs => GroupsFocus::Groups,
            };
            Vec::new()
        }
        KeyCode::Down | KeyCode::Char('j') => {
            match model.groups.focus {
                GroupsFocus::Groups => {
                    if !model.groups.groups.is_empty() {
                        model.groups.selected_group =
                            (model.groups.selected_group + 1)
                                .min(model.groups.groups.len() - 1);
                        model.groups.selected_bug = 0;
                        model.groups.list_offset.set(0);
                    }
                }
                GroupsFocus::Bugs => {
                    if let Some(gb) = model.groups.selected_group()
                        && !gb.hits.is_empty()
                    {
                        model.groups.selected_bug = (model.groups.selected_bug
                            + 1)
                        .min(gb.hits.len() - 1);
                    }
                }
            }
            Vec::new()
        }
        KeyCode::Up | KeyCode::Char('k') => {
            match model.groups.focus {
                GroupsFocus::Groups => {
                    model.groups.selected_group =
                        model.groups.selected_group.saturating_sub(1);
                    model.groups.selected_bug = 0;
                    model.groups.list_offset.set(0);
                }
                GroupsFocus::Bugs => {
                    model.groups.selected_bug =
                        model.groups.selected_bug.saturating_sub(1);
                }
            }
            Vec::new()
        }
        KeyCode::Enter => {
            if let Some(hit) = model.groups.selected_hit().cloned() {
                let bug_id = hit.bug.id.clone();
                model.details =
                    Some(DetailsState::new(hit.bug.clone(), hit.roles));
                model.push(Screen::Details);
                let id = model.next_request_id();
                model.bug_requests.insert(id, bug_id.clone());
                let mut cmds = vec![
                    Command::open_bug(id, bug_id.clone()),
                    Command::LoadAnnotations {
                        id: model.next_request_id(),
                        bug_id: bug_id.clone(),
                    },
                ];
                cmds.extend(prefetch_package_info_for_bug(model, &bug_id));
                cmds
            } else {
                Vec::new()
            }
        }
        KeyCode::Char('r') => {
            model.groups.loading = true;
            let id = model.next_request_id();
            vec![Command::PopulateGroups {
                id,
                groups: model
                    .groups
                    .groups
                    .iter()
                    .map(|gb| gb.group.clone())
                    .collect(),
                saved_searches: model.search.saved.clone(),
                bypass_cache: true,
            }]
        }
        KeyCode::Char('a') | KeyCode::Char('+') => {
            let mut from_options = vec!["(all)".to_owned()];
            for s in &model.search.saved {
                from_options.push(s.name.clone());
            }
            model.group_dialog = Some(GroupDialogState {
                editing_index: None,
                name: TextInput::new(),
                rule: TextInput::new(),
                from_selected: Vec::new(),
                from_options,
                from_cursor: 0,
                from_open: false,
                field: GroupDialogField::Name,
                error: None,
            });
            Vec::new()
        }
        KeyCode::Char('e') => {
            if let Some(gb) = model.groups.selected_group() {
                let mut name = TextInput::new();
                name.set_text(&gb.group.name);
                let mut rule = TextInput::new();
                rule.set_text(&gb.group.rule.to_string());
                let from_selected = gb.group.from.clone().unwrap_or_default();
                let mut from_options = vec!["(all)".to_owned()];
                for s in &model.search.saved {
                    from_options.push(s.name.clone());
                }
                let from_cursor = if from_selected.is_empty() {
                    0
                } else {
                    from_options
                        .iter()
                        .position(|o| from_selected.contains(o))
                        .unwrap_or(0)
                };
                model.group_dialog = Some(GroupDialogState {
                    editing_index: Some(model.groups.selected_group),
                    name,
                    rule,
                    from_selected,
                    from_options,
                    from_cursor,
                    from_open: false,
                    field: GroupDialogField::Name,
                    error: None,
                });
            }
            Vec::new()
        }
        KeyCode::Char('d') | KeyCode::Char('x') => {
            if !model.groups.groups.is_empty() {
                model.groups.groups.remove(model.groups.selected_group);
                if model.groups.selected_group >= model.groups.groups.len() {
                    model.groups.selected_group =
                        model.groups.groups.len().saturating_sub(1);
                }
                model.groups.selected_bug = 0;
                let all: Vec<_> = model
                    .groups
                    .groups
                    .iter()
                    .map(|gb| gb.group.clone())
                    .collect();
                model.notice = Some(Notice::info("Group deleted"));
                let id = model.next_request_id();
                vec![
                    Command::SaveGroups {
                        id,
                        groups: all.clone(),
                    },
                    Command::PopulateGroups {
                        id: model.next_request_id(),
                        groups: all,
                        saved_searches: model.search.saved.clone(),
                        bypass_cache: false,
                    },
                ]
            } else {
                Vec::new()
            }
        }
        _ => match model.keymap.action(key) {
            Some(Action::Quit) => {
                model.should_quit = true;
                Vec::new()
            }
            Some(Action::Back) => {
                model.back();
                Vec::new()
            }
            Some(Action::Tag) => {
                if let Some(bug_id) = model.selected_bug_id() {
                    model.tag_dialog = Some(TagDialogState {
                        bug_id,
                        input: TextInput::new(),
                    });
                }
                Vec::new()
            }
            Some(Action::Note) => {
                if let Some(bug_id) = model.selected_bug_id() {
                    open_note_dialog(model, bug_id);
                }
                Vec::new()
            }
            Some(Action::Update) => open_update(model, Field::Status),
            Some(Action::Comment) => open_comment(model),
            Some(Action::Link) => {
                if let Some(bug_id) = model.selected_bug_id() {
                    model.package_dialog = Some(PackageDialogState {
                        bug_id,
                        input: TextInput::new(),
                    });
                }
                Vec::new()
            }
            Some(Action::Help) => {
                open_help(model);
                Vec::new()
            }
            _ => Vec::new(),
        },
    }
}

fn on_app_event(model: &mut Model, event: Event) -> Vec<Command> {
    match event {
        Event::SearchDone { id, result } => {
            tracing::debug!(
                id = id.0,
                pending = ?model.search.pending.map(|p| p.0),
                is_ok = result.is_ok(),
                "TUI: SearchDone event received"
            );
            if model.search.pending != Some(id) {
                return Vec::new(); // superseded by a newer search
            }
            model.search.pending = None;
            let record = model.search.pending_record.take();
            match result {
                Ok(outcome) => {
                    model.search.clear_inline_error();
                    if let Some(query_str) = record
                        && !query_str.is_empty()
                    {
                        model.search.recent.retain(|q| q != &query_str);
                        model.search.recent.insert(0, query_str);
                        model.search.recent.truncate(10);
                    }
                    if let SearchOutcome::Hits(ref hits) = outcome {
                        model.offline_trackers =
                            hits.unavailable.iter().map(|(t, _)| *t).collect();
                    }
                    on_search_outcome(model, outcome)
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                    if is_email(model) {
                        model.search.set_inline_error(
                            "Email address not known",
                            INLINE_ERROR_DURATION,
                        );
                    }
                    Vec::new()
                }
            }
        }
        Event::RecentSearchesLoaded { result, .. } => {
            if let Ok(recent) = result {
                model.search.recent = recent;
            }
            Vec::new()
        }
        Event::BugLoaded { id, result } => {
            // An answer to a request we no longer track is ignored.
            let Some(bug_id) = model.bug_requests.remove(&id) else {
                return Vec::new();
            };
            match result {
                Ok(bug) => {
                    model.failed.remove(&bug_id);
                    model.offline_trackers.retain(|t| *t != bug_id.tracker());
                    if let Some(details) = &mut model.details
                        && details.bug_id == bug_id
                    {
                        details.fallback = (*bug).clone();
                    }
                    model.bugs.insert(bug_id, *bug);
                }
                Err(e) => {
                    let tracker = bug_id.tracker();
                    if !model.offline_trackers.contains(&tracker) {
                        model.offline_trackers.push(tracker);
                    }
                    model.failed.insert(bug_id, e.to_string());
                }
            }
            Vec::new()
        }
        event @ Event::DraftLoaded { .. } => {
            crate::edit::on_draft_loaded(model, event);
            Vec::new()
        }
        event @ Event::EmailsChecked { .. } => {
            crate::edit::on_emails_checked(model, event);
            Vec::new()
        }
        event @ Event::PeopleChecked { .. } => {
            crate::edit::on_people_checked(model, event);
            Vec::new()
        }
        event @ Event::UpdateSubmitted { .. } => {
            crate::edit::on_submitted(model, event);
            Vec::new()
        }
        Event::DraftSaved { result, .. } => {
            if let Err(e) = result {
                model.notice =
                    Some(Notice::error(format!("draft not saved: {e}")));
            }
            Vec::new()
        }
        Event::DraftDiscarded { result, .. } => {
            if let Err(e) = result {
                model.notice =
                    Some(Notice::error(format!("draft not discarded: {e}")));
            }
            Vec::new()
        }
        Event::PackageInfoLoaded {
            id,
            package,
            codestream,
            result,
        } => {
            model.packages.pending.remove(&id);
            let key = (package.clone(), codestream.clone());
            match result {
                Ok(info) => {
                    model.offline_build_services.remove(&codestream.instance);
                    model.packages.errors.remove(&key);
                    model.packages.not_found.remove(&key);
                    model.packages.details_loaded.insert(key.clone());
                    let refs = b2p_app::domain::extract_changelog_references(
                        &info.changelog,
                    );
                    model.packages.references.insert(key.clone(), refs);
                    model.packages.package_info.insert(key, *info);
                }
                Err(
                    b2p_app::AppError::Unreachable { .. }
                    | b2p_app::AppError::Unauthorised(_),
                ) => {
                    model
                        .offline_build_services
                        .insert(codestream.instance.clone());
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, "unavailable".to_owned());
                }
                Err(b2p_app::AppError::NotFound(msg)) => {
                    let lower = msg.to_ascii_lowercase();
                    if lower.contains("project not found") {
                        model.packages.not_found.remove(&key);
                        model.packages.errors.insert(
                            key,
                            format!(
                                "project `{}` not found",
                                codestream.project
                            ),
                        );
                    } else {
                        model.packages.errors.remove(&key);
                        model.packages.not_found.insert(key);
                    }
                }
                Err(e) => {
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, e.to_string());
                }
            }
            Vec::new()
        }
        Event::PackageVersionLoaded {
            id,
            package,
            codestream,
            result,
        } => {
            model.packages.pending.remove(&id);
            let key = (package.clone(), codestream.clone());
            match result {
                Ok(ver) => {
                    model.offline_build_services.remove(&codestream.instance);
                    model.packages.errors.remove(&key);
                    model.packages.not_found.remove(&key);
                    let entry =
                        model.packages.package_info.entry(key).or_insert_with(
                            || b2p_app::PackageInfo::empty(package, codestream),
                        );
                    entry.version = ver.version;
                    entry.devel_project = ver.devel_project;
                }
                Err(
                    b2p_app::AppError::Unreachable { .. }
                    | b2p_app::AppError::Unauthorised(_),
                ) => {
                    model
                        .offline_build_services
                        .insert(codestream.instance.clone());
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, "unavailable".to_owned());
                }
                Err(b2p_app::AppError::NotFound(msg)) => {
                    let lower = msg.to_ascii_lowercase();
                    if lower.contains("project not found") {
                        model.packages.not_found.remove(&key);
                        model.packages.errors.insert(
                            key,
                            format!(
                                "project `{}` not found",
                                codestream.project
                            ),
                        );
                    } else {
                        model.packages.errors.remove(&key);
                        model.packages.not_found.insert(key);
                    }
                }
                Err(e) => {
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, e.to_string());
                }
            }
            Vec::new()
        }
        Event::PackageDetailsLoaded {
            id,
            package,
            codestream,
            result,
        } => {
            model.packages.pending.remove(&id);
            let key = (package.clone(), codestream.clone());
            match result {
                Ok(details) => {
                    model.offline_build_services.remove(&codestream.instance);
                    model.packages.errors.remove(&key);
                    model.packages.not_found.remove(&key);
                    model.packages.details_loaded.insert(key.clone());
                    let refs = b2p_app::domain::extract_changelog_references(
                        &details.changelog,
                    );
                    model.packages.references.insert(key.clone(), refs);
                    let entry =
                        model.packages.package_info.entry(key).or_insert_with(
                            || b2p_app::PackageInfo::empty(package, codestream),
                        );
                    entry.changelog = details.changelog;
                    entry.build_status = details.build_status;
                    entry.open_requests = details.open_requests;
                    if model.screen() == Screen::Packages
                        && model.packages.focus != PackagesFocus::List
                    {
                        model.packages.ensure_visible.set(true);
                    }
                }
                Err(
                    b2p_app::AppError::Unreachable { .. }
                    | b2p_app::AppError::Unauthorised(_),
                ) => {
                    model
                        .offline_build_services
                        .insert(codestream.instance.clone());
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, "unavailable".to_owned());
                }
                Err(b2p_app::AppError::NotFound(msg)) => {
                    let lower = msg.to_ascii_lowercase();
                    if lower.contains("project not found") {
                        model.packages.not_found.remove(&key);
                        model.packages.errors.insert(
                            key,
                            format!(
                                "project `{}` not found",
                                codestream.project
                            ),
                        );
                    } else {
                        model.packages.errors.remove(&key);
                        model.packages.not_found.insert(key);
                    }
                }
                Err(e) => {
                    model.packages.not_found.remove(&key);
                    model.packages.errors.insert(key, e.to_string());
                }
            }
            Vec::new()
        }
        Event::AllAnnotationsLoaded { result, .. } => {
            let mut cmds = Vec::new();
            if let Ok(all) = result {
                model.annotations = all;
                if let Some(results) = &mut model.results {
                    results.set_annotations(model.annotations.clone());
                }
                if let Some(details) = &model.details {
                    let bug_id = details.bug_id.clone();
                    cmds.extend(prefetch_package_info_for_bug(model, &bug_id));
                } else if model.screen() == Screen::Packages
                    && let Some(pkg) = model.packages.active_package.clone()
                {
                    cmds.extend(prefetch_linked_bug_summaries(
                        model, &pkg, false,
                    ));
                }
            }
            cmds
        }
        Event::AnnotationsLoaded { bug_id, result, .. } => {
            let mut cmds = Vec::new();
            if let Ok(ann) = result {
                model.annotations.insert(bug_id, ann.clone());
                if let Some(results) = &mut model.results {
                    results.set_annotations(model.annotations.clone());
                }
                for link in &ann.package_links {
                    cmds.extend(prefetch_linked_bug_summaries(
                        model,
                        &link.package,
                        false,
                    ));
                }
            }
            cmds
        }
        Event::TagAdded { result, .. } => {
            match result {
                Ok(tag) => {
                    model.add_tag_to_cache(tag);
                    if let Some(results) = &mut model.results {
                        results.set_annotations(model.annotations.clone());
                    }
                    model.notice = Some(Notice::info("Tag added"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::TagRemoved {
            bug_id,
            name,
            result,
            ..
        } => {
            match result {
                Ok(()) => {
                    model.remove_tag_from_cache(&bug_id, &name);
                    if let Some(results) = &mut model.results {
                        results.set_annotations(model.annotations.clone());
                    }
                    model.notice = Some(Notice::info("Tag removed"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::NoteSaved { result, .. } => {
            match result {
                Ok(note) => {
                    model.save_note_to_cache(note);
                    model.notice = Some(Notice::info("Note saved"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::NoteDeleted {
            bug_id,
            created,
            result,
            ..
        } => {
            match result {
                Ok(()) => {
                    model.delete_note_from_cache(&bug_id, created);
                    model.notice = Some(Notice::info("Note deleted"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::PackageLinkAdded { result, .. } => {
            match result {
                Ok(link) => {
                    model.add_package_link_to_cache(link);
                    if let Some(results) = &mut model.results {
                        results.set_annotations(model.annotations.clone());
                    }
                    model.notice = Some(Notice::info("Package linked"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::PackageLinkRemoved {
            bug_id,
            package,
            result,
            ..
        } => {
            match result {
                Ok(()) => {
                    model.remove_package_link_from_cache(&bug_id, &package);
                    if let Some(results) = &mut model.results {
                        results.set_annotations(model.annotations.clone());
                    }
                    model.notice = Some(Notice::info("Package unlinked"));
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::GroupsPopulated { result, .. } => {
            model.groups.loading = false;
            match result {
                Ok(gb) => {
                    model.groups.groups = gb;
                }
                Err(e) => {
                    model.notice = Some(Notice::error(e.to_string()));
                }
            }
            Vec::new()
        }
        Event::GroupsSaved { result, .. } => {
            if let Err(e) = result {
                model.notice = Some(Notice::error(e.to_string()));
            }
            Vec::new()
        }
    }
}

/// Show a finished search: a Bug ID opens the Bug, and a list of Bugs opens
/// the results screen.
fn on_search_outcome(
    model: &mut Model,
    outcome: SearchOutcome,
) -> Vec<Command> {
    let mut commands = Vec::new();
    let outcome = match outcome {
        SearchOutcome::Bug(bug) => {
            // Already fetched in full: no second request is needed.
            let bug_id = bug.id.clone();
            model.bugs.insert(bug.id.clone(), (*bug).clone());
            model.details = Some(DetailsState::new((*bug).clone(), Vec::new()));
            model.push(Screen::Details);
            commands.extend(prefetch_package_info_for_bug(model, &bug_id));
            SearchOutcome::Bug(bug)
        }
        SearchOutcome::Hits(mut found) => {
            let before = found.hits.len();
            // Apply Status filter (All, Open, Closed).
            match model.search.pending_status {
                StatusFilter::All => {}
                StatusFilter::Open => {
                    found.hits.retain(|hit| hit.bug.status.is_open());
                }
                StatusFilter::Closed => {
                    found.hits.retain(|hit| !hit.bug.status.is_open());
                }
            }
            tracing::debug!(
                pending_status = ?model.search.pending_status,
                before = before,
                after = found.hits.len(),
                "TUI: applied pending status filter to search hits"
            );
            // The Role filter was applied by the search itself.
            let filtered = SearchOutcome::Hits(found.clone());
            model.notice = Some(Notice::info(describe(&filtered)));
            if !found.hits.is_empty() {
                let mut results = ResultsState::new(found.hits);
                results.set_annotations(model.annotations.clone());
                model.results = Some(results);
                model.push(Screen::Results);
                commands = request_details(model);
            }
            filtered
        }
    };
    model.search.last = Some(outcome);
    commands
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
    /// the answer back to the model, as the event loop does. Returns the
    /// commands the answer triggered.
    async fn answer(model: &mut Model, command: Command) -> Vec<Command> {
        let event = test_app().handle(command).await;
        update(model, Msg::App(event))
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

    #[test]
    fn a_held_key_repeats_like_a_press_and_only_a_release_is_ignored() {
        let mut model = Model::new();
        let mut repeat = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        repeat.kind = KeyEventKind::Repeat;
        update(&mut model, Msg::Key(repeat));
        update(&mut model, Msg::Key(repeat));
        assert_eq!(text(&model), "aa");
        repeat.kind = KeyEventKind::Release;
        update(&mut model, Msg::Key(repeat));
        assert_eq!(text(&model), "aa");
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
        let [Command::Search { id, input, .. }] = commands.as_slice() else {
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
    async fn a_bug_id_opens_the_bug_in_the_details_screen() {
        let mut model = typed("boo#1000001");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        let follow_up = answer(&mut model, command).await;

        assert_eq!(model.screen(), Screen::Details);
        // Already fetched in full: nothing more to ask.
        assert!(follow_up.is_empty());
        let id = BugId::Bugzilla(1_000_001);
        assert_eq!(
            model.details.as_ref().map(|d| d.bug_id.clone()),
            Some(id.clone())
        );
        assert!(model.bugs[&id].summary.starts_with("curl: crash"));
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
        assert_eq!(model.screen(), Screen::Results);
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

    #[tokio::test]
    async fn an_unknown_email_shows_an_error_and_keeps_the_text() {
        let mut model = typed("ghost@nowhere.example");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        answer(&mut model, command).await;

        assert_eq!(
            model.notice,
            Some(Notice::error("ghost@nowhere.example not found"))
        );
        assert_eq!(text(&model), "ghost@nowhere.example");
        assert_eq!(model.search.pending, None);
        assert!(model.search.recent.is_empty());
        assert!(model.has_inline_error());
        assert_eq!(
            model
                .search
                .inline_error
                .as_ref()
                .map(|(msg, _)| msg.as_str()),
            Some("Email address not known")
        );
    }

    #[tokio::test]
    async fn inline_error_expires_on_tick() {
        let mut model = typed("ghost@nowhere.example");
        model.search.inline_error = Some((
            "Email address not known".to_owned(),
            tokio::time::Instant::now() - Duration::from_millis(1),
        ));
        assert!(!model.has_inline_error());
        update(&mut model, Msg::Tick);
        assert!(model.search.inline_error.is_none());
    }

    #[tokio::test]
    async fn note_dialog_multiline_editing() {
        let mut model = Model::new();
        let bug_id: BugId = "bsc#1000001".parse().unwrap();
        open_note_dialog(&mut model, bug_id.clone());

        assert!(model.note_dialog.is_some());
        assert!(model.note_dialog.as_ref().unwrap().input.is_multiline());

        for c in "line one".chars() {
            update(&mut model, press(KeyCode::Char(c)));
        }

        let cmds = update(&mut model, press(KeyCode::Enter));
        assert!(cmds.is_empty());
        assert!(model.note_dialog.is_some());

        for c in "line two".chars() {
            update(&mut model, press(KeyCode::Char(c)));
        }

        assert_eq!(
            model.note_dialog.as_ref().unwrap().input.text(),
            "line one\nline two"
        );

        let ctrl_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
        let cmds = update(&mut model, Msg::Key(ctrl_enter));
        assert_eq!(cmds.len(), 1);
        assert!(model.note_dialog.is_none());
        let Command::SaveNote { note, .. } = &cmds[0] else {
            panic!("expected SaveNote command");
        };
        assert_eq!(note.bug_id(), &bug_id);
        assert_eq!(note.text(), "line one\nline two");
    }

    #[tokio::test]
    async fn note_dialog_ctrl_s_saves() {
        let mut model = Model::new();
        let bug_id: BugId = "bsc#1000001".parse().unwrap();
        open_note_dialog(&mut model, bug_id);

        for c in "quick note".chars() {
            update(&mut model, press(KeyCode::Char(c)));
        }

        let ctrl_s = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        let cmds = update(&mut model, Msg::Key(ctrl_s));
        assert_eq!(cmds.len(), 1);
        assert!(model.note_dialog.is_none());
        let Command::SaveNote { note, .. } = &cmds[0] else {
            panic!("expected SaveNote command");
        };
        assert_eq!(note.text(), "quick note");
    }

    #[tokio::test]
    async fn note_dialog_ctrl_j_saves() {
        let mut model = Model::new();
        let bug_id: BugId = "bsc#1000001".parse().unwrap();
        open_note_dialog(&mut model, bug_id);

        for c in "terminal ctrl enter".chars() {
            update(&mut model, press(KeyCode::Char(c)));
        }

        // Ctrl+J is emitted by terminals that map Ctrl+Enter to LF (^J)
        let ctrl_j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
        let cmds = update(&mut model, Msg::Key(ctrl_j));
        assert_eq!(cmds.len(), 1);
        assert!(model.note_dialog.is_none());
        let Command::SaveNote { note, .. } = &cmds[0] else {
            panic!("expected SaveNote command");
        };
        assert_eq!(note.text(), "terminal ctrl enter");
    }

    #[tokio::test]
    async fn note_dialog_esc_cancels() {
        let mut model = Model::new();
        let bug_id: BugId = "bsc#1000001".parse().unwrap();
        open_note_dialog(&mut model, bug_id);

        for c in "discarded".chars() {
            update(&mut model, press(KeyCode::Char(c)));
        }

        let cmds = update(&mut model, press(KeyCode::Esc));
        assert!(cmds.is_empty());
        assert!(model.note_dialog.is_none());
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

    // --- the results screen ------------------------------------------

    use b2p_app::domain::BugId;

    use crate::results::{Column, Panel, ResultsState, SplitBy};
    use crate::testing::{answer_all, searched};

    fn open_bug_ids(commands: &[Command]) -> Vec<BugId> {
        commands
            .iter()
            .map(|c| match c {
                Command::OpenBug { bug_id, .. } => bug_id.clone(),
                other => panic!("expected OpenBug, got {other:?}"),
            })
            .collect()
    }

    fn selected_id(model: &Model) -> BugId {
        let hit = model.results.as_ref().and_then(|r| r.selected_hit());
        hit.map(|h| h.bug.id.clone()).unwrap()
    }

    #[tokio::test]
    async fn a_list_of_bugs_opens_the_results_screen() {
        let (model, commands) = searched("curl").await;

        assert_eq!(model.screen(), Screen::Results);
        let results = model.results.as_ref().unwrap();
        assert!(results.len() > 1 && !results.show_roles);
        // The first Bug's Comments are requested right away.
        assert_eq!(open_bug_ids(&commands), [selected_id(&model)]);
    }

    #[tokio::test]
    async fn the_default_order_puts_the_latest_update_first() {
        let (model, _) = searched("curl").await;
        let dates: Vec<_> = model
            .results
            .as_ref()
            .unwrap()
            .rows()
            .map(|h| h.bug.updated)
            .collect();
        let mut sorted = dates.clone();
        sorted.sort_by(|a, b| b.cmp(a));
        assert_eq!(dates, sorted);
    }

    #[tokio::test]
    async fn an_email_search_shows_the_matched_roles() {
        let (model, _) = searched("alice@example.com").await;
        assert!(model.results.unwrap().show_roles);
    }

    #[tokio::test]
    async fn a_search_without_hits_stays_on_the_search_screen() {
        let (model, commands) = searched("zzzunmatched").await;
        assert_eq!(model.screen(), Screen::Search);
        assert!(commands.is_empty() && model.results.is_none());
        assert_eq!(model.notice, Some(Notice::info("0 Bugs found")));
    }

    #[tokio::test]
    async fn esc_from_a_bug_opened_by_id_returns_to_the_search_box() {
        let (mut model, commands) = searched("bsc#1000001").await;
        assert!(commands.is_empty());
        assert_eq!(model.screen(), Screen::Details);
        update(&mut model, press(KeyCode::Esc));
        assert_eq!(model.screen(), Screen::Search);
        assert!(model.details.is_none() && !model.should_quit);
        assert_eq!(model.search.input.text(), "bsc#1000001");
    }

    #[tokio::test]
    async fn moving_requests_each_bug_once() {
        let (mut model, first) = searched("curl").await;
        let first_id = selected_id(&model);
        assert_eq!(first.len(), 1);

        // Down: a new Bug, so a new request.
        let down = update(&mut model, press(KeyCode::Char('j')));
        let second_id = selected_id(&model);
        assert_ne!(first_id, second_id);
        assert_eq!(open_bug_ids(&down), std::slice::from_ref(&second_id));

        // Back up to the first Bug, whose request is still pending: nothing.
        assert!(update(&mut model, press(KeyCode::Char('k'))).is_empty());
        assert_eq!(selected_id(&model), first_id);

        // Answers arrive; going back and forth never requests again.
        answer_all(&mut model, first).await;
        answer_all(&mut model, down).await;
        assert!(model.bugs.contains_key(&first_id));
        assert!(model.bugs.contains_key(&second_id));
        assert!(update(&mut model, press(KeyCode::Down)).is_empty());
        assert!(update(&mut model, press(KeyCode::Up)).is_empty());
    }

    #[tokio::test]
    async fn selection_stops_at_the_ends_without_requests() {
        let (mut model, _) = searched("curl").await;
        assert!(update(&mut model, press(KeyCode::Up)).is_empty());
        let last = update(&mut model, press(KeyCode::Char('G')));
        assert_eq!(last.len(), 1);
        assert!(update(&mut model, press(KeyCode::End)).is_empty());
        let top = update(&mut model, press(KeyCode::Char('g')));
        // The first Bug is still pending from the search: no new request.
        assert!(top.is_empty());
        assert_eq!(model.results.as_ref().unwrap().selected(), 0);
    }

    #[tokio::test]
    async fn a_failed_fetch_is_remembered_not_retried() {
        let (mut model, commands) = searched("curl").await;
        let id = selected_id(&model);
        let Command::OpenBug { id: request, .. } = commands[0] else {
            panic!("expected OpenBug");
        };
        let failure = Event::BugLoaded {
            id: request,
            result: Err(AppError::Unauthorised("private".into())),
        };
        update(&mut model, Msg::App(failure));

        assert!(model.failed[&id].contains("private"));
        assert!(!model.bugs.contains_key(&id));
        update(&mut model, press(KeyCode::Down));
        assert!(update(&mut model, press(KeyCode::Up)).is_empty());
    }

    #[tokio::test]
    async fn an_answer_to_an_unknown_request_is_ignored() {
        let (mut model, _) = searched("curl").await;
        let stray = Event::BugLoaded {
            id: b2p_app::RequestId(9999),
            result: Err(AppError::NotFound("x".into())),
        };
        assert!(update(&mut model, Msg::App(stray)).is_empty());
        assert!(model.failed.is_empty() && model.bugs.is_empty());
    }

    #[tokio::test]
    async fn tab_moves_the_focus_and_the_keys_then_scroll_the_preview() {
        let (mut model, _) = searched("curl").await;
        let selected = selected_id(&model);
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.results.as_ref().unwrap().focus, Panel::Preview);

        // With the preview focused, j scrolls it and does not move the list.
        let commands = update(&mut model, press(KeyCode::Char('j')));
        let results = model.results.as_ref().unwrap();
        assert!(commands.is_empty());
        assert_eq!(results.preview_scroll.get(), 1);
        assert_eq!(selected_id(&model), selected);
        update(&mut model, press(KeyCode::Char('k')));
        update(&mut model, press(KeyCode::Char('k')));
        let results = model.results.as_ref().unwrap();
        assert_eq!(results.preview_scroll.get(), 0);

        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.results.as_ref().unwrap().focus, Panel::List);
    }

    #[tokio::test]
    async fn s_and_shift_s_change_the_sort_and_keep_the_selection() {
        let (mut model, _) = searched("curl").await;
        update(&mut model, press(KeyCode::Char('j')));
        let selected = selected_id(&model);
        let before = model.results.as_ref().unwrap().sort();

        assert!(update(&mut model, press(KeyCode::Char('s'))).is_empty());
        let after = model.results.as_ref().unwrap().sort();
        assert_ne!(before.column, after.column);
        assert_eq!(selected_id(&model), selected);

        let shift_s = KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT);
        assert!(update(&mut model, Msg::Key(shift_s)).is_empty());
        let reversed = model.results.as_ref().unwrap().sort();
        assert_eq!(reversed.descending, !after.descending);
        assert_eq!(reversed.column, after.column);
        assert_eq!(selected_id(&model), selected);
        assert_ne!(Column::Id, Column::Updated);
    }

    #[tokio::test]
    async fn esc_goes_back_to_the_search_box_with_its_text() {
        let (mut model, _) = searched("curl").await;
        update(&mut model, press(KeyCode::Esc));
        assert_eq!(model.screen(), Screen::Search);
        assert!(!model.should_quit);
        assert_eq!(model.search.input.text(), "curl");
        // And a second Esc leaves the application.
        update(&mut model, press(KeyCode::Esc));
        assert!(model.should_quit);
    }

    #[tokio::test]
    async fn q_goes_back_on_the_results_screen_instead_of_typing() {
        let (mut model, _) = searched("curl").await;
        update(&mut model, press(KeyCode::Char('q')));
        assert_eq!(model.screen(), Screen::Search);
        assert_eq!(model.search.input.text(), "curl");
    }

    // --- filter, split and panels ------------------------------------

    fn results(model: &Model) -> &ResultsState {
        model.results.as_ref().unwrap()
    }

    fn listed(model: &Model) -> Vec<String> {
        results(model)
            .rows()
            .map(|h| h.bug.id.to_string())
            .collect()
    }

    /// A model on the results screen of an email search (15 Bugs).
    async fn on_results() -> Model {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        model
    }

    #[tokio::test]
    async fn slash_opens_the_filter_and_typing_narrows_the_list_live() {
        let mut model = on_results().await;
        let all = results(&model).len();
        update(&mut model, press(KeyCode::Char('/')));
        assert!(results(&model).filtering);

        // `q`, `j` and `s` are typed here, not taken as key bindings.
        type_text(&mut model, "zypper");
        assert_eq!(results(&model).filter_text(), "zypper");
        assert_eq!(listed(&model), ["bsc#1000020", "bsc#1000006"]);
        assert_eq!(model.screen(), Screen::Results);

        type_text(&mut model, " dup");
        assert_eq!(listed(&model), ["bsc#1000006"]);
        update(&mut model, press(KeyCode::Backspace));
        assert_eq!(results(&model).filter_text(), "zypper du");
        assert_eq!(results(&model).total(), all);
    }

    #[tokio::test]
    async fn the_filter_never_asks_the_bug_tracker_for_a_list() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        for c in "systemd".chars() {
            let commands = update(&mut model, press(KeyCode::Char(c)));
            assert!(
                commands
                    .iter()
                    .all(|c| matches!(c, Command::OpenBug { .. })),
                "{commands:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_new_selection_caused_by_the_filter_fetches_that_bug() {
        let mut model = on_results().await;
        // bsc#1000020 was not selected, so its Comments are not loaded.
        let wanted = BugId::Bugzilla(1_000_020);
        assert!(!model.bugs.contains_key(&wanted));
        update(&mut model, press(KeyCode::Char('/')));

        let mut fetched = Vec::new();
        for c in "zypper: ps".chars() {
            let commands = update(&mut model, press(KeyCode::Char(c)));
            fetched.extend(open_bug_ids(&commands));
        }
        assert_eq!(listed(&model), ["bsc#1000020"]);
        // Fetched once, however many keys it took to select it.
        assert_eq!(fetched.iter().filter(|id| **id == wanted).count(), 1);
    }

    #[tokio::test]
    async fn enter_keeps_the_filter_and_esc_removes_it_before_leaving() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_text(&mut model, "curl");
        update(&mut model, press(KeyCode::Enter));
        let r = results(&model);
        assert!(!r.filtering);
        assert_eq!(r.filter_text(), "curl");

        // Keys are bindings again: j moves, q does not type.
        update(&mut model, press(KeyCode::Char('j')));
        assert_eq!(results(&model).filter_text(), "curl");

        // First Esc removes the filter, the second goes back.
        update(&mut model, press(KeyCode::Esc));
        assert_eq!(model.screen(), Screen::Results);
        assert!(results(&model).filter_text().is_empty());
        assert_eq!(results(&model).len(), results(&model).total());
        update(&mut model, press(KeyCode::Esc));
        assert_eq!(model.screen(), Screen::Search);
    }

    #[tokio::test]
    async fn esc_in_the_filter_box_clears_and_closes_it() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_text(&mut model, "curl");
        update(&mut model, press(KeyCode::Esc));
        let r = results(&model);
        assert!(!r.filtering && r.filter_text().is_empty());
        assert_eq!(model.screen(), Screen::Results);
    }

    #[tokio::test]
    async fn arrows_move_the_selection_while_typing_a_filter() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_text(&mut model, "curl");
        let before = results(&model).selected();
        let commands = update(&mut model, press(KeyCode::Down));
        assert_eq!(results(&model).selected(), before + 1);
        assert!(commands.len() <= 1);
        update(&mut model, press(KeyCode::Up));
        assert_eq!(results(&model).selected(), before);
        assert_eq!(results(&model).filter_text(), "curl");
    }

    #[tokio::test]
    async fn ctrl_c_quits_even_in_the_filter_box() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        update(&mut model, ctrl('c'));
        assert!(model.should_quit);
    }

    #[tokio::test]
    async fn a_filter_matching_nothing_leaves_an_empty_safe_list() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_text(&mut model, "zzzzz");
        assert!(results(&model).is_empty());
        for code in [KeyCode::Down, KeyCode::Up, KeyCode::Enter] {
            update(&mut model, press(code));
        }
        for c in ['j', 'k', 'G', 'g', 's', 'b', 'p', 'p', '[', ']'] {
            update(&mut model, press(KeyCode::Char(c)));
        }
    }

    #[tokio::test]
    async fn b_cycles_the_split_and_keeps_the_selected_bug() {
        let mut model = on_results().await;
        let selected = selected_id(&model);
        let mut seen = Vec::new();
        for _ in 0..=SplitBy::ALL.len() {
            update(&mut model, press(KeyCode::Char('b')));
            seen.push(results(&model).split());
            assert_eq!(selected_id(&model), selected);
        }
        let expected: Vec<_> = SplitBy::ALL
            .iter()
            .map(|by| Some(*by))
            .chain([None])
            .collect();
        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn shift_b_removes_the_split_in_one_key() {
        let mut model = on_results().await;
        let selected = selected_id(&model);
        for _ in 0..3 {
            update(&mut model, press(KeyCode::Char('b')));
        }
        assert_eq!(results(&model).split(), Some(SplitBy::Severity));
        // Terminals send `B` with or without the shift flag.
        let shift_b = KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT);
        update(&mut model, Msg::Key(shift_b));
        assert_eq!(results(&model).split(), None);
        assert_eq!(selected_id(&model), selected);
        // Nothing to remove any more: the key is harmless.
        update(&mut model, press(KeyCode::Char('B')));
        assert_eq!(results(&model).split(), None);
        // `b` starts again from the first field.
        update(&mut model, press(KeyCode::Char('b')));
        assert_eq!(results(&model).split(), Some(SplitBy::Status));
    }

    #[tokio::test]
    async fn p_hides_the_preview_and_shows_it_again() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(results(&model).focus, Panel::Preview);

        update(&mut model, press(KeyCode::Char('p')));
        let r = results(&model);
        assert!(!r.show_preview && r.show_list);
        assert_eq!(r.focus, Panel::List, "the focus leaves the hidden panel");
        // Tab has nowhere to go while one panel is hidden.
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(results(&model).focus, Panel::List);

        update(&mut model, press(KeyCode::Char('p')));
        assert!(results(&model).show_preview);
    }

    #[tokio::test]
    async fn the_last_shown_panel_cannot_be_hidden() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('p'))); // preview hidden
        update(&mut model, press(KeyCode::Char('P'))); // would hide both
        let r = results(&model);
        assert!(r.show_list && !r.show_preview);
        assert_eq!(
            model.notice,
            Some(Notice::info("One panel must stay shown"))
        );

        // Same the other way round.
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('P'))); // list hidden
        let r = results(&model);
        assert!(!r.show_list && r.show_preview);
        assert_eq!(r.focus, Panel::Preview);
        update(&mut model, press(KeyCode::Char('p')));
        assert!(results(&model).show_preview);
        assert!(model.notice.is_some());
    }

    #[tokio::test]
    async fn brackets_change_the_bug_when_the_list_is_hidden() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('P')));
        let first = selected_id(&model);

        let next = update(&mut model, press(KeyCode::Char(']')));
        assert_ne!(selected_id(&model), first);
        // The new Bug's Comments are fetched, and j still scrolls only.
        assert_eq!(open_bug_ids(&next), [selected_id(&model)]);
        let scroll = update(&mut model, press(KeyCode::Char('j')));
        assert!(scroll.is_empty());
        assert_eq!(results(&model).preview_scroll.get(), 1);

        update(&mut model, press(KeyCode::Char('[')));
        assert_eq!(selected_id(&model), first);
        // Moving to another Bug starts its preview at the top.
        assert_eq!(results(&model).preview_scroll.get(), 0);
    }

    #[tokio::test]
    async fn the_filter_brings_a_hidden_list_back() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('P')));
        update(&mut model, press(KeyCode::Char('/')));
        let r = results(&model);
        assert!(r.show_list && r.filtering);
        assert_eq!(r.focus, Panel::List);
    }

    // --- the details screen ------------------------------------------

    use crate::model::DetailsState;

    fn details(model: &Model) -> &DetailsState {
        model.details.as_ref().unwrap()
    }

    #[tokio::test]
    async fn enter_opens_the_selected_bug_in_full() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('j')));
        let selected = selected_id(&model);
        update(&mut model, press(KeyCode::Enter));

        assert_eq!(model.screen(), Screen::Details);
        assert_eq!(details(&model).bug_id, selected);
        // What the list knew is kept as the fallback, with the Roles.
        assert_eq!(details(&model).fallback.id, selected);
        assert!(!details(&model).roles.is_empty());
        assert_eq!(details(&model).scroll.offset(), 0);
    }

    #[tokio::test]
    async fn enter_asks_for_the_bug_only_if_it_is_not_known_yet() {
        let (mut model, first) = searched("curl").await;
        // The first fetch is still pending: Enter must not send a second.
        let pending = update(&mut model, press(KeyCode::Enter));
        assert!(pending.is_empty());
        answer_all(&mut model, first).await;
        assert!(model.bugs.contains_key(&details(&model).bug_id));
    }

    #[tokio::test]
    async fn esc_goes_back_to_the_results_with_everything_kept() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_text(&mut model, "zyp");
        update(&mut model, press(KeyCode::Enter)); // keep the filter
        update(&mut model, press(KeyCode::Char('j')));
        let selected = selected_id(&model);

        update(&mut model, press(KeyCode::Enter)); // open the details
        update(&mut model, press(KeyCode::Esc));

        assert_eq!(model.screen(), Screen::Results);
        assert!(model.details.is_none());
        assert_eq!(selected_id(&model), selected);
        assert_eq!(results(&model).filter_text(), "zyp");
        // Another Esc removes the filter, as before.
        update(&mut model, press(KeyCode::Esc));
        assert_eq!(model.screen(), Screen::Results);
        assert!(results(&model).filter_text().is_empty());
    }

    #[tokio::test]
    async fn q_also_goes_back_and_ctrl_c_quits_from_the_details() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Enter));
        update(&mut model, press(KeyCode::Char('q')));
        assert_eq!(model.screen(), Screen::Results);
        update(&mut model, press(KeyCode::Enter));
        update(&mut model, ctrl('c'));
        assert!(model.should_quit);
    }

    #[tokio::test]
    async fn the_details_scroll_with_lines_pages_and_the_ends() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Enter));
        let scroll = |m: &Model| details(m).scroll.offset();

        update(&mut model, press(KeyCode::Char('j')));
        update(&mut model, press(KeyCode::Down));
        assert_eq!(scroll(&model), 2);
        update(&mut model, press(KeyCode::Char('k')));
        assert_eq!(scroll(&model), 1);
        update(&mut model, press(KeyCode::PageDown));
        assert_eq!(scroll(&model), 11);
        update(&mut model, press(KeyCode::PageUp));
        assert_eq!(scroll(&model), 1);
        update(&mut model, press(KeyCode::Char('G')));
        assert_eq!(scroll(&model), u16::MAX);
        update(&mut model, press(KeyCode::Char('g')));
        assert_eq!(scroll(&model), 0);
        // Never below the top.
        update(&mut model, press(KeyCode::Char('k')));
        update(&mut model, press(KeyCode::PageUp));
        assert_eq!(scroll(&model), 0);
    }

    #[tokio::test]
    async fn the_keys_of_the_results_do_nothing_on_the_details() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Enter));
        let selected = selected_id(&model);
        for c in ['/', 's', 'S', 'b', 'p', ']', '['] {
            let commands = update(&mut model, press(KeyCode::Char(c)));
            assert!(commands.is_empty(), "{c}");
        }
        assert_eq!(model.screen(), Screen::Details);
        assert_eq!(selected_id(&model), selected);
        assert_eq!(results(&model).split(), None);
        assert!(!results(&model).filtering);
    }

    #[tokio::test]
    async fn a_bug_that_loads_after_the_screen_opened_is_used_at_once() {
        let (mut model, commands) = searched("curl").await;
        update(&mut model, press(KeyCode::Enter));
        let id = details(&model).bug_id.clone();
        assert!(!model.bugs.contains_key(&id));
        answer_all(&mut model, commands).await;
        assert!(model.bugs.contains_key(&id));
    }

    // --- the help and the spinner ------------------------------------

    fn f1() -> Msg {
        press(KeyCode::F(1))
    }

    #[test]
    fn f1_opens_the_help_on_the_search_screen_where_a_question_mark_is_typed() {
        let mut model = Model::new();
        update(&mut model, press(KeyCode::Char('?')));
        assert!(model.help.is_none());
        assert_eq!(text(&model), "?");

        update(&mut model, f1());
        assert!(model.help.is_some());
        assert_eq!(text(&model), "?", "F1 types nothing");
    }

    #[tokio::test]
    async fn the_question_mark_opens_the_help_outside_the_text_boxes() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('?')));
        assert!(model.help.is_some());
        update(&mut model, press(KeyCode::Esc));
        assert!(model.help.is_none());

        update(&mut model, press(KeyCode::Enter)); // the details
        update(&mut model, press(KeyCode::Char('?')));
        assert!(model.help.is_some());
        assert_eq!(model.screen(), Screen::Details);
    }

    #[tokio::test]
    async fn the_filter_box_types_a_question_mark_but_f1_opens_the_help() {
        let mut model = on_results().await;
        update(&mut model, press(KeyCode::Char('/')));
        update(&mut model, press(KeyCode::Char('?')));
        assert!(model.help.is_none());
        assert_eq!(results(&model).filter_text(), "?");

        update(&mut model, f1());
        assert!(model.help.is_some());
        // The filter box is still open underneath, with its text.
        update(&mut model, f1());
        assert!(model.help.is_none());
        assert!(results(&model).filtering);
        assert_eq!(results(&model).filter_text(), "?");
    }

    #[tokio::test]
    async fn the_help_closes_with_its_own_keys_and_esc_does_not_go_back() {
        for close in [
            press(KeyCode::Esc),
            press(KeyCode::Char('q')),
            press(KeyCode::Char('?')),
            f1(),
        ] {
            let mut model = on_results().await;
            update(&mut model, press(KeyCode::Enter));
            update(&mut model, f1());
            update(&mut model, close.clone());
            assert!(model.help.is_none(), "{close:?}");
            // Closing the help is not leaving the screen below it.
            assert_eq!(model.screen(), Screen::Details, "{close:?}");
            assert!(!model.should_quit);
        }
    }

    #[tokio::test]
    async fn while_the_help_is_open_the_other_keys_do_nothing() {
        let mut model = on_results().await;
        let selected = selected_id(&model);
        update(&mut model, f1());
        for code in [
            KeyCode::Enter,
            KeyCode::Tab,
            KeyCode::Char('/'),
            KeyCode::Char('s'),
            KeyCode::Char('b'),
            KeyCode::Char('p'),
            KeyCode::Char(']'),
        ] {
            let commands = update(&mut model, press(code));
            assert!(commands.is_empty(), "{code:?}");
        }
        assert!(model.help.is_some());
        assert_eq!(model.screen(), Screen::Results);
        assert_eq!(selected_id(&model), selected);
        assert!(
            !results(&model).filtering && results(&model).split().is_none()
        );
    }

    #[tokio::test]
    async fn the_help_scrolls_and_ctrl_c_still_quits() {
        let mut model = on_results().await;
        update(&mut model, f1());
        let scroll = |m: &Model| m.help.as_ref().unwrap().scroll.offset();
        update(&mut model, press(KeyCode::Char('j')));
        update(&mut model, press(KeyCode::Down));
        assert_eq!(scroll(&model), 2);
        update(&mut model, press(KeyCode::PageDown));
        assert!(scroll(&model) > 2);
        update(&mut model, press(KeyCode::Char('g')));
        assert_eq!(scroll(&model), 0);
        // The list underneath did not move.
        assert_eq!(results(&model).selected(), 0);

        update(&mut model, ctrl('c'));
        assert!(model.should_quit);
    }

    #[test]
    fn a_new_help_starts_at_the_top() {
        let mut model = Model::new();
        update(&mut model, f1());
        update(&mut model, press(KeyCode::Char('G')));
        update(&mut model, f1());
        update(&mut model, f1());
        assert_eq!(model.help.as_ref().unwrap().scroll.offset(), 0);
    }

    #[tokio::test]
    async fn the_spinner_turns_only_while_something_loads() {
        let mut model = Model::new();
        assert!(!model.is_loading());
        update(&mut model, Msg::Tick);
        assert_eq!(model.spinner, 0, "a tick while idle changes nothing");

        // A search in flight.
        type_text(&mut model, "curl");
        let command = update(&mut model, press(KeyCode::Enter)).remove(0);
        assert!(model.is_loading());
        update(&mut model, Msg::Tick);
        update(&mut model, Msg::Tick);
        assert_eq!(model.spinner, 2);

        // The answer arrives: the results screen fetches the first Bug.
        let fetch = answer(&mut model, command).await;
        assert!(model.is_loading(), "a Bug is still being fetched");
        update(&mut model, Msg::Tick);
        assert_eq!(model.spinner, 3);

        answer_all(&mut model, fetch).await;
        assert!(!model.is_loading());
        update(&mut model, Msg::Tick);
        assert_eq!(model.spinner, 3, "stopped once everything arrived");
    }
}

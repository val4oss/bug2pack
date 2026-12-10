//! The results screen: the list of Bugs and the preview of the selected one.

use b2p_app::SearchHit;
use b2p_app::domain::Role;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, HighlightSpacing, Row, Table, TableState};

use super::badge::{priority_style, status_style};
use super::text::one_line;
use super::{PRIMARY, UNFOCUSED, panel, preview};
use crate::model::{Model, Zone};
use crate::results::{Column, DisplayRow, Panel, ResultsState};

/// Width of the Role column, shown for email searches: the first Role and
/// how many more matched, like `assignee+2`.
const ROLE_WIDTH: u16 = 10;

/// The summary is never given less than this many columns.
const MIN_SUMMARY: u16 = 20;

/// Drawn before the selected row; the other rows get blanks of the same
/// width so the columns stay aligned.
const ARROW: &str = "▸ ";

/// Width of [`ARROW`] in columns.
const ARROW_WIDTH: u16 = 2;

/// Very light background of the selected row when the list has the focus.
const SELECTED_BG: Color = Color::Rgb(0x24, 0x3B, 0x30);

/// The same, when the other panel has the focus.
const SELECTED_BG_DIM: Color = Color::Rgb(0x2A, 0x2A, 0x2A);

/// A column as shown: the Role that matched, or a Bug column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Role,
    Bug(Column),
}

impl Shown {
    fn width(self) -> u16 {
        match self {
            Self::Role => ROLE_WIDTH,
            Self::Bug(Column::Id) => 11,
            Self::Bug(Column::Priority) => 3,
            // `Enhancement`, the longest severity of SUSE Bugzilla.
            Self::Bug(Column::Severity) => 11,
            // The longest known Status, `IN_PROGRESS`, with a space on each
            // side so that its coloured background has some padding.
            Self::Bug(Column::Status) => 13,
            Self::Bug(Column::Updated) => 10,
            Self::Bug(Column::Summary) => MIN_SUMMARY,
        }
    }
}

/// The columns that fit in `width`, in display order.
///
/// The Bug ID and the summary always stay. The column the list is sorted on
/// comes next, so that its sort arrow is always visible. The others are
/// dropped, least important first (severity, priority, date, Status, Role).
fn visible_columns(width: u16, show_roles: bool, sorted: Column) -> Vec<Shown> {
    let by_importance = [
        Shown::Role,
        Shown::Bug(Column::Status),
        Shown::Bug(Column::Updated),
        Shown::Bug(Column::Priority),
        Shown::Bug(Column::Severity),
    ];
    let mut used = Shown::Bug(Column::Id).width()
        + Shown::Bug(Column::Summary).width()
        + 1
        + ARROW_WIDTH;
    let mut chosen = vec![Shown::Bug(Column::Id), Shown::Bug(Column::Summary)];

    let sorted = Shown::Bug(sorted);
    if !chosen.contains(&sorted) && used + sorted.width() < width {
        used += sorted.width() + 1;
        chosen.push(sorted);
    }
    for column in by_importance {
        if column == Shown::Role && !show_roles || chosen.contains(&column) {
            continue;
        }
        let needed = column.width() + 1;
        // Stop at the first column that does not fit: a less important one
        // never takes the place of a more important one.
        if used + needed > width {
            break;
        }
        used += needed;
        chosen.push(column);
    }
    let display_order = [
        Shown::Role,
        Shown::Bug(Column::Id),
        Shown::Bug(Column::Priority),
        Shown::Bug(Column::Severity),
        Shown::Bug(Column::Status),
        Shown::Bug(Column::Summary),
        Shown::Bug(Column::Updated),
    ];
    display_order
        .into_iter()
        .filter(|c| chosen.contains(c))
        .collect()
}

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let Some(results) = model.results.as_ref() else {
        return;
    };
    match (results.show_list, results.show_preview) {
        (true, true) => {
            let split = Layout::horizontal([
                Constraint::Percentage(60),
                Constraint::Percentage(40),
            ]);
            let [list, preview] = area.layout(&split);
            render_list(model, results, frame, list);
            preview::render(model, results, frame, preview);
        }
        // The other panel takes the whole screen.
        (true, false) => render_list(model, results, frame, area),
        (false, _) => preview::render(model, results, frame, area),
    }
}

/// The title of the list panel: how many Bugs, of how many when filtered,
/// and the field it is split by.
fn list_title(results: &ResultsState) -> String {
    let mut title = if results.len() == results.total() {
        format!("Bugs ({})", results.len())
    } else {
        format!("Bugs ({} of {})", results.len(), results.total())
    };
    if let Some(by) = results.split() {
        title.push_str(&format!(" · by {}", by.title()));
    }
    title
}

fn render_list(
    model: &Model,
    results: &ResultsState,
    frame: &mut Frame,
    area: Rect,
) {
    let focused = results.focus == Panel::List;
    let block = panel(&list_title(results), focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // The filter line sits at the bottom of the panel while it is open or
    // while a filter is in force.
    let show_filter = results.filtering || !results.filter_text().is_empty();
    let (table_area, filter_area) = if show_filter && inner.height > 1 {
        let split =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]);
        let [table, filter] = inner.layout(&split);
        (table, Some(filter))
    } else {
        (inner, None)
    };

    model.register(table_area, "Bug list", Zone::Plain);
    let sort = results.sort();
    let columns =
        visible_columns(table_area.width, results.show_roles, sort.column);

    let header = Row::new(columns.iter().map(|shown| {
        let mut title = match shown {
            Shown::Role => "Role".to_owned(),
            Shown::Bug(column) => column.title().to_owned(),
        };
        if *shown == Shown::Bug(sort.column) {
            title.push_str(if sort.descending { " ▼" } else { " ▲" });
        }
        Cell::from(title)
    }))
    .style(Style::new().add_modifier(Modifier::BOLD));

    // Only a light tint marks the selected row. It is the style of the row,
    // so cells with their own background (the Status) keep it.
    let tint = Style::new()
        .bg(if focused {
            SELECTED_BG
        } else {
            SELECTED_BG_DIM
        })
        .add_modifier(Modifier::BOLD);
    let display = results.display_rows();
    let rows: Vec<Row> = display
        .iter()
        .map(|row| match row {
            // Left empty: the heading is drawn over it below, because a
            // cell cannot span several columns.
            DisplayRow::Group { .. } => Row::new(Vec::<Cell>::new()),
            DisplayRow::Bug { hit, selected } => {
                let row =
                    Row::new(columns.iter().map(|shown| cell(hit, *shown)));
                if *selected { row.style(tint) } else { row }
            }
        })
        .collect();
    let selected_row = display
        .iter()
        .position(|r| matches!(r, DisplayRow::Bug { selected: true, .. }));

    let widths: Vec<Constraint> = columns
        .iter()
        .map(|shown| match shown {
            Shown::Bug(Column::Summary) => Constraint::Fill(1),
            other => Constraint::Length(other.width()),
        })
        .collect();

    let arrow = Style::new().fg(if focused { PRIMARY } else { UNFOCUSED });
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        // Keep the room for the arrow even when no row is selected (an
        // empty list), so the columns do not jump.
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_symbol(Line::styled(ARROW, arrow));

    let mut state = TableState::default()
        .with_offset(results.list_offset.get())
        .with_selected(selected_row);
    frame.render_stateful_widget(table, table_area, &mut state);
    results.list_offset.set(state.offset());

    // The headings go over the rows left empty for them. The header row of
    // the table takes the first line.
    let first_row_y = table_area.y.saturating_add(1);
    for (i, row) in display.iter().enumerate().skip(state.offset()) {
        let DisplayRow::Group { label, count } = row else {
            continue;
        };
        let line = u16::try_from(i - state.offset()).unwrap_or(u16::MAX);
        let y = first_row_y.saturating_add(line);
        if y >= table_area.bottom() {
            break;
        }
        let x = table_area.x.saturating_add(ARROW_WIDTH);
        let width = table_area.width.saturating_sub(ARROW_WIDTH);
        let text = format!("── {} ({count}) ", one_line(label));
        let heading = Line::styled(text, Style::new().fg(PRIMARY).bold());
        frame.render_widget(heading, Rect::new(x, y, width, 1));
    }

    if results.is_empty() && table_area.height > 1 {
        let message =
            Line::styled("No Bug matches the filter", Style::new().dim());
        let area = Rect::new(table_area.x, first_row_y, table_area.width, 1);
        frame.render_widget(message, area);
    }
    if let Some(filter_area) = filter_area {
        render_filter(results, frame, filter_area);
    }
}

/// Configuration options for rendering a Bug table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BugTableOptions<'a> {
    /// Index of the selected row, if any.
    pub selected: Option<usize>,
    /// Whether the table panel has keyboard focus.
    pub focused: bool,
    /// Whether to display the Role column.
    pub show_roles: bool,
    /// Optional active sort column and direction.
    pub sort: Option<crate::results::Sort>,
    /// Table scroll offset cell.
    pub offset: &'a std::cell::Cell<usize>,
}

/// Draw a table of Bugs: columns fitted to width, row selection, and
/// cell formatting (Status chips, Priority styles, etc.).
pub(crate) fn render_bug_table(
    frame: &mut Frame,
    area: Rect,
    hits: &[SearchHit],
    options: BugTableOptions<'_>,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let sort_col = options
        .sort
        .as_ref()
        .map(|s| s.column)
        .unwrap_or(Column::Id);
    let columns = visible_columns(area.width, options.show_roles, sort_col);

    let header = Row::new(columns.iter().map(|shown| {
        let mut title = match shown {
            Shown::Role => "Role".to_owned(),
            Shown::Bug(column) => column.title().to_owned(),
        };
        if let Some(sort) = options.sort
            && *shown == Shown::Bug(sort.column)
        {
            title.push_str(if sort.descending { " ▼" } else { " ▲" });
        }
        Cell::from(title)
    }))
    .style(Style::new().add_modifier(Modifier::BOLD));

    let tint = Style::new()
        .bg(if options.focused {
            SELECTED_BG
        } else {
            SELECTED_BG_DIM
        })
        .add_modifier(Modifier::BOLD);

    let rows: Vec<Row> = hits
        .iter()
        .enumerate()
        .map(|(i, hit)| {
            let row = Row::new(columns.iter().map(|shown| cell(hit, *shown)));
            if Some(i) == options.selected {
                row.style(tint)
            } else {
                row
            }
        })
        .collect();

    let widths: Vec<Constraint> = columns
        .iter()
        .map(|shown| match shown {
            Shown::Bug(Column::Summary) => Constraint::Fill(1),
            other => Constraint::Length(other.width()),
        })
        .collect();

    let arrow =
        Style::new().fg(if options.focused { PRIMARY } else { UNFOCUSED });
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_symbol(Line::styled(ARROW, arrow));

    let mut state = TableState::default()
        .with_offset(options.offset.get())
        .with_selected(options.selected);
    frame.render_stateful_widget(table, area, &mut state);
    options.offset.set(state.offset());
}

/// The filter line: `/` and the text, with the terminal cursor in it while
/// the box is open.
fn render_filter(results: &ResultsState, frame: &mut Frame, area: Rect) {
    let editing = results.filtering;
    let prompt_style = if editing {
        Style::new().fg(PRIMARY).bold()
    } else {
        Style::new().fg(UNFOCUSED)
    };
    let split =
        Layout::horizontal([Constraint::Length(2), Constraint::Fill(1)]);
    let [prompt, field] = area.layout(&split);
    frame.render_widget(Line::styled("/ ", prompt_style), prompt);

    let input = results.filter_input();
    let cursor = Line::from(input.before_cursor()).width();
    let visible = usize::from(field.width);
    let scroll = cursor.saturating_sub(visible.saturating_sub(1));
    let scroll = u16::try_from(scroll).unwrap_or(u16::MAX);
    frame.render_widget(
        ratatui::widgets::Paragraph::new(input.text()).scroll((0, scroll)),
        field,
    );
    if editing && field.width > 0 {
        let x = u16::try_from(cursor)
            .unwrap_or(u16::MAX)
            .saturating_sub(scroll);
        frame.set_cursor_position(ratatui::layout::Position::new(
            field.x.saturating_add(x.min(field.width - 1)),
            field.y,
        ));
    }
}

/// One cell of the list.
fn cell(hit: &SearchHit, shown: Shown) -> Cell<'static> {
    let bug = &hit.bug;
    match shown {
        Shown::Role => Cell::from(role_cell(&hit.roles)),
        Shown::Bug(Column::Id) => Cell::from(bug.id.to_string()),
        // "P2 - High" is shortened to "P2" and coloured by its level.
        Shown::Bug(Column::Priority) => {
            let Some(priority) = bug.priority.as_deref() else {
                return Cell::default();
            };
            let level = one_line(priority.split(" - ").next().unwrap_or(""));
            Cell::from(Span::styled(level, priority_style(priority)))
        }
        Shown::Bug(Column::Severity) => Cell::from(
            bug.severity.as_deref().map(one_line).unwrap_or_default(),
        ),
        // A chip: the name with a space on each side, on a light background
        // when the Status is a known one.
        Shown::Bug(Column::Status) => {
            let native = bug.status.native();
            let text = format!(" {} ", one_line(native));
            match status_style(native) {
                Some(style) => Cell::from(Span::styled(text, style)),
                None => Cell::from(text),
            }
        }
        Shown::Bug(Column::Summary) => Cell::from(one_line(&bug.summary)),
        Shown::Bug(Column::Updated) => Cell::from(
            bug.updated
                .map(|t| t.strftime("%Y-%m-%d").to_string())
                .unwrap_or_default(),
        ),
    }
}

/// The Role column: the first Role, and how many more matched.
fn role_cell(roles: &[Role]) -> String {
    match roles {
        [] => String::new(),
        [only] => role_name(*only).to_owned(),
        [first, rest @ ..] => format!("{}+{}", role_name(*first), rest.len()),
    }
}

/// The lower-case name of a Role, as shown in the Role column.
pub(super) fn role_name(role: Role) -> &'static str {
    match role {
        Role::Assignee => "assignee",
        Role::Reporter => "reporter",
        Role::Cc => "cc",
        Role::Needinfo => "needinfo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Columns for a list sorted on the Bug ID, which is always shown.
    fn columns(width: u16, show_roles: bool) -> Vec<Shown> {
        visible_columns(width, show_roles, Column::Id)
    }

    /// The width the columns need, with their spacing and the arrow.
    fn needed(columns: &[Shown]) -> u16 {
        let widths: u16 = columns.iter().map(|c| c.width()).sum();
        let spacing =
            u16::try_from(columns.len()).unwrap_or(0).saturating_sub(1);
        widths + spacing + ARROW_WIDTH
    }

    #[test]
    fn a_wide_list_shows_every_column() {
        assert_eq!(
            columns(120, false),
            [
                Shown::Bug(Column::Id),
                Shown::Bug(Column::Priority),
                Shown::Bug(Column::Severity),
                Shown::Bug(Column::Status),
                Shown::Bug(Column::Summary),
                Shown::Bug(Column::Updated),
            ]
        );
    }

    #[test]
    fn the_role_column_comes_first_when_asked_for() {
        assert_eq!(columns(120, true)[0], Shown::Role);
        assert_ne!(columns(120, false)[0], Shown::Role);
    }

    #[test]
    fn the_role_cell_shows_the_first_role_and_a_count() {
        assert_eq!(role_cell(&[]), "");
        assert_eq!(role_cell(&[Role::Cc]), "cc");
        assert_eq!(
            role_cell(&[Role::Assignee, Role::Reporter, Role::Cc]),
            "assignee+2"
        );
        assert!("assignee+3".len() <= usize::from(ROLE_WIDTH));
    }

    #[test]
    fn a_small_column_never_replaces_a_more_important_one() {
        // One column short of Status: Priority, which is narrower, must not
        // appear in its place.
        let base = needed(&columns(0, false));
        let too_narrow_for_status = base + Shown::Bug(Column::Status).width();
        assert_eq!(columns(too_narrow_for_status, false).len(), 2);
    }

    #[test]
    fn narrow_lists_drop_columns_least_important_first() {
        for w in 0..140 {
            let shown = columns(w, true);
            // The Bug ID and the summary always stay.
            assert!(shown.contains(&Shown::Bug(Column::Id)));
            assert!(shown.contains(&Shown::Bug(Column::Summary)));
            // Whenever there was room for more than the two, they fit.
            if shown.len() > 2 {
                assert!(needed(&shown) <= w, "width {w}: {shown:?}");
            }
        }
        assert!(!columns(70, true).contains(&Shown::Bug(Column::Severity)));
        assert!(columns(70, true).contains(&Shown::Bug(Column::Status)));
        assert_eq!(
            columns(35, true),
            [Shown::Bug(Column::Id), Shown::Bug(Column::Summary)]
        );
    }

    #[test]
    fn the_sorted_column_is_shown_even_when_it_would_be_dropped() {
        // At 70 columns Severity does not fit, unless the list is sorted on
        // it: then its sort arrow must be visible.
        assert!(!columns(70, false).contains(&Shown::Bug(Column::Severity)));
        let sorted = visible_columns(70, false, Column::Severity);
        assert!(sorted.contains(&Shown::Bug(Column::Severity)));
        assert!(needed(&sorted) <= 70, "{sorted:?}");
        // It does not push the Bug ID or the summary out, whatever the width.
        for w in 0..140 {
            for column in Column::ALL {
                let shown = visible_columns(w, false, column);
                assert!(shown.contains(&Shown::Bug(Column::Id)));
                assert!(shown.contains(&Shown::Bug(Column::Summary)));
                if shown.len() > 2 {
                    assert!(needed(&shown) <= w, "{w} {column:?} {shown:?}");
                }
            }
        }
    }

    #[test]
    fn every_sortable_title_leaves_room_for_the_sort_arrow() {
        for column in Column::ALL {
            let with_arrow = format!("{} ▼", column.title());
            let width = Shown::Bug(column).width();
            let room = usize::from(width);
            // The summary has no fixed width: it takes what is left.
            if column != Column::Summary {
                assert!(
                    with_arrow.chars().count() <= room,
                    "{with_arrow:?} does not fit in {room} columns"
                );
            }
        }
    }
}

#[cfg(test)]
mod view_tests {
    use b2p_app::domain::BugId;
    use b2p_app::{AppError, Command, Event, RequestId};
    use ratatui::style::Color;

    use crate::model::Model;
    use crate::testing::{
        answer_all, buffer_after, press, render, searched, type_text,
    };
    use crate::update::{Msg, update};
    use crate::view::{PRIMARY, view};
    use ratatui::crossterm::event::KeyCode;

    fn screen(model: &Model, w: u16, h: u16) -> String {
        render(w, h, |f| view(model, f))
    }

    /// Move down until the Bug `n` is selected; return the fetches that
    /// moving triggered.
    fn select(model: &mut Model, n: u64) -> Vec<Command> {
        let target = BugId::Bugzilla(n);
        let mut commands = Vec::new();
        for _ in 0..40 {
            let hit = model.results.as_ref().and_then(|r| r.selected_hit());
            if hit.is_some_and(|h| h.bug.id == target) {
                return commands;
            }
            commands.extend(update(model, press(KeyCode::Char('j'))));
        }
        panic!("bsc#{n} is not in the results");
    }

    #[tokio::test]
    async fn keyword_results_with_the_first_preview_loading() {
        let (model, _) = searched("curl").await;
        insta::assert_snapshot!(screen(&model, 120, 30));
    }

    #[tokio::test]
    async fn email_results_show_the_matched_roles() {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        insta::assert_snapshot!(screen(&model, 120, 30));
    }

    #[tokio::test]
    async fn a_preview_with_threads_private_comments_and_needinfo() {
        // bsc#1000002: a CVE Bug with private Comments and nested Replies.
        let (mut model, commands) = searched("CVE-2024-1001").await;
        answer_all(&mut model, commands).await;
        let fetches = select(&mut model, 1_000_002);
        answer_all(&mut model, fetches).await;
        let shown = screen(&model, 120, 40);
        assert!(shown.contains("[private]"));
        assert!(shown.contains("↳ #1"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn a_failed_fetch_shows_why_in_the_preview() {
        let (mut model, commands) = searched("curl").await;
        let Command::OpenBug { id, .. } = commands[0] else {
            panic!("expected OpenBug");
        };
        let failure = Event::BugLoaded {
            id,
            result: Err(AppError::Unauthorised("private Bug".into())),
        };
        update(&mut model, Msg::App(failure));
        let shown = screen(&model, 120, 30);
        assert!(shown.contains("Comments unavailable: not authorised"));
    }

    #[tokio::test]
    async fn a_narrow_terminal_drops_columns_but_keeps_the_summary() {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        insta::assert_snapshot!(screen(&model, 70, 20));
    }

    #[tokio::test]
    async fn the_sort_indicator_follows_the_sorted_column() {
        let (mut model, _) = searched("curl").await;
        assert!(screen(&model, 120, 30).contains("Updated ▼"));
        update(&mut model, press(KeyCode::Char('s'))); // next: Bug
        let shown = screen(&model, 120, 30);
        assert!(shown.contains("Bug ▼") && !shown.contains("Updated ▼"));
        let shift_s = ratatui::crossterm::event::KeyEvent::new(
            KeyCode::Char('S'),
            ratatui::crossterm::event::KeyModifiers::SHIFT,
        );
        update(&mut model, Msg::Key(shift_s));
        assert!(screen(&model, 120, 30).contains("Bug ▲"));
    }

    #[tokio::test]
    async fn the_focused_panel_is_drawn_in_the_primary_colour() {
        let (mut model, _) = searched("curl").await;
        // The list takes 60% of 120 columns; its corner is at row 1 (row 0 is tabs).
        let list_corner = (0, 1);
        let preview_corner = (72, 1);
        let colours = |model: &Model| {
            let buffer = buffer_after(120, 30, |f| view(model, f));
            (buffer[list_corner].fg, buffer[preview_corner].fg)
        };
        assert_eq!(colours(&model), (PRIMARY, Color::DarkGray));
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(colours(&model), (Color::DarkGray, PRIMARY));
    }

    /// The first Bug row is row 3: row 0 is top tabs, row 1 border, row 2 titles.
    const FIRST_ROW: u16 = 3;

    #[tokio::test]
    async fn the_selected_row_has_an_arrow_and_only_a_light_tint() {
        let (model, _) = searched("curl").await;
        let buffer = buffer_after(120, 30, |f| view(&model, f));
        // An arrow in the primary colour, then the Bug ID one column later.
        assert_eq!(buffer[(1, FIRST_ROW)].symbol(), "▸");
        assert_eq!(buffer[(1, FIRST_ROW)].fg, PRIMARY);
        assert_eq!(buffer[(3, FIRST_ROW)].symbol(), "b");
        // The row has a light background that is not the primary colour,
        // and the text keeps its own colour instead of turning black.
        let tint = buffer[(5, FIRST_ROW)].bg;
        assert_ne!(tint, PRIMARY);
        assert_ne!(tint, Color::Reset);
        assert_ne!(buffer[(5, FIRST_ROW)].fg, Color::Black);
        // The other rows have neither the arrow nor the tint.
        assert_eq!(buffer[(1, FIRST_ROW + 1)].symbol(), " ");
        assert_ne!(buffer[(5, FIRST_ROW + 1)].bg, tint);
        assert_ne!(buffer[(1, FIRST_ROW - 1)].symbol(), "▸");
    }

    #[tokio::test]
    async fn the_arrow_and_tint_dim_when_the_preview_has_the_focus() {
        let (mut model, _) = searched("curl").await;
        let tint = |model: &Model| {
            let buffer = buffer_after(120, 30, |f| view(model, f));
            (buffer[(1, FIRST_ROW)].fg, buffer[(5, FIRST_ROW)].bg)
        };
        let (arrow, bg) = tint(&model);
        update(&mut model, press(KeyCode::Tab));
        let (dim_arrow, dim_bg) = tint(&model);
        assert_eq!(arrow, PRIMARY);
        assert_eq!(dim_arrow, Color::DarkGray);
        assert_ne!(bg, dim_bg);
    }

    /// The text and style of the first cell of a row, from the right column.
    fn cell_at(model: &Model, x: u16, y: u16) -> (String, Color, Color) {
        let buffer = buffer_after(120, 30, |f| view(model, f));
        let cell = &buffer[(x, y)];
        (cell.symbol().to_owned(), cell.fg, cell.bg)
    }

    /// The column where the header `title` starts, found in the titles row.
    fn title_x(model: &Model, title: &str) -> u16 {
        let shown = screen(model, 120, 30);
        let row = shown.lines().nth(2).unwrap_or_default();
        let at = row
            .find(title)
            .unwrap_or_else(|| panic!("no {title} in {row}"));
        // `find` counts bytes; the quote opens the row and borders are
        // multi-byte, so count characters.
        let x = row[..at].chars().count();
        u16::try_from(x).unwrap_or(0) - 1
    }

    #[tokio::test]
    async fn priorities_are_coloured_by_level() {
        let (model, _) = searched("curl").await;
        let x = title_x(&model, "P");
        // The default order lists bsc#1000029 (P4) first, then P2, P3, P3.
        let colour = |row| cell_at(&model, x, FIRST_ROW + row).1;
        assert_eq!(colour(0), Color::Gray);
        assert_eq!(colour(1), Color::Rgb(0xE6, 0x7E, 0x22));
        assert_eq!(colour(2), Color::Yellow);
    }

    #[tokio::test]
    async fn a_known_status_is_a_chip_on_a_light_background() {
        let (model, _) = searched("curl").await;
        let x = title_x(&model, "Status");
        // First row: RESOLVED, with a space of padding on each side.
        let (pad, _, pad_bg) = cell_at(&model, x, FIRST_ROW);
        let (letter, fg, bg) = cell_at(&model, x + 1, FIRST_ROW);
        assert_eq!((pad.as_str(), letter.as_str()), (" ", "R"));
        assert_eq!(fg, Color::Black);
        assert_eq!(bg, Color::Rgb(0xA8, 0xE0, 0xB4));
        assert_eq!(pad_bg, bg, "the padding is part of the chip");
        // Second row: IN_PROGRESS has a different background.
        let (_, _, other) = cell_at(&model, x + 1, FIRST_ROW + 1);
        assert_ne!(other, bg);
    }

    #[tokio::test]
    async fn the_status_chip_keeps_its_colour_on_the_selected_row() {
        let (mut model, _) = searched("curl").await;
        let x = title_x(&model, "Status");
        let chip = |m: &Model| cell_at(m, x + 1, FIRST_ROW).2;
        let selected = chip(&model);
        update(&mut model, press(KeyCode::Char('j')));
        // Once the row is no longer selected, its Status looks the same.
        assert_eq!(chip(&model), selected);
        assert_eq!(selected, Color::Rgb(0xA8, 0xE0, 0xB4));
    }

    /// The (x, y) of the first cell of the value of `label` in the preview,
    /// found by reading the screen to the right of the list (column 73 on
    /// a 120 columns screen).
    fn preview_value(model: &Model, label: &str) -> (u16, u16) {
        let shown = screen(model, 120, 30);
        for (y, row) in shown.lines().enumerate() {
            let preview: String = row.chars().skip(1 + 72 + 1).collect();
            if preview.starts_with(label) {
                // The label is padded to 10 columns, then a space.
                return (72 + 1 + 11, u16::try_from(y).unwrap_or(0));
            }
        }
        panic!("no {label} in the preview:\n{shown}");
    }

    #[tokio::test]
    async fn the_preview_colours_the_status_and_the_priority_too() {
        let (model, _) = searched("curl").await;
        // The first Bug is RESOLVED with priority P4. The chip's padding
        // sits in the gap before the value, so its text is aligned.
        let (x, y) = preview_value(&model, "Status");
        let (pad, _, pad_bg) = cell_at(&model, x - 1, y);
        let (letter, fg, bg) = cell_at(&model, x, y);
        assert_eq!((pad.as_str(), letter.as_str()), (" ", "R"));
        assert_eq!((fg, bg), (Color::Black, Color::Rgb(0xA8, 0xE0, 0xB4)));
        assert_eq!(pad_bg, bg);
        // The openness right after the chip is plain text.
        let (open, _, after) = cell_at(&model, x + 9, y);
        assert_eq!(open, "(");
        assert_ne!(after, bg);

        let (x, y) = preview_value(&model, "Priority");
        assert_eq!(cell_at(&model, x, y).1, Color::Gray);
    }

    #[tokio::test]
    async fn the_sort_arrow_shows_on_every_column_in_turn() {
        // Sort on each column in turn at the width of a real terminal:
        // every one must show its arrow, including the narrow ones.
        let (mut model, _) = searched("curl").await;
        for _ in 0..crate::results::Column::ALL.len() {
            let shown = screen(&model, 120, 30);
            let titles = shown.lines().nth(2).unwrap_or_default().to_owned();
            assert!(titles.contains("▼"), "no sort arrow in {titles}");
            update(&mut model, press(KeyCode::Char('s')));
        }
        // Check the titles that were too long for their column.
        for title in ["P ▼", "Sev ▼"] {
            let mut model = searched("curl").await.0;
            for _ in 0..8 {
                if screen(&model, 120, 30).contains(title) {
                    break;
                }
                update(&mut model, press(KeyCode::Char('s')));
            }
            assert!(screen(&model, 120, 30).contains(title), "{title}");
        }
    }

    #[tokio::test]
    async fn the_list_scrolls_only_when_the_selection_leaves_the_screen() {
        // A short screen: 9 rows leave 4 for the Bugs (tabs + borders + bar).
        let (mut model, _) = searched("a").await;
        assert!(model.results.as_ref().unwrap().len() > 8);
        let offset = |m: &Model| m.results.as_ref().unwrap().list_offset.get();
        // Only the list columns: the preview changes with the selection.
        let first_row = |m: &Model| {
            let shown = screen(m, 120, 9);
            let row = shown.lines().nth(3)?;
            // Skip the quote, the border and the two arrow columns.
            Some(row.chars().skip(4).take(60).collect::<String>())
        };

        let before = first_row(&model);
        for _ in 0..3 {
            update(&mut model, press(KeyCode::Char('j')));
        }
        // Still in view: nothing scrolled, the same first row is shown.
        assert_eq!(first_row(&model), before);
        assert_eq!(offset(&model), 0);

        update(&mut model, press(KeyCode::Char('G')));
        screen(&model, 120, 9);
        assert!(offset(&model) > 0);

        // Moving up one row inside the view does not scroll again.
        let scrolled = offset(&model);
        update(&mut model, press(KeyCode::Char('k')));
        screen(&model, 120, 9);
        assert_eq!(offset(&model), scrolled);
    }

    #[tokio::test]
    async fn hostile_text_cannot_reach_the_terminal() {
        let (mut model, commands) = searched("curl").await;
        answer_all(&mut model, commands).await;
        // Make the selected Bug's loaded copy carry control characters.
        let id = model
            .results
            .as_ref()
            .unwrap()
            .selected_hit()
            .unwrap()
            .bug
            .id
            .clone();
        let bug = model.bugs.get_mut(&id).unwrap();
        bug.summary = "evil \u{1b}[2J summary".into();
        bug.comments[0].text = "line\u{1b}]0;title\u{7}".into();
        bug.comments[0].author = "me\u{1b}[31m".into();
        let shown = screen(&model, 120, 30);
        assert!(!shown.contains('\u{1b}') && !shown.contains('\u{7}'));
        assert!(shown.contains("evil \u{fffd}[2J summary"));
    }

    #[tokio::test]
    async fn tiny_terminals_do_not_panic_on_the_results_screen() {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        for (w, h) in [(0, 0), (1, 1), (10, 3), (30, 5), (200, 2), (5, 50)] {
            render(w, h, |f| view(&model, f));
        }
        type_text(&mut model, "x");
        let _ = RequestId(0);
    }

    // --- filter, split and hidden panels -----------------------------

    use crate::testing::cursor_after;
    use ratatui::layout::Position;

    async fn alice() -> Model {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        model
    }

    fn type_keys(model: &mut Model, text: &str) {
        for c in text.chars() {
            update(model, press(KeyCode::Char(c)));
        }
    }

    #[tokio::test]
    async fn a_list_split_by_status_has_headings_with_counts() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('b')));
        let shown = screen(&model, 120, 36);
        assert!(shown.contains("Bugs (15) · by Status"));
        for heading in [
            "── IN_PROGRESS (4)",
            "── NEEDINFO (2)",
            "── NEW (4)",
            "── RESOLVED (4)",
            "── VERIFIED (1)",
        ] {
            assert!(shown.contains(heading), "{heading}");
        }
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn headings_stay_on_their_own_rows_when_the_list_scrolls() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('b')));
        update(&mut model, press(KeyCode::Char('G')));
        // A short screen forces scrolling to the last Bug.
        let shown = screen(&model, 120, 10);
        let rows: Vec<String> = shown.lines().map(str::to_owned).collect();
        let list_part = |r: &String| r.chars().take(72).collect::<String>();
        // Every row is either a heading or a Bug row; a heading never sits
        // on top of a Bug (a Bug row has an ID, a heading has `──`).
        let body: Vec<String> =
            rows[3..rows.len() - 2].iter().map(list_part).collect();
        for row in &body {
            let heading = row.contains("──") && !row.contains("bsc#");
            let bug = row.contains("bsc#") && !row.contains("── ");
            assert!(heading || bug, "mixed row: {row}");
        }
        // The selected Bug (the last one) is visible, with its arrow.
        let selected = body.iter().find(|r| r.contains('▸'));
        assert!(selected.is_some_and(|r| r.contains("VERIFIED")), "{body:?}");
    }

    #[tokio::test]
    async fn the_filter_line_shows_while_typing_with_the_cursor_in_it() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_keys(&mut model, "zyp");
        let shown = screen(&model, 120, 30);
        // "zyp" is also in libzypp, so four Bugs match, not two.
        assert!(shown.contains("Bugs (4 of 15)"), "{shown}");
        assert!(shown.contains("/ zyp"));
        // The cursor is in the filter line: the bottom row of the list
        // panel, after the border, the `/ ` prompt and the text.
        let at = cursor_after(120, 30, |f| view(&model, f));
        assert_eq!(at, Position::new(1 + 2 + 3, 27));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn a_kept_filter_stays_visible_without_a_cursor() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_keys(&mut model, "zyp");
        update(&mut model, press(KeyCode::Enter));
        let shown = screen(&model, 120, 30);
        assert!(shown.contains("/ zyp"));
        let buffer = buffer_after(120, 30, |f| view(&model, f));
        // The prompt is grey, not the primary colour, once it is kept.
        assert_eq!(buffer[(1, 27)].symbol(), "/");
        assert_eq!(buffer[(1, 27)].fg, Color::DarkGray);
        // And the hint line goes back to the normal keys.
        assert!(shown.contains("j/k move"));
    }

    #[tokio::test]
    async fn the_filter_prompt_is_primary_while_typing() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('/')));
        let buffer = buffer_after(120, 30, |f| view(&model, f));
        assert_eq!(buffer[(1, 27)].symbol(), "/");
        assert_eq!(buffer[(1, 27)].fg, PRIMARY);
        assert!(screen(&model, 120, 30).contains("type to filter"));
    }

    #[tokio::test]
    async fn a_filter_matching_nothing_says_so() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('/')));
        type_keys(&mut model, "zzzz");
        let shown = screen(&model, 120, 30);
        assert!(shown.contains("Bugs (0 of 15)"));
        assert!(shown.contains("No Bug matches the filter"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn without_the_preview_the_list_takes_the_whole_screen() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('p')));
        let shown = screen(&model, 120, 30);
        assert!(!shown.contains("Preview"));
        // The first row of the list reaches the right edge: a wide summary.
        let row = shown.lines().nth(3).unwrap_or_default().to_owned();
        assert!(row.contains("curl: --retry-all-errors ignores"), "{row}");
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn without_the_list_the_preview_takes_the_whole_screen() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('P')));
        let shown = screen(&model, 120, 30);
        assert!(!shown.contains("Bugs ("));
        assert!(shown.contains("╭ Preview"));
        let first = shown.lines().nth(1).unwrap_or_default();
        assert!(first.chars().count() >= 120 && first.contains("Preview"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_hidden_panel_never_holds_the_focus_colour() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('P')));
        let buffer = buffer_after(120, 30, |f| view(&model, f));
        assert_eq!(buffer[(0, 1)].fg, PRIMARY, "the preview has the focus");
    }

    #[tokio::test]
    async fn hostile_filter_text_and_group_labels_cannot_reach_the_terminal() {
        let mut model = alice().await;
        update(&mut model, press(KeyCode::Char('b')));
        update(&mut model, press(KeyCode::Char('b'))); // by priority
        update(&mut model, press(KeyCode::Char('b'))); // by severity
        update(&mut model, press(KeyCode::Char('b'))); // by assignee
        let shown = screen(&model, 120, 30);
        assert!(!shown.contains('\u{1b}'));
    }
}

//! The search screen: input box, detection feedback and syntax examples.

use b2p_app::domain::{RecentSearch, RoleFilter, SearchQuery, StatusFilter};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{INFO, PRIMARY, UNFOCUSED, logo, panel};
use crate::model::{Model, SearchFocus, Zone};

/// Colour of the Role selector (not PRIMARY green, not INFO cyan).
pub(crate) const ROLE_COLOR: Color = Color::Magenta;

/// Colour of the Status selector (not PRIMARY green, not INFO cyan).
pub(crate) const STATUS_COLOR: Color = Color::Yellow;

/// Whether the current search input text is an email address.
pub(crate) fn is_email(model: &Model) -> bool {
    matches!(
        SearchQuery::classify(model.search.input.text(), model.default_tracker),
        Some(SearchQuery::Email(_) | SearchQuery::Role { .. })
    )
}

/// What each kind of input does, shown under the box.
const EXAMPLES: [(&str, &str); 6] = [
    ("bsc#123456", "a Bug on SUSE Bugzilla (also boo# and bnc#)"),
    (
        "123456",
        "a bare number: the same, on the default Bug Tracker",
    ),
    ("jsc#PED-123", "a Bug on SUSE Jira"),
    ("gh#owner/repo#12", "a Bug on GitHub"),
    (
        "jane@example.com",
        "Bugs where Jane is assignee, reporter, in CC",
    ),
    ("curl crash", "Bugs whose summary contains these words"),
];

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let show_role = is_email(model);
    let options_height = if show_role { 2 } else { 1 };
    let examples_height = u16::try_from(EXAMPLES.len()).unwrap_or(0) + 2;
    let layout = Layout::vertical([
        // Keep the logo off the tab bar.
        Constraint::Length(1),
        Constraint::Length(logo::HEIGHT),
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Length(options_height),
        // The Syntax box gives way first when the terminal is short.
        Constraint::Max(examples_height),
        Constraint::Fill(1),
    ]);
    let [_, header, _, input, detection, options, examples, lists] =
        area.layout(&layout);

    logo::render(frame, header);

    const SEARCH_BAR_WIDTH: u16 = 58;
    let input_width =
        SEARCH_BAR_WIDTH.min(area.width.saturating_sub(4)).max(20);
    let x_offset = (area.width.saturating_sub(input_width)) / 2;
    let search_area =
        Rect::new(area.x + x_offset, input.y, input_width, input.height);

    render_input(model, frame, search_area);

    let aligned_detection = Rect::new(
        search_area.x,
        detection.y,
        search_area.width,
        detection.height,
    );
    frame.render_widget(detection_line(model), aligned_detection);

    let aligned_options =
        Rect::new(search_area.x, options.y, search_area.width, options.height);
    render_options(model, frame, aligned_options, show_role);

    render_examples(model, frame, examples);
    render_lists(model, frame, lists);
}

fn render_options(
    model: &Model,
    frame: &mut Frame,
    area: Rect,
    show_role: bool,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let mut lines = vec![status_line(model)];
    if show_role {
        lines.push(role_line(model));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn role_line(model: &Model) -> Line<'static> {
    let focused = model.search.focus == SearchFocus::Role;
    let prefix = if focused { "> Role:   " } else { "  Role:   " };
    let prefix_style = if focused {
        Style::new().fg(ROLE_COLOR).bold()
    } else {
        Style::new().fg(ROLE_COLOR)
    };

    let mut spans = vec![Span::styled(prefix, prefix_style)];
    for (i, filter) in RoleFilter::ALL.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        let is_selected = *filter == model.search.role_filter;
        let symbol = if is_selected { "●" } else { "○" };
        let label = filter.label();
        let text = format!("{symbol} {label}");
        let style = if is_selected {
            if focused {
                Style::new().fg(ROLE_COLOR).bold()
            } else {
                Style::new().fg(ROLE_COLOR)
            }
        } else {
            Style::new().fg(Color::DarkGray)
        };
        spans.push(Span::styled(text, style));
    }
    Line::from(spans)
}

fn status_line(model: &Model) -> Line<'static> {
    let focused = model.search.focus == SearchFocus::Status;
    let prefix = if focused { "> Status: " } else { "  Status: " };
    let prefix_style = if focused {
        Style::new().fg(STATUS_COLOR).bold()
    } else {
        Style::new().fg(STATUS_COLOR)
    };

    let mut spans = vec![Span::styled(prefix, prefix_style)];
    for (i, filter) in StatusFilter::ALL.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        let is_selected = *filter == model.search.status_filter;
        let symbol = if is_selected { "●" } else { "○" };
        let label = filter.label();
        let text = format!("{symbol} {label}");
        let style = if is_selected {
            if focused {
                Style::new().fg(STATUS_COLOR).bold()
            } else {
                Style::new().fg(STATUS_COLOR)
            }
        } else {
            Style::new().fg(Color::DarkGray)
        };
        spans.push(Span::styled(text, style));
    }
    Line::from(spans)
}

/// Width of the `> ` prompt drawn at the start of the box.
const PROMPT_WIDTH: u16 = 2;

/// The focused box: a `>` prompt, then the text, scrolled sideways when it
/// is longer than the box, with the terminal cursor placed after the text
/// before the cursor.
fn render_input(model: &Model, frame: &mut Frame, area: Rect) {
    let focused = model.search.focus == SearchFocus::Input;
    let block = panel("Search", focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    model.register(inner, "Search", Zone::Plain);

    let split = Layout::horizontal([
        Constraint::Length(PROMPT_WIDTH),
        Constraint::Fill(1),
    ]);
    let [prompt, field] = inner.layout(&split);
    let prompt_style = if focused {
        Style::new().fg(PRIMARY).bold()
    } else {
        Style::new().fg(UNFOCUSED)
    };
    frame.render_widget(Line::from("> ").style(prompt_style), prompt);

    let input = &model.search.input;
    // `Line::width` is the display width: wide characters count for two.
    let cursor = Line::from(input.before_cursor()).width();
    let visible = usize::from(field.width);
    let scroll = cursor.saturating_sub(visible.saturating_sub(1));
    let scroll = u16::try_from(scroll).unwrap_or(u16::MAX);
    frame
        .render_widget(Paragraph::new(input.text()).scroll((0, scroll)), field);

    if focused && field.width > 0 && field.height > 0 {
        let x = u16::try_from(cursor)
            .unwrap_or(u16::MAX)
            .saturating_sub(scroll);
        frame.set_cursor_position(Position::new(
            field.x.saturating_add(x.min(field.width - 1)),
            field.y,
        ));
    }
}

/// Tell the Maintainer how the current input is understood.
fn detection_line(model: &Model) -> Line<'static> {
    if is_email(model)
        && let Some((ref err, until)) = model.search.inline_error
        && tokio::time::Instant::now() < until
    {
        return Line::from(format!("  {err}"))
            .style(Style::new().fg(Color::Red));
    }
    let text = model.search.input.text();
    let kind = match SearchQuery::classify(text, model.default_tracker) {
        None => return Line::default(),
        Some(SearchQuery::BugId(id)) => format!("Bug ID: opens {id}"),
        Some(SearchQuery::Email(_)) => {
            "Email: Bugs where this person is involved".to_owned()
        }
        Some(SearchQuery::Role { role, .. }) => {
            format!("Role: {role:?}")
        }
        // A `#` suggests a mistyped Bug ID rather than words.
        Some(SearchQuery::Keywords(_)) if text.contains('#') => {
            "Keywords (not a valid Bug ID)".to_owned()
        }
        Some(SearchQuery::Keywords(_)) => {
            "Keywords: search in the summaries".to_owned()
        }
    };
    Line::from(format!("  {kind}")).style(Style::new().fg(INFO))
}

fn render_examples(model: &Model, frame: &mut Frame, area: Rect) {
    let lines: Vec<Line> = EXAMPLES
        .iter()
        .map(|(example, meaning)| {
            Line::from(format!("  {example:<18}{meaning}"))
        })
        .collect();
    let block = panel("Syntax", false);
    model.register(block.inner(area), "Syntax", Zone::Plain);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_lists(model: &Model, frame: &mut Frame, area: Rect) {
    if area.height < 4 || area.width < 10 {
        return;
    }
    if model.search.recent.is_empty() && model.search.saved.is_empty() {
        return;
    }
    let split = Layout::horizontal([
        Constraint::Percentage(50),
        Constraint::Percentage(50),
    ]);
    let [saved_area, recent_area] = area.layout(&split);
    render_saved(model, frame, saved_area);
    render_recent(model, frame, recent_area);
}

fn render_recent(model: &Model, frame: &mut Frame, area: Rect) {
    let focused = model.search.focus == SearchFocus::Recent;
    let block = panel("Recent Searches", focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    model.register(inner, "Recent Searches", Zone::Plain);

    if model.search.recent.is_empty() {
        let empty = Line::from("  No recent searches yet")
            .style(Style::new().fg(UNFOCUSED));
        frame.render_widget(Paragraph::new(vec![empty]), inner);
        return;
    }

    let lines: Vec<Line> = model
        .search
        .recent
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let selected = focused && i == model.search.recent_selected;
            recent_line(i, q, selected)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn recent_line(i: usize, q: &str, selected: bool) -> Line<'static> {
    let (marker, style) = if selected {
        ("> ", Style::new().fg(PRIMARY).bold())
    } else {
        ("  ", Style::new())
    };
    let num = format!("{}.", i + 1);
    let parsed = RecentSearch::parse(q);
    if parsed.role == RoleFilter::All && parsed.status == StatusFilter::All {
        return Line::from(format!("{marker}{num:<3}{q}")).style(style);
    }
    let mut spans = vec![
        Span::styled(format!("{marker}{num:<3}{}", parsed.text), style),
        Span::raw(" ("),
    ];
    let mut has_status = false;
    match parsed.status {
        StatusFilter::All => {}
        StatusFilter::Open => {
            spans.push(Span::styled("open", Style::new().fg(STATUS_COLOR)));
            has_status = true;
        }
        StatusFilter::Closed => {
            spans.push(Span::styled("closed", Style::new().fg(STATUS_COLOR)));
            has_status = true;
        }
    }
    if let RoleFilter::Role(role) = parsed.role {
        if has_status {
            spans.push(Span::raw(", "));
        }
        let label = match role {
            b2p_app::domain::Role::Assignee => "assignee",
            b2p_app::domain::Role::Reporter => "reporter",
            b2p_app::domain::Role::Cc => "cc",
            b2p_app::domain::Role::Needinfo => "needinfo",
        };
        spans.push(Span::styled(label, Style::new().fg(ROLE_COLOR)));
    }
    spans.push(Span::raw(")"));
    Line::from(spans)
}

fn render_saved(model: &Model, frame: &mut Frame, area: Rect) {
    let focused = model.search.focus == SearchFocus::Saved;
    let block = panel("Saved Searches", focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    model.register(inner, "Saved Searches", Zone::Plain);

    if model.search.saved.is_empty() {
        let empty = Line::from("  No saved searches configured")
            .style(Style::new().fg(UNFOCUSED));
        frame.render_widget(Paragraph::new(vec![empty]), inner);
        return;
    }

    let lines: Vec<Line> = model
        .search
        .saved
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let selected = focused && i == model.search.saved_selected;
            let (marker, style) = if selected {
                ("> ", Style::new().fg(PRIMARY).bold())
            } else {
                ("  ", Style::new())
            };
            Line::from(format!("{marker}{}", s.name)).style(style)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
mod tests {
    use b2p_app::RequestId;
    use b2p_app::domain::{RoleFilter, StatusFilter};
    use ratatui::layout::Position;

    use super::{ROLE_COLOR, STATUS_COLOR};
    use crate::model::{Model, Notice};
    use ratatui::style::Color;

    use crate::testing::{buffer_after, cursor_after, render, typed};
    use crate::view::{INFO, PRIMARY, view};

    fn screen(model: &Model) -> String {
        render(80, 24, |f| view(model, f))
    }

    #[test]
    fn empty_search_screen() {
        insta::assert_snapshot!(screen(&Model::new()));
    }

    #[test]
    fn keywords_are_detected() {
        insta::assert_snapshot!(screen(&typed("curl crash")));
    }

    #[test]
    fn a_bug_id_is_detected_and_normalised() {
        insta::assert_snapshot!(screen(&typed("boo#1000001")));
    }

    #[test]
    fn a_bare_number_is_a_bug_id() {
        insta::assert_snapshot!(screen(&typed("1000001")));
    }

    #[test]
    fn an_email_is_detected() {
        insta::assert_snapshot!(screen(&typed("alice@example.com")));
    }

    #[test]
    fn a_mistyped_bug_id_is_flagged() {
        insta::assert_snapshot!(screen(&typed("bsc#abc")));
    }

    #[test]
    fn a_search_in_progress_is_shown() {
        let mut model = typed("curl");
        model.search.pending = Some(RequestId(1));
        insta::assert_snapshot!(screen(&model));
    }

    #[test]
    fn an_error_is_shown_in_the_bar() {
        let mut model = typed("bsc#1000098");
        model.notice = Some(Notice::error("bsc#1000098 not found"));
        insta::assert_snapshot!(screen(&model));
    }

    #[test]
    fn an_information_notice_is_shown_in_the_bar() {
        let mut model = typed("curl");
        model.notice = Some(Notice::info("4 Bugs found"));
        insta::assert_snapshot!(screen(&model));
    }

    #[test]
    fn unicode_text_is_drawn_whole() {
        insta::assert_snapshot!(screen(&typed("ошибка 日本語 🐛")));
    }

    #[test]
    fn a_narrow_terminal_still_shows_the_box() {
        let model = typed("curl crash");
        insta::assert_snapshot!(render(36, 14, |f| view(&model, f)));
    }

    #[test]
    fn the_cursor_follows_the_text() {
        let model = typed("curl");
        // On 80 columns, the 58-column search bar has x_offset = 11.
        // One column for the border, two for the `> ` prompt, then the text;
        // row 8 is inside the box (row 0 is tabs, row 1 is blank, rows 2 to 5
        // are the 4-row header, row 6 is blank, row 7 is top border).
        let at = cursor_after(80, 24, |f| view(&model, f));
        assert_eq!(at, Position::new(11 + 1 + 2 + 4, 8));
    }

    #[test]
    fn wide_characters_move_the_cursor_two_columns() {
        let model = typed("日本");
        let at = cursor_after(80, 24, |f| view(&model, f));
        assert_eq!(at, Position::new(11 + 1 + 2 + 4, 8));
    }

    #[test]
    fn a_long_text_scrolls_to_keep_the_cursor_visible() {
        let long = "x".repeat(200);
        let model = typed(&long);
        let at = cursor_after(40, 14, |f| view(&model, f));
        // On 40 columns: width = 36, x_offset = 2.
        // Inner width = 34, field width = 32. Last column = 31.
        assert_eq!(at, Position::new(2 + 1 + 2 + 31, 8));
        let shown = render(40, 14, |f| view(&model, f));
        assert!(shown.contains(&"x".repeat(31)));
        assert!(!shown.contains(&"x".repeat(32)));
    }

    // The top tab bar is on row 0. The header takes rows 2 to 5 and row 6
    // is blank, so the Search box starts on row 7 and its first inner row,
    // where the prompt is, is row 8.
    const SEARCH_TOP: usize = 7;
    const SEARCH_BOTTOM: usize = 9;
    const SYNTAX_TOP: usize = 12;
    const SYNTAX_BOTTOM: usize = 19;
    const SEARCH_CORNER: (u16, u16) = (11, 7);
    const PROMPT: (u16, u16) = (12, 8);
    const DETECTION: (u16, u16) = (13, 10);
    const SYNTAX_CORNER: (u16, u16) = (0, 12);

    #[test]
    fn the_role_and_status_colours_are_neither_primary_nor_cyan() {
        assert_ne!(ROLE_COLOR, PRIMARY);
        assert_ne!(ROLE_COLOR, INFO);
        assert_ne!(STATUS_COLOR, PRIMARY);
        assert_ne!(STATUS_COLOR, INFO);
        assert_ne!(ROLE_COLOR, STATUS_COLOR);
    }

    #[test]
    fn status_line_is_always_shown_and_role_line_appears_on_email() {
        let empty = Model::new();
        let empty_screen = screen(&empty);
        assert!(empty_screen.contains("Status: ● All  ○ Open  ○ Closed"));
        assert!(!empty_screen.contains("Role:"));

        let keywords = typed("curl crash");
        let kw_screen = screen(&keywords);
        assert!(kw_screen.contains("Status: ● All  ○ Open  ○ Closed"));
        assert!(!kw_screen.contains("Role:"));

        let email = typed("alice@example.com");
        let email_screen = screen(&email);
        assert!(email_screen.contains("Status: ● All  ○ Open  ○ Closed"));
        assert!(email_screen.contains(
            "Role:   ● All  ○ Assignee  ○ Reporter  ○ CC  ○ Needinfo"
        ));
    }

    #[test]
    fn role_and_status_selectors_show_fill_in_and_empty_circles() {
        let mut model = typed("alice@example.com");
        model.search.role_filter =
            RoleFilter::Role(b2p_app::domain::Role::Assignee);
        model.search.status_filter = StatusFilter::Open;
        let shown = screen(&model);
        assert!(shown.contains(
            "Role:   ○ All  ● Assignee  ○ Reporter  ○ CC  ○ Needinfo"
        ));
        assert!(shown.contains("Status: ○ All  ● Open  ○ Closed"));
    }

    /// The rows of a rendered screen, without the quotes `TestBackend`
    /// puts around each one.
    fn rows(model: &Model) -> Vec<String> {
        screen(model)
            .lines()
            .map(|row| row.trim_matches('"').to_owned())
            .collect()
    }

    #[test]
    fn boxes_have_rounded_corners() {
        let rows = rows(&Model::new());
        let (top, bottom) = (&rows[SEARCH_TOP], &rows[SEARCH_BOTTOM]);
        assert!(top.contains('╭') && top.contains('╮'));
        assert!(bottom.contains('╰') && bottom.contains('╯'));
        assert!(rows[SYNTAX_TOP].starts_with('╭'));
        assert!(rows[SYNTAX_BOTTOM].starts_with('╰'));
    }

    #[test]
    fn titles_have_a_space_on_each_side() {
        let rows = rows(&Model::new());
        assert!(rows[SEARCH_TOP].contains("╭ Search ─"));
        assert!(rows[SYNTAX_TOP].starts_with("╭ Syntax ─"));
    }

    #[test]
    fn the_logo_and_title_are_centered() {
        let rows = rows(&Model::new());
        assert!(rows[2].contains("██▀▀█▄"));
        assert!(rows[3].contains("bug2pack"));
        assert!(rows[4].contains(concat!("v", env!("CARGO_PKG_VERSION"))));
    }

    #[test]
    fn a_blank_row_separates_the_header_from_the_search_box() {
        let rows = rows(&Model::new());
        assert!(rows[5].contains("██▄▄█▀ ██▄▄▄▄"));
        assert!(rows[6].trim().is_empty());
        assert!(rows[SEARCH_TOP].contains("Search"));
    }

    #[test]
    fn a_short_terminal_shrinks_the_syntax_box_before_the_search_box() {
        for height in 13..=30 {
            let model = typed("curl");
            let shown = render(80, height, |f| view(&model, f));
            let rows: Vec<&str> = shown.lines().collect();
            assert!(rows[SEARCH_TOP].contains("Search"), "height {height}");
            assert!(rows[SEARCH_TOP + 1].contains("> curl"), "height {height}");
            assert!(rows[SEARCH_BOTTOM].contains('╰'), "height {height}");
        }
    }

    #[test]
    fn the_syntax_box_is_only_as_tall_as_its_content() {
        let rows = rows(&Model::new());
        // Between the Syntax box and the bottom bar the screen is empty.
        let blank = |row: &String| row.trim().is_empty();
        assert!(rows[SYNTAX_BOTTOM + 1..rows.len() - 1].iter().all(blank));
        assert!(rows[SYNTAX_BOTTOM].starts_with('╰'));
    }

    #[test]
    fn only_the_focused_box_is_coloured() {
        let model = Model::new();
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[SEARCH_CORNER].fg, PRIMARY);
        assert_eq!(buffer[SYNTAX_CORNER].fg, Color::DarkGray);
    }

    #[test]
    fn the_primary_colour_is_the_suse_green() {
        assert_eq!(PRIMARY, Color::Rgb(0x30, 0xBA, 0x78));
    }

    #[test]
    fn the_logo_uses_the_primary_colour() {
        let model = typed("curl");
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[(24, 2)].symbol(), "█");
        assert_eq!(buffer[(24, 2)].fg, PRIMARY);
        assert_eq!(buffer[(47, 3)].symbol(), "b");
        assert_eq!(buffer[(47, 3)].fg, PRIMARY);
    }

    #[test]
    fn the_detection_message_is_cyan_not_primary() {
        let model = typed("curl");
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[DETECTION].fg, INFO);
        assert_eq!(INFO, Color::Cyan);
    }

    #[test]
    fn inline_error_is_red_and_reverts_when_expired() {
        let mut model = typed("ghost@nowhere.example");
        model.search.set_inline_error(
            "Email address not known",
            std::time::Duration::from_secs(4),
        );
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[DETECTION].fg, Color::Red);
        let row: String = (DETECTION.0..DETECTION.0 + 23)
            .map(|x| buffer[(x, DETECTION.1)].symbol())
            .collect();
        assert_eq!(row, "Email address not known");

        // Expired error reverts to cyan detection line
        model.search.inline_error = Some((
            "Email address not known".to_owned(),
            tokio::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[DETECTION].fg, INFO);
        let row: String = (DETECTION.0..DETECTION.0 + 26)
            .map(|x| buffer[(x, DETECTION.1)].symbol())
            .collect();
        assert_eq!(row, "Email: Bugs where this per");
    }

    #[test]
    fn the_prompt_has_the_colour_of_its_box() {
        let model = Model::new();
        let buffer = buffer_after(80, 24, |f| view(&model, f));
        assert_eq!(buffer[PROMPT].symbol(), ">");
        assert_eq!(buffer[PROMPT].fg, buffer[SEARCH_CORNER].fg);
        // The space after the prompt, then the typed text, follow it.
        let typed = typed("curl");
        let buffer = buffer_after(80, 24, |f| view(&typed, f));
        let row: String = (PROMPT.0..PROMPT.0 + 7)
            .map(|x| buffer[(x, PROMPT.1)].symbol())
            .collect();
        assert_eq!(row, "> curl ");
    }
}

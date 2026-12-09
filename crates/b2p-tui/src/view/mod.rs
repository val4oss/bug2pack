//! Drawing the [`Model`] (the View of the Elm architecture). A pure
//! function of the model: it never changes it.

mod badge;
mod bar;
mod details;
mod dialog;
mod edit;
mod groups;
mod help;
mod logo;
mod packages;
mod preview;
mod results;
mod search;
mod select;
mod tabs;
mod text;

pub(crate) use packages::sorted_codestreams;
pub(crate) use search::is_email;

use b2p_app::domain::extract_references;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use text::width as text_width;

use crate::model::{Model, Screen};

/// The size and focus state of one box on a screen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoxFrame {
    /// The outer width of the box, in columns.
    pub width: usize,
    /// Whether the box currently holds the focus.
    pub focused: bool,
}

impl BoxFrame {
    /// The width inside the box borders, in columns.
    #[must_use]
    pub fn inner_width(&self) -> usize {
        self.width.saturating_sub(2)
    }
}

/// The primary colour: SUSE green (#30BA78). Used for the logo, the focused
/// panel and everything that belongs to it, such as the `>` prompt.
pub(crate) const PRIMARY: Color = Color::Rgb(0x30, 0xBA, 0x78);

/// Colour of information messages, such as the hint under the search box.
pub(crate) const INFO: Color = Color::Cyan;

/// Colour of a panel that does not have the focus.
const UNFOCUSED: Color = Color::DarkGray;

/// The date line of a Note: creation date in cyan prefixed by "created at" in
/// grey, and if modified, followed by " · " "updated at" in grey and the
/// updated date in cyan.
pub(crate) fn note_header_line(note: &b2p_app::domain::Note) -> Line<'static> {
    let mut spans = vec![
        Span::styled("created at ", Style::new().fg(Color::DarkGray)),
        Span::styled(
            note.created().strftime("%Y-%m-%d %H:%M").to_string(),
            Style::new().fg(INFO),
        ),
    ];
    if note.created() != note.updated() {
        spans.push(Span::styled(" · ", Style::new().fg(Color::DarkGray)));
        spans.push(Span::styled(
            "updated at ",
            Style::new().fg(Color::DarkGray),
        ));
        spans.push(Span::styled(
            note.updated().strftime("%Y-%m-%d %H:%M").to_string(),
            Style::new().fg(INFO),
        ));
    }
    Line::from(spans)
}

/// A panel: rounded corners, and a title with a space on each side so it
/// does not touch the border. The focused panel is drawn in [`PRIMARY`] with a
/// bold title, the others in grey.
pub(crate) fn panel(title: &str, focused: bool) -> Block<'static> {
    let (colour, title_style) = if focused {
        (PRIMARY, Style::new().fg(PRIMARY).bold())
    } else {
        (UNFOCUSED, Style::new().fg(UNFOCUSED))
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(colour))
        .title_style(title_style)
        .title(format!(" {title} "))
}

/// Wrap `content` in a rounded box with `title` styled in [`PRIMARY`] green
/// when focused, or [`UNFOCUSED`] gray when unfocused.
pub(crate) fn boxed_section(
    title: &str,
    content: Vec<Line<'static>>,
    frame: BoxFrame,
) -> Vec<Line<'static>> {
    if frame.width < 2 {
        return Vec::new();
    }
    let (border_style, title_style) = if frame.focused {
        (Style::new().fg(PRIMARY), Style::new().fg(PRIMARY).bold())
    } else {
        (Style::new().fg(UNFOCUSED), Style::new().fg(UNFOCUSED))
    };

    let mut lines = Vec::new();
    let inner_width = frame.inner_width();

    // Top border: ╭ Title ──────────╮
    let title_text = format!(" {title} ");
    let title_w = text_width(&title_text);
    let (shown_title, dashes) = if title_w <= inner_width {
        (title_text, inner_width - title_w)
    } else {
        let safe: String = title_text.chars().take(inner_width).collect();
        let safe_w = text_width(&safe);
        (safe, inner_width.saturating_sub(safe_w))
    };

    lines.push(Line::from(vec![
        Span::styled("╭", border_style),
        Span::styled(shown_title, title_style),
        Span::styled("─".repeat(dashes), border_style),
        Span::styled("╮", border_style),
    ]));

    // Content lines: │ content ...   │
    for line in content {
        let line_w = line.width();
        let mut spans = vec![Span::styled("│", border_style)];
        if line_w <= inner_width {
            spans.extend(line.spans);
            spans.push(Span::raw(" ".repeat(inner_width - line_w)));
        } else {
            let mut remaining = inner_width;
            for span in line.spans {
                let sw = text_width(&span.content);
                if sw <= remaining {
                    remaining -= sw;
                    spans.push(span);
                } else if remaining > 0 {
                    let part: String =
                        span.content.chars().take(remaining).collect();
                    remaining = 0;
                    spans.push(Span::styled(part, span.style));
                }
            }
        }
        spans.push(Span::styled("│", border_style));
        lines.push(Line::from(spans));
    }

    // Bottom border: ╰───────────────╯
    lines.push(Line::from(vec![
        Span::styled("╰", border_style),
        Span::styled("─".repeat(inner_width), border_style),
        Span::styled("╯", border_style),
    ]));

    lines
}

/// The frames of the loading spinner.
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// The current frame of the loading spinner.
pub(crate) fn spinner(model: &Model) -> &'static str {
    SPINNER[model.spinner % SPINNER.len()]
}
fn render_preview_build_status(
    bs: &b2p_app::BuildStatus,
    inner_width: usize,
) -> Line<'static> {
    let state_style = match bs.state.as_str() {
        "succeeded" => Style::new().fg(PRIMARY).bold(),
        "failed" | "broken" | "unresolvable" => {
            Style::new().fg(Color::Red).bold()
        }
        "building" | "scheduled" => Style::new().fg(Color::Yellow),
        _ => Style::new().fg(Color::DarkGray),
    };

    let target = format!("{}:{}", bs.repository, bs.arch);
    let state_w = bs.state.len();
    let max_target = inner_width.saturating_sub(state_w + 6);
    let shown_target = if target.len() > max_target && max_target > 4 {
        format!("{}…", &target[..max_target - 1])
    } else {
        target
    };
    Line::from(vec![
        Span::raw("    "),
        Span::raw(format!(
            "{:<width$} ",
            shown_target,
            width = max_target.min(20)
        )),
        Span::styled(bs.state.clone(), state_style),
    ])
}

/// Render the package preview area shared by the packages and details
/// screens.
#[allow(clippy::too_many_lines)]
pub(super) fn render_package_preview(
    model: &Model,
    details: &crate::model::DetailsState,
    frame: &mut Frame,
    area: Rect,
) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let box_width = usize::from(area.width);
    let inner_width = box_width.saturating_sub(2);
    let bug_id = &details.bug_id;
    let bug = model.bugs.get(bug_id).unwrap_or(&details.fallback);

    let linked_packages: Vec<b2p_app::domain::Package> = model
        .annotations
        .get(bug_id)
        .map(|a| a.package_links.iter().map(|l| l.package.clone()).collect())
        .unwrap_or_default();
    let suggested = b2p_app::domain::suggest_package(&bug.summary);

    let is_focused = details.focus == crate::model::DetailsFocus::Packages;
    let preview_frame = BoxFrame {
        width: box_width,
        focused: is_focused,
    };

    let mut all_lines: Vec<Line<'static>> = Vec::new();

    if linked_packages.is_empty() {
        let mut content = Vec::new();
        content
            .push(Line::styled("No Package linked yet.", Style::new().bold()));
        content.push(Line::default());
        if let Some(pkg) = suggested {
            content.push(Line::from(vec![
                Span::raw("Suggested: "),
                Span::styled(
                    pkg.as_str().to_owned(),
                    Style::new().fg(PRIMARY).bold(),
                ),
            ]));
            content.push(Line::styled(
                "Press 'L' to accept and link.",
                Style::new().fg(Color::DarkGray),
            ));
        } else {
            content.push(Line::styled(
                "Press 'l' to link a package manually.",
                Style::new().fg(Color::DarkGray),
            ));
        }
        all_lines.extend(boxed_section("Packages", content, preview_frame));
    } else {
        for (idx, pkg) in linked_packages.iter().enumerate() {
            if idx > 0 {
                all_lines.push(Line::default());
            }
            let title = format!("Package: {pkg}");
            let mut content = Vec::new();

            let sorted = sorted_codestreams(&model.codestreams);
            if sorted.is_empty() {
                content.push(Line::styled(
                    "No Codestreams configured.",
                    Style::new().dim(),
                ));
            } else {
                for (cs_idx, cs) in sorted.iter().enumerate() {
                    if cs_idx > 0 {
                        content.push(Line::default());
                    }
                    content.push(Line::from(vec![
                        Span::styled("• ", Style::new().fg(PRIMARY).bold()),
                        Span::styled(cs.project.clone(), Style::new().bold()),
                        Span::styled(
                            format!(" ({})", cs.instance.to_uppercase()),
                            Style::new().fg(Color::DarkGray),
                        ),
                    ]));

                    let key = (pkg.clone(), cs.clone());
                    if let Some(info) = model.packages.package_info.get(&key) {
                        let mut ver_spans = vec![
                            Span::styled("  Version: ", Style::new().bold()),
                            Span::raw(info.version.clone()),
                        ];
                        if let Some(dev) = &info.devel_project {
                            ver_spans.push(Span::styled(
                                format!(" (devel: {dev})"),
                                Style::new().fg(Color::DarkGray),
                            ));
                        }
                        content.push(Line::from(ver_spans));

                        let active_builds: Vec<&b2p_app::BuildStatus> = info
                            .build_status
                            .iter()
                            .filter(|bs| bs.is_active())
                            .collect();
                        if !active_builds.is_empty() {
                            content.push(Line::styled(
                                "  Build status:",
                                Style::new().bold(),
                            ));
                            for bs in active_builds {
                                content.push(render_preview_build_status(
                                    bs,
                                    inner_width,
                                ));
                            }
                        }

                        if !info.open_requests.is_empty() {
                            content.push(Line::from(vec![
                                Span::styled(
                                    "  Requests: ",
                                    Style::new().bold(),
                                ),
                                Span::raw(info.open_requests.join(", ")),
                            ]));
                        }

                        let bug_target = b2p_app::domain::ReferenceTarget::Bug(
                            bug_id.clone(),
                        );
                        let mut matched_dates = Vec::new();
                        for entry in &info.changelog {
                            let refs = extract_references(&entry.text);
                            let has_bug = refs.iter().any(|r| r == &bug_target);
                            let has_cve = bug.cves.iter().any(|cve| {
                                let cve_t =
                                    b2p_app::domain::ReferenceTarget::Cve(
                                        cve.clone(),
                                    );
                                refs.iter().any(|r| r == &cve_t)
                            });
                            if has_bug || has_cve {
                                matched_dates.push(
                                    entry.date.strftime("%Y-%m-%d").to_string(),
                                );
                            }
                        }
                        if !matched_dates.is_empty() {
                            content.push(Line::from(vec![
                                Span::styled(
                                    "  ✓ Changelog: ",
                                    Style::new().fg(PRIMARY).bold(),
                                ),
                                Span::styled(
                                    format!(
                                        "mentioned in {}",
                                        matched_dates[0]
                                    ),
                                    Style::new().fg(PRIMARY),
                                ),
                            ]));
                        } else {
                            content.push(Line::from(vec![
                                Span::styled(
                                    "  - Changelog: ",
                                    Style::new().fg(Color::DarkGray),
                                ),
                                Span::styled(
                                    "not mentioned yet",
                                    Style::new().fg(Color::DarkGray),
                                ),
                            ]));
                        }
                    } else if model.packages.not_found.contains(&key) {
                        content.push(Line::from(vec![Span::styled(
                            "  not found in this codestream",
                            Style::new().fg(Color::DarkGray),
                        )]));
                    } else if let Some(err) = model.packages.errors.get(&key) {
                        content.push(Line::from(vec![
                            Span::styled("  ✗ ", Style::new().fg(Color::Red)),
                            Span::styled(
                                err.clone(),
                                Style::new().fg(Color::Red),
                            ),
                        ]));
                    } else {
                        content.push(Line::from(vec![Span::styled(
                            format!("  {} loading…", spinner(model)),
                            Style::new().fg(Color::Yellow),
                        )]));
                    }
                }
            }

            all_lines.extend(boxed_section(&title, content, preview_frame));
        }

        all_lines.push(Line::default());
        all_lines.push(Line::styled(
            "  Enter: Tab 4  ·  p: hide preview",
            Style::new().fg(Color::DarkGray),
        ));
    }

    let p_scroll = details.preview_scroll.fit(all_lines.len(), area.height);
    frame.render_widget(Paragraph::new(all_lines).scroll((p_scroll, 0)), area);
    details::register_box(
        model,
        area,
        1,
        usize::from(area.height),
        p_scroll,
        "Package preview",
    );
}

/// Draw the visible screen, the top tabs, bottom bar, and overlays.
pub fn view(model: &Model, frame: &mut Frame) {
    model.clear_regions();
    if frame.area().height >= 6 {
        let layout = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ]);
        let [top, body, bottom] = frame.area().layout(&layout);
        tabs::render(model, frame, top);
        match model.screen() {
            Screen::Search => search::render(model, frame, body),
            Screen::Results => results::render(model, frame, body),
            Screen::Details => details::render(model, frame, body),
            Screen::Groups => groups::render(model, frame, body),
            Screen::Packages => packages::render(model, frame, body),
        }
        bar::render(model, frame, bottom);
        help::render(model, frame, body);
        dialog::render(model, frame, body);
        edit::render(model, frame, body);
    } else {
        match model.screen() {
            Screen::Search => search::render(model, frame, frame.area()),
            Screen::Results => results::render(model, frame, frame.area()),
            Screen::Details => details::render(model, frame, frame.area()),
            Screen::Groups => groups::render(model, frame, frame.area()),
            Screen::Packages => packages::render(model, frame, frame.area()),
        }
    }
    select::apply(model, frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::render;

    #[test]
    fn tiny_terminals_do_not_panic() {
        let model = Model::new();
        for (w, h) in [(0, 0), (1, 1), (5, 2), (200, 1), (3, 40)] {
            render(w, h, |f| view(&model, f));
        }
    }

    #[test]
    fn note_header_unmodified_shows_only_created_at() {
        use b2p_app::domain::Note;
        use jiff::Timestamp;

        let created = Timestamp::from_second(1_700_000_000).unwrap();
        let note = Note::from_parts(
            "bsc#1".parse().unwrap(),
            "content".into(),
            created,
            created,
        );
        let line = note_header_line(&note);
        let text: String =
            line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("created at "));
        assert!(!text.contains("updated at"));

        assert_eq!(line.spans[0].content, "created at ");
        assert_eq!(line.spans[0].style.fg, Some(Color::DarkGray));
        assert_eq!(line.spans[1].style.fg, Some(INFO));
    }

    #[test]
    fn note_header_modified_shows_created_and_updated_at() {
        use b2p_app::domain::Note;
        use jiff::Timestamp;

        let created = Timestamp::from_second(1_700_000_000).unwrap();
        let updated = Timestamp::from_second(1_700_100_000).unwrap();
        let note = Note::from_parts(
            "bsc#1".parse().unwrap(),
            "content".into(),
            created,
            updated,
        );
        let line = note_header_line(&note);
        let text: String =
            line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("created at "));
        assert!(text.contains(" · "));
        assert!(text.contains("updated at "));

        assert_eq!(line.spans[0].content, "created at ");
        assert_eq!(line.spans[0].style.fg, Some(Color::DarkGray));
        assert_eq!(line.spans[1].style.fg, Some(INFO));
        assert_eq!(line.spans[2].content, " · ");
        assert_eq!(line.spans[2].style.fg, Some(Color::DarkGray));
        assert_eq!(line.spans[3].content, "updated at ");
        assert_eq!(line.spans[3].style.fg, Some(Color::DarkGray));
        assert_eq!(line.spans[4].style.fg, Some(INFO));
    }
}

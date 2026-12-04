//! The details screen: one Bug in full, on the whole screen.

use b2p_app::domain::extract_references;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::preview::{activity_lines, comment_threads, fields};
use super::spinner;
use super::text::{one_line, width as text_width, wrap};
use super::{PRIMARY, UNFOCUSED};
use crate::model::{DetailsFocus, Model, Zone};

/// Wrap `content` in a rounded box with `title` styled in [`PRIMARY`] green
/// when focused, or [`UNFOCUSED`] gray when unfocused.
fn boxed_section(
    title: &str,
    content: Vec<Line<'static>>,
    box_width: usize,
    focused: bool,
) -> Vec<Line<'static>> {
    if box_width < 2 {
        return Vec::new();
    }
    let (border_style, title_style) = if focused {
        (Style::new().fg(PRIMARY), Style::new().fg(PRIMARY).bold())
    } else {
        (Style::new().fg(UNFOCUSED), Style::new().fg(UNFOCUSED))
    };

    let mut lines = Vec::new();
    let inner_width = box_width.saturating_sub(2);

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

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let Some(details) = model.details.as_ref() else {
        return;
    };
    if area.width < 4 || area.height < 2 {
        return;
    }

    details.terminal_width.set(area.width);
    let show_preview = details.is_preview_visible();

    let (details_area, preview_area) = if show_preview {
        let split = Layout::horizontal([
            Constraint::Percentage(60),
            Constraint::Percentage(40),
        ]);
        let [d, p] = area.layout(&split);
        (d, Some(p))
    } else {
        (area, None)
    };

    let box_width = usize::from(details_area.width);
    let inner_width = box_width.saturating_sub(2);
    let id = &details.bug_id;
    let bug = model.bugs.get(id).unwrap_or(&details.fallback);

    // --- Box 1: Details with fields ---
    let is_stale = details.fallback.stale
        || model.bugs.get(&details.bug_id).is_some_and(|b| b.stale);
    let stale_marker = if is_stale { " [stale]" } else { "" };
    let details_title = format!("Bug {}{stale_marker}", details.bug_id);

    let mut details_content: Vec<Line<'static>> = Vec::new();
    if model.failed.contains_key(&details.bug_id) {
        details_content.push(
            Line::from("Unavailable: showing the last known data")
                .style(Style::new().red().bold()),
        );
        details_content.push(Line::default());
    }
    details_content.push(Line::from(id.url()).fg(PRIMARY).bold());
    for row in wrap(&one_line(&bug.summary), inner_width) {
        details_content.push(Line::from(row).bold());
    }
    details_content.push(Line::default());
    details_content.extend(fields(
        &details.roles,
        bug,
        inner_width,
        true,
        model.annotations.get(id),
    ));

    let box1 = boxed_section(
        &details_title,
        details_content,
        box_width,
        details.focus == DetailsFocus::Fields,
    );

    // --- Box 2: Comments ---
    let (comments_title, comments_content) =
        if let Some(reason) = model.failed.get(id) {
            let text = format!("Comments unavailable: {}", one_line(reason));
            let mut clines = Vec::new();
            for row in wrap(&text, inner_width) {
                clines.push(Line::from(row).red());
            }
            ("Comments".to_owned(), clines)
        } else if model.bugs.contains_key(id) {
            let (tlines, _) = comment_threads(bug, inner_width);
            let content = if tlines.is_empty() {
                vec![Line::from("No comment posted").dim()]
            } else {
                tlines
            };
            (format!("Comments ({})", bug.comments.len()), content)
        } else {
            let clines = vec![
                Line::from(format!("{} Loading Comments…", spinner(model)))
                    .yellow(),
            ];
            ("Comments".to_owned(), clines)
        };

    let box2 = boxed_section(
        &comments_title,
        comments_content,
        box_width,
        details.focus == DetailsFocus::Comments,
    );

    // --- Box 3: Notes (if any) ---
    let notes_box = if let Some(ann) = model.annotations.get(id)
        && !ann.notes.is_empty()
    {
        let mut nlines = Vec::new();
        for (i, note) in ann.notes.iter().enumerate() {
            if i > 0 {
                nlines.push(Line::default());
            }
            nlines.push(
                Line::from(format!(
                    "── {}",
                    note.created().strftime("%Y-%m-%d %H:%M")
                ))
                .style(Style::new().fg(Color::DarkGray)),
            );
            for text_line in note.text().lines() {
                nlines.push(Line::from(format!("  {text_line}")));
            }
        }
        Some(boxed_section(
            "Notes",
            nlines,
            box_width,
            details.focus == DetailsFocus::Notes,
        ))
    } else {
        None
    };

    // --- Box 4: Activity ---
    let activity_box = if model.bugs.contains_key(id) {
        let title = format!("Activity ({})", bug.activity.len());
        Some(boxed_section(
            &title,
            activity_lines(bug, inner_width),
            box_width,
            details.focus == DetailsFocus::Activity,
        ))
    } else {
        None
    };

    // --- Combine all boxes ---
    let mut all_lines: Vec<Line<'static>> = Vec::new();

    // Box 1
    let b1_start = all_lines.len();
    all_lines.extend(box1);
    let b1_end = all_lines.len();

    all_lines.push(Line::default());

    // Box 2
    let b2_start = all_lines.len();
    all_lines.extend(box2);
    let b2_end = all_lines.len();

    // Box 3 (Notes if any)
    let (b3_start, b3_end) = if let Some(box3) = notes_box {
        all_lines.push(Line::default());
        let s = all_lines.len();
        all_lines.extend(box3);
        let e = all_lines.len();
        (Some(s), Some(e))
    } else {
        (None, None)
    };

    // Box 4 (Activity if loaded)
    let (b4_start, b4_end) = if let Some(box4) = activity_box {
        all_lines.push(Line::default());
        let s = all_lines.len();
        all_lines.extend(box4);
        let e = all_lines.len();
        (Some(s), Some(e))
    } else {
        (None, None)
    };

    // When focus changed, scroll smoothly so the focused box is in view.
    if details.ensure_visible.get() {
        details.ensure_visible.set(false);
        let (target_start, target_end) = match details.focus {
            DetailsFocus::Fields => (b1_start, b1_end),
            DetailsFocus::Comments => (b2_start, b2_end),
            DetailsFocus::Notes => (b3_start.unwrap_or(0), b3_end.unwrap_or(0)),
            DetailsFocus::Activity => {
                (b4_start.unwrap_or(0), b4_end.unwrap_or(0))
            }
            DetailsFocus::Packages => (0, 0),
        };
        if details.focus != DetailsFocus::Packages {
            let start_u16 = u16::try_from(target_start).unwrap_or(0);
            let end_u16 = u16::try_from(target_end).unwrap_or(u16::MAX);
            details.scroll.reveal(start_u16, end_u16);
        }
    }

    // Scroll & Render
    let scroll = details.scroll.fit(all_lines.len(), details_area.height);
    frame.render_widget(
        Paragraph::new(all_lines).scroll((scroll, 0)),
        details_area,
    );

    register_box(
        model,
        details_area,
        b1_start + 1,
        b1_end - 1,
        scroll,
        "Bug fields",
    );
    register_box(
        model,
        details_area,
        b2_start + 1,
        b2_end - 1,
        scroll,
        "Comments",
    );
    if let (Some(s), Some(e)) = (b3_start, b3_end) {
        register_box(model, details_area, s + 1, e - 1, scroll, "Notes");
    }
    if let (Some(s), Some(e)) = (b4_start, b4_end) {
        register_box(model, details_area, s + 1, e - 1, scroll, "Activity");
    }

    if let Some(p_area) = preview_area {
        render_package_preview(model, details, frame, p_area);
    }
}

fn render_package_preview(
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

    let is_focused = details.focus == DetailsFocus::Packages;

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
        all_lines
            .extend(boxed_section("Packages", content, box_width, is_focused));
    } else {
        for (idx, pkg) in linked_packages.iter().enumerate() {
            if idx > 0 {
                all_lines.push(Line::default());
            }
            let title = format!("Package: {pkg}");
            let mut content = Vec::new();

            if model.codestreams.is_empty() {
                content.push(Line::styled(
                    "No Codestreams configured.",
                    Style::new().dim(),
                ));
            } else {
                for (cs_idx, cs) in model.codestreams.iter().enumerate() {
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

            all_lines
                .extend(boxed_section(&title, content, box_width, is_focused));
        }

        all_lines.push(Line::default());
        all_lines.push(Line::styled(
            "  Enter: Tab 4  ·  p: hide preview",
            Style::new().fg(Color::DarkGray),
        ));
    }

    let p_scroll = details.preview_scroll.fit(all_lines.len(), area.height);
    frame.render_widget(Paragraph::new(all_lines).scroll((p_scroll, 0)), area);
    register_box(
        model,
        area,
        1,
        usize::from(area.height),
        p_scroll,
        "Package preview",
    );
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

/// Register the interior content of a box for mouse text selection.
fn register_box(
    model: &Model,
    area: Rect,
    content_start: usize,
    content_end: usize,
    scroll: u16,
    label: &str,
) {
    if content_start >= content_end || area.width < 3 {
        return;
    }
    let first = usize::from(scroll);
    let last = first + usize::from(area.height);
    let from = content_start.max(first);
    let to = content_end.min(last);
    if from >= to {
        return;
    }
    let y = area.y + u16::try_from(from - first).unwrap_or(0);
    let height = u16::try_from(to - from).unwrap_or(0);
    let inner_rect = Rect::new(
        area.x.saturating_add(1),
        y,
        area.width.saturating_sub(2),
        height,
    );
    model.register(inner_rect, label, Zone::Details);
}

#[cfg(test)]
mod tests {
    use b2p_app::domain::BugId;
    use b2p_app::{AppError, Command, Event};
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::testing::{answer_all, press, render, searched};
    use crate::update::{Msg, update};
    use crate::view::view;

    fn screen(model: &Model, w: u16, h: u16) -> String {
        render(w, h, |f| view(model, f))
    }

    /// The details of `text`'s only result, fully loaded.
    async fn opened(text: &str) -> Model {
        let (mut model, commands) = searched(text).await;
        answer_all(&mut model, commands).await;
        update(&mut model, press(KeyCode::Enter));
        model
    }

    /// bsc#1000002: a CVE Bug with Private Comments, Replies and Activity.
    async fn cve_bug() -> Model {
        opened("CVE-2024-1001").await
    }

    #[tokio::test]
    async fn the_top_of_a_bug_with_its_fields_and_tracker_specific_ones() {
        let model = cve_bug().await;
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("╭ Bug bsc#1000002 ─"));
        // Tracker-specific fields, which the preview leaves out.
        assert!(shown.contains("Product    SUSE Linux Enterprise Server 15"));
        assert!(shown.contains("Component  Incidents"));
        assert!(shown.contains("CVEs       CVE-2024-1001"));
        assert!(shown.contains("j/k scroll"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_preview_does_not_show_the_tracker_specific_fields() {
        let (mut model, commands) = searched("CVE-2024-1001").await;
        answer_all(&mut model, commands).await;
        let shown = screen(&model, 120, 40);
        assert!(!shown.contains("Component"));
    }

    #[tokio::test]
    async fn deadline_is_shown_in_details_when_present() {
        let model = opened("bsc#1000008").await;
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Deadline   2024-04-30"));
    }

    #[tokio::test]
    async fn stale_bug_shows_stale_in_details_title_and_fields() {
        let mut model = opened("bsc#1000008").await;
        if let Some(details) = &mut model.details {
            details.fallback.stale = true;
        }
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Bug bsc#1000008 [stale]"));
        assert!(shown.contains("[stale]"));
    }

    #[tokio::test]
    async fn threads_private_comments_and_activity_are_all_there() {
        let mut model = cve_bug().await;
        update(&mut model, press(KeyCode::Char('G')));
        let shown = screen(&model, 100, 30);
        assert!(
            shown.contains("Comments (5)") || shown.contains("Activity (3)")
        );
        assert!(shown.contains("Activity (3)"));
        // Oldest first, with the change spelled out.
        assert!(shown.contains("status: (none) → NEW"));
        assert!(shown.contains("priority: P3 - Medium → P2 - High"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_whole_bug_is_reachable_by_scrolling() {
        let mut model = cve_bug().await;
        let all = {
            let mut seen = String::new();
            for _ in 0..30 {
                seen.push_str(&screen(&model, 100, 12));
                update(&mut model, press(KeyCode::PageDown));
            }
            seen
        };
        for needle in [
            "[private]",
            "↳ #2",
            "Internal: SP5 needs a different patch",
            "Embargo lifted",
            "Activity (3)",
            "priority: P3 - Medium → P2 - High",
        ] {
            assert!(all.contains(needle), "{needle}");
        }
    }

    #[tokio::test]
    async fn a_page_is_one_line_shorter_than_the_screen() {
        let mut model = cve_bug().await;
        // 12 rows: 1 for tabs, 1 for bar leave 10 for Bug details.
        screen(&model, 100, 12);
        assert_eq!(model.details.as_ref().unwrap().scroll.viewport(), 10);
        update(&mut model, press(KeyCode::PageDown));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 9);
        update(&mut model, press(KeyCode::PageUp));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 0);
    }

    #[tokio::test]
    async fn a_page_is_never_zero_even_on_a_tiny_screen() {
        let mut model = cve_bug().await;
        screen(&model, 100, 3);
        update(&mut model, press(KeyCode::PageDown));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 2);
    }

    #[tokio::test]
    async fn notes_are_in_their_own_box_when_present() {
        let mut model = opened("bsc#1000008").await;
        let shown = screen(&model, 100, 40);
        // Without notes, no Notes box.
        assert!(!shown.contains("╭ Notes ─"));

        let bug_id = model.details.as_ref().unwrap().bug_id.clone();
        let mut ann = b2p_app::domain::BugAnnotations::default();
        ann.notes.push(
            b2p_app::domain::Note::new(
                bug_id.clone(),
                "local note text",
                jiff::Timestamp::now(),
            )
            .unwrap(),
        );
        model.annotations.insert(bug_id, ann);
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("╭ Notes ─"));
        assert!(shown.contains("local note text"));
    }

    #[tokio::test]
    async fn tab_cycles_focus_and_only_focused_box_is_primary() {
        let mut model = opened("bsc#1000008").await;
        let bug_id = model.details.as_ref().unwrap().bug_id.clone();
        let mut ann = b2p_app::domain::BugAnnotations::default();
        ann.notes.push(
            b2p_app::domain::Note::new(
                bug_id.clone(),
                "test note",
                jiff::Timestamp::now(),
            )
            .unwrap(),
        );
        model.annotations.insert(bug_id, ann);

        // Initially Fields is focused
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Fields);

        // Tab to Comments
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Comments
        );

        // Tab to Notes
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Notes);

        // Tab to Activity
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Activity
        );

        // Tab wraps back to Fields
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Fields);

        // BackTab moves backwards to Activity
        update(&mut model, press(KeyCode::BackTab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Activity
        );
    }

    #[tokio::test]
    async fn tab_cycles_to_packages_when_wide() {
        let mut model = cve_bug().await;
        // Simulate wide terminal
        model.details.as_ref().unwrap().terminal_width.set(120);

        // Fields -> Comments -> Activity -> Packages -> Fields
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Fields);
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Comments
        );
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Activity
        );
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Packages
        );
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Fields);

        // BackTab moves backwards to Packages
        update(&mut model, press(KeyCode::BackTab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Packages
        );
    }

    #[tokio::test]
    async fn tab_focus_scrolls_target_box_into_view() {
        let mut model = cve_bug().await;
        let bug_id = model.details.as_ref().unwrap().bug_id.clone();
        let mut ann = b2p_app::domain::BugAnnotations::default();
        ann.notes.push(
            b2p_app::domain::Note::new(
                bug_id.clone(),
                "important note",
                jiff::Timestamp::now(),
            )
            .unwrap(),
        );
        model.annotations.insert(bug_id, ann);

        // Screen height 16: initially at offset 0 (Fields box visible)
        let shown = screen(&model, 100, 16);
        assert!(shown.contains("╭ Bug bsc#1000002 ─"));
        assert!(!shown.contains("╭ Notes ─"));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 0);

        // Tab to Comments
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Comments
        );
        let shown = screen(&model, 100, 16);
        assert!(shown.contains("╭ Comments (5) ─"));
        assert!(model.details.as_ref().unwrap().scroll.offset() > 0);

        // Tab to Notes: scrolls down until Notes box becomes visible
        update(&mut model, press(KeyCode::Tab));
        assert_eq!(model.details.as_ref().unwrap().focus, DetailsFocus::Notes);
        let shown = screen(&model, 100, 16);
        assert!(shown.contains("╭ Notes ─"));
        assert!(shown.contains("important note"));

        // BackTab to Comments: scrolls back up to Comments box
        update(&mut model, press(KeyCode::BackTab));
        assert_eq!(
            model.details.as_ref().unwrap().focus,
            DetailsFocus::Comments
        );
        let shown = screen(&model, 100, 16);
        assert!(shown.contains("╭ Comments (5) ─"));
    }

    #[tokio::test]
    async fn only_the_focused_box_has_the_primary_colour() {
        use super::UNFOCUSED;
        use crate::testing::buffer_after;

        let mut model = opened("bsc#1000008").await;
        let buf = buffer_after(100, 40, |f| view(&model, f));

        // Row 1 is Box 1's top border. Col 0 is '╭'
        assert_eq!(buf[(0, 1)].symbol(), "╭");
        assert_eq!(buf[(0, 1)].fg, PRIMARY);

        // Find Box 2's top border '╭ Comments'
        let mut box2_row = 0;
        for y in 2..40 {
            if buf[(0, y)].symbol() == "╭" {
                box2_row = y;
                break;
            }
        }
        assert!(box2_row > 0);
        // Unfocused Box 2 has UNFOCUSED color
        assert_eq!(buf[(0, box2_row)].fg, UNFOCUSED);

        // Tab to Box 2
        update(&mut model, press(KeyCode::Tab));
        let buf2 = buffer_after(100, 40, |f| view(&model, f));

        // Now Box 1 is UNFOCUSED, Box 2 is PRIMARY!
        assert_eq!(buf2[(0, 1)].fg, UNFOCUSED);
        assert_eq!(buf2[(0, box2_row)].fg, PRIMARY);
    }

    #[tokio::test]
    async fn the_scroll_is_clamped_so_that_scrolling_back_works_at_once() {
        let mut model = cve_bug().await;
        update(&mut model, press(KeyCode::Char('G')));
        screen(&model, 100, 20);
        let at_end = model.details.as_ref().unwrap().scroll.offset();
        assert!(at_end > 0 && at_end < u16::MAX, "{at_end}");
        update(&mut model, press(KeyCode::Char('k')));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), at_end - 1);
        // A tall screen shows everything: no scrolling is possible.
        screen(&model, 100, 200);
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 0);
    }

    #[tokio::test]
    async fn a_bug_without_activity_says_so() {
        let model = opened("bsc#1000001").await;
        let mut model = model;
        update(&mut model, press(KeyCode::Char('G')));
        let shown = screen(&model, 100, 30);
        assert!(shown.contains("Activity (0)"));
        assert!(shown.contains("No change recorded"));
    }

    #[tokio::test]
    async fn a_bug_that_is_still_loading_says_so() {
        let (mut model, _commands) = searched("curl").await;
        update(&mut model, press(KeyCode::Enter));
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Loading Comments…"));
        // The data of the list is already there.
        assert!(shown.contains("Status"));
        assert!(!shown.contains("Unavailable"));
    }

    #[tokio::test]
    async fn an_unavailable_bug_keeps_its_last_known_data_and_says_so() {
        let (mut model, commands) = searched("curl").await;
        let Command::OpenBug { id, .. } = commands[0] else {
            panic!("expected OpenBug");
        };
        update(&mut model, press(KeyCode::Enter));
        let failure = Event::BugLoaded {
            id,
            result: Err(AppError::Unauthorised("private Bug".into())),
        };
        update(&mut model, Msg::App(failure));

        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Unavailable: showing the last known data"));
        assert!(shown.contains("Comments unavailable: not authorised"));
        // The summary and the fields of the list are still shown.
        assert!(shown.contains("curl: --retry-all-errors"));
        assert!(shown.contains("Status"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_bug_replaces_the_fallback_when_it_arrives() {
        let (mut model, commands) = searched("curl").await;
        update(&mut model, press(KeyCode::Enter));
        assert!(screen(&model, 100, 40).contains("Loading Comments…"));
        answer_all(&mut model, commands).await;
        let shown = screen(&model, 100, 40);
        assert!(!shown.contains("Loading Comments…"));
        assert!(shown.contains("Comments (2)"));
    }

    #[tokio::test]
    async fn a_deep_thread_stays_readable_on_the_whole_screen() {
        let model = opened("gcc13: ICE").await;
        let shown = screen(&model, 100, 60);
        assert!(shown.contains("↳ #11"));
        assert!(shown.contains("Reply 11 to comment #10."));
    }

    #[tokio::test]
    async fn hostile_text_cannot_reach_the_terminal() {
        let mut model = cve_bug().await;
        let id = BugId::Bugzilla(1_000_002);
        let bug = model.bugs.get_mut(&id).unwrap();
        bug.activity[0].who = "x\u{1b}[2Jy".into();
        bug.activity[0].field = "f\u{7}".into();
        bug.activity[0].new = "\u{1b}]0;t\u{7}".into();
        bug.extra
            .insert("evil\u{1b}[31m".into(), "v\u{1b}[0m".into());
        update(&mut model, press(KeyCode::Char('G')));
        for height in [30, 60] {
            let shown = screen(&model, 100, height);
            assert!(!shown.contains('\u{1b}') && !shown.contains('\u{7}'));
        }
    }

    #[tokio::test]
    async fn tiny_and_odd_sizes_do_not_panic() {
        let mut model = cve_bug().await;
        for (w, h) in [(0, 0), (1, 1), (3, 40), (10, 3), (200, 2), (40, 8)] {
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('G')));
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('g')));
        }
    }
}

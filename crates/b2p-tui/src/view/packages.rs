//! Packages view (tab 3): versions, devel projects, build status, and
//! changelogs per Codestream for Packages carrying a Package Link.

use b2p_app::BuildStatus;
use b2p_app::domain::{Codestream, Package, extract_references};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::text::{one_line, sanitize, width as text_width, wrap};
use super::{BoxFrame, PRIMARY, boxed_section, panel};
use crate::model::{Model, Zone};

/// Render the Packages screen (tab 3).
pub fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if area.width < 10 || area.height < 4 {
        return;
    }

    let linked = model.linked_packages();
    if linked.is_empty() {
        let block = panel("Packages", true);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let empty_msg = vec![
            Line::default(),
            Line::styled("  No Packages followed yet.", Style::new().bold()),
            Line::default(),
            Line::styled(
                "  Press 'a' to add a Package, or link one to a Bug with 'l'",
                Style::new().fg(Color::DarkGray),
            ),
            Line::styled(
                "  in the Details view to follow its Codestreams, versions",
                Style::new().fg(Color::DarkGray),
            ),
            Line::styled(
                "  and build status here.",
                Style::new().fg(Color::DarkGray),
            ),
        ];
        frame.render_widget(Paragraph::new(empty_msg), inner);
        return;
    }

    let list_width = 28u16.min(area.width / 3);
    let split = Layout::horizontal([
        Constraint::Length(list_width),
        Constraint::Fill(1),
    ]);
    let [list_area, details_area] = area.layout(&split);

    render_package_list(model, &linked, frame, list_area);
    render_package_details(model, frame, details_area);
}

fn render_package_list(
    model: &Model,
    linked: &[(Package, usize)],
    frame: &mut Frame,
    area: Rect,
) {
    let is_focused = model.packages.focus == crate::model::PackagesFocus::List;
    let block = panel("Packages", is_focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = Vec::new();
    let selected_idx =
        model.packages.selected.min(linked.len().saturating_sub(1));

    for (i, (pkg, count)) in linked.iter().enumerate() {
        let is_selected = i == selected_idx;
        let is_active = model.packages.active_package.as_ref() == Some(pkg);
        let prefix = if is_selected {
            "▶ "
        } else if is_active {
            "● "
        } else {
            "  "
        };
        let style = if is_selected && is_focused {
            Style::new().fg(super::PRIMARY).bold()
        } else if is_selected {
            Style::new().fg(super::PRIMARY)
        } else if is_active {
            Style::new().fg(Color::White).bold()
        } else {
            Style::new().fg(Color::Gray)
        };
        let count_str = match *count {
            0 => " (tracked)".to_owned(),
            1 => " (1 bug)".to_owned(),
            n => format!(" ({n} bugs)"),
        };
        lines.push(Line::from(vec![
            Span::styled(prefix, style),
            Span::styled(pkg.as_str().to_owned(), style),
            Span::styled(count_str, Style::new().fg(Color::DarkGray)),
        ]));

        let y = inner.y + i as u16;
        if y < inner.bottom() {
            model.register(
                Rect::new(inner.x, y, inner.width, 1),
                pkg.as_str(),
                Zone::Plain,
            );
        }
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

/// Sort codestreams so `openSUSE:Factory` appears first, followed by others
/// in their configured order.
pub(crate) fn sorted_codestreams(
    codestreams: &[Codestream],
) -> Vec<Codestream> {
    let mut sorted = codestreams.to_vec();
    sorted.sort_by(|a, b| {
        let a_factory = a.project == "openSUSE:Factory";
        let b_factory = b.project == "openSUSE:Factory";
        match (a_factory, b_factory) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        }
    });
    sorted
}

fn render_package_details(model: &Model, frame: &mut Frame, area: Rect) {
    let is_details_active =
        model.packages.focus != crate::model::PackagesFocus::List;

    let Some(pkg) = &model.packages.active_package else {
        let block = panel("Package Details", is_details_active);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let lines = vec![
            Line::default(),
            Line::styled(
                "  Select a Package from the list on the left and press Enter.",
                Style::new().dim(),
            ),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    };

    let box_width = usize::from(area.width);
    let mut all_lines = Vec::new();

    // 1. Overview box
    let overview_frame = BoxFrame {
        width: box_width,
        focused: model.packages.focus == crate::model::PackagesFocus::Overview,
    };
    let overview_lines = render_overview_box(model, pkg, overview_frame);
    let overview_len = overview_lines.len();
    all_lines.extend(overview_lines);

    // 2. Codestream boxes sorted with Factory first
    let sorted = sorted_codestreams(&model.codestreams);
    let mut project_ranges = Vec::new();
    for cs in sorted.iter() {
        all_lines.push(Line::default());
        let start = all_lines.len();
        let proj_frame = BoxFrame {
            width: box_width,
            focused: model.packages.focus
                == crate::model::PackagesFocus::Project(cs.clone()),
        };
        let cs_lines = render_codestream_box(model, pkg, cs, proj_frame);
        let end = start + cs_lines.len();
        project_ranges.push((start, end));
        all_lines.extend(cs_lines);
    }

    if model.packages.ensure_visible.get() {
        model.packages.ensure_visible.set(false);
        match model.packages.focus {
            crate::model::PackagesFocus::List => {}
            crate::model::PackagesFocus::Overview => {
                let end = u16::try_from(overview_len).unwrap_or(u16::MAX);
                model.packages.scroll.reveal(0, end);
            }
            crate::model::PackagesFocus::Project(ref cs) => {
                if let Some(idx) = sorted.iter().position(|c| c == cs)
                    && let Some(&(start, end)) = project_ranges.get(idx)
                {
                    let s_u16 = u16::try_from(start).unwrap_or(0);
                    let e_u16 = u16::try_from(end).unwrap_or(u16::MAX);
                    model.packages.scroll.reveal(s_u16, e_u16);
                }
            }
        }
    }

    let scroll_y = model.packages.scroll.fit(all_lines.len(), area.height);
    let p = Paragraph::new(all_lines).scroll((scroll_y, 0));
    frame.render_widget(p, area);

    // Register Overview box for mouse text selection
    super::register_box(
        model,
        area,
        1,
        overview_len.saturating_sub(1),
        scroll_y,
        "Package overview",
        crate::model::Zone::Packages,
    );

    // Register each project box for mouse text selection
    let inner_width = area.width.saturating_sub(2);
    let use_two_columns = inner_width >= 60;
    let (left_w, right_w) = if use_two_columns {
        let lw = (usize::from(inner_width) * 55) / 100;
        let rw = usize::from(inner_width).saturating_sub(lw + 3);
        (lw, rw)
    } else {
        (usize::from(inner_width), usize::from(inner_width))
    };

    for (cs, &(start, end)) in sorted.iter().zip(project_ranges.iter()) {
        if use_two_columns {
            // Left column (details, build status, changelog)
            let left_rect = Rect::new(
                area.x.saturating_add(1),
                area.y,
                u16::try_from(left_w).unwrap_or(0),
                area.height,
            );
            super::register_box_column(
                model,
                left_rect,
                start + 1,
                end.saturating_sub(1),
                scroll_y,
                &format!("{} project details", cs.project),
                crate::model::Zone::Packages,
            );

            // Right column (references: CVEs, Bugzilla)
            let right_x = area
                .x
                .saturating_add(1)
                .saturating_add(u16::try_from(left_w).unwrap_or(0))
                .saturating_add(3);
            let right_rect = Rect::new(
                right_x,
                area.y,
                u16::try_from(right_w).unwrap_or(0),
                area.height,
            );
            super::register_box_column(
                model,
                right_rect,
                start + 1,
                end.saturating_sub(1),
                scroll_y,
                &format!("{} project references", cs.project),
                crate::model::Zone::Packages,
            );
        } else {
            super::register_box(
                model,
                area,
                start + 1,
                end.saturating_sub(1),
                scroll_y,
                &format!("{} project", cs.project),
                crate::model::Zone::Packages,
            );
        }
    }
}

pub(crate) fn render_overview_box(
    model: &Model,
    pkg: &Package,
    frame: BoxFrame,
) -> Vec<Line<'static>> {
    let mut content = Vec::new();

    // 1. Devel project (OBS)
    let devel_proj = model
        .codestreams
        .iter()
        .filter(|cs| cs.instance.eq_ignore_ascii_case("obs"))
        .find_map(|cs| {
            model
                .packages
                .package_info
                .get(&(pkg.clone(), cs.clone()))
                .and_then(|info| info.devel_project.as_deref())
        })
        .or_else(|| {
            model.codestreams.iter().find_map(|cs| {
                model
                    .packages
                    .package_info
                    .get(&(pkg.clone(), cs.clone()))
                    .and_then(|info| info.devel_project.as_deref())
            })
        });

    let mut devel_spans =
        vec![Span::styled("Devel project (OBS): ", Style::new().bold())];
    if let Some(d) = devel_proj {
        devel_spans.push(Span::styled(d.to_owned(), Style::new().fg(PRIMARY)));
    } else {
        devel_spans
            .push(Span::styled("(none)", Style::new().fg(Color::DarkGray)));
    }
    content.push(Line::from(devel_spans));
    content.push(Line::default());

    // 2. Codestreams & Versions list starting by openSUSE:Factory
    content.push(Line::styled("Codestreams & Versions:", Style::new().bold()));
    let sorted = sorted_codestreams(&model.codestreams);
    if sorted.is_empty() {
        content.push(Line::styled(
            "  (no codestreams configured)",
            Style::new().fg(Color::DarkGray),
        ));
    } else {
        for cs in &sorted {
            let key = (pkg.clone(), cs.clone());
            let name_str = format!("{}:{}", cs.instance, cs.project);
            let ver_span = if let Some(info) =
                model.packages.package_info.get(&key)
            {
                if !info.version.is_empty() {
                    Span::raw(info.version.clone())
                } else if model.packages.not_found.contains(&key) {
                    Span::styled("not found", Style::new().fg(Color::DarkGray))
                } else if let Some(err) = model.packages.errors.get(&key) {
                    Span::styled(
                        format!("✗ {err}"),
                        Style::new().fg(Color::Red),
                    )
                } else {
                    Span::styled(
                        format!("{} loading…", super::spinner(model)),
                        Style::new().fg(Color::Yellow),
                    )
                }
            } else if model.packages.not_found.contains(&key) {
                Span::styled("not found", Style::new().fg(Color::DarkGray))
            } else if let Some(err) = model.packages.errors.get(&key) {
                Span::styled(format!("✗ {err}"), Style::new().fg(Color::Red))
            } else {
                Span::styled(
                    format!("{} loading…", super::spinner(model)),
                    Style::new().fg(Color::Yellow),
                )
            };
            content.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    format!("{:<30} ", name_str),
                    Style::new().fg(Color::Gray),
                ),
                ver_span,
            ]));
        }
    }
    content.push(Line::default());

    // 3. Linked bugs in bug2pack annotations
    content.push(Line::styled(
        "Linked Bugs in bug2pack:",
        Style::new().bold(),
    ));
    let linked_bugs = model.linked_bugs_for_package(pkg);

    if linked_bugs.is_empty() {
        content
            .push(Line::styled("  (none)", Style::new().fg(Color::DarkGray)));
    } else {
        let is_overview_focused =
            model.packages.focus == crate::model::PackagesFocus::Overview;
        let selected_bug_idx = model
            .packages
            .selected_bug
            .min(linked_bugs.len().saturating_sub(1));

        for (i, bug_id) in linked_bugs.iter().enumerate() {
            let is_selected = i == selected_bug_idx;
            let summary = model
                .bugs
                .get(bug_id)
                .map(|b| b.summary.as_str())
                .or_else(|| {
                    model
                        .results
                        .as_ref()
                        .and_then(|r| r.rows().find(|h| &h.bug.id == bug_id))
                        .map(|h| h.bug.summary.as_str())
                });
            let prefix = if is_selected { "▶ " } else { "  " };
            let prefix_style = if is_selected && is_overview_focused {
                Style::new().fg(PRIMARY).bold()
            } else if is_selected {
                Style::new().fg(Color::DarkGray).bold()
            } else {
                Style::new().fg(Color::DarkGray)
            };
            let id_style = if is_selected && is_overview_focused {
                Style::new().fg(PRIMARY).bold()
            } else if is_selected {
                Style::new().bold()
            } else {
                Style::new().fg(Color::Gray)
            };
            let mut bug_spans = vec![
                Span::styled(prefix, prefix_style),
                Span::styled(bug_id.to_string(), id_style),
            ];
            if let Some(s) = summary {
                let summary_style = if is_selected && is_overview_focused {
                    Style::new().bold()
                } else {
                    Style::new().fg(Color::Gray)
                };
                bug_spans.push(Span::styled(format!(": {s}"), summary_style));
            } else if model.failed.contains_key(bug_id) {
                bug_spans.push(Span::styled(
                    " (unavailable)",
                    Style::new().fg(Color::DarkGray),
                ));
            } else {
                bug_spans.push(Span::styled(
                    format!(": {} loading…", super::spinner(model)),
                    Style::new().fg(Color::Yellow),
                ));
            }
            content.push(Line::from(bug_spans));
        }
    }

    let title = format!("Package Overview · {pkg}");
    boxed_section(&title, content, frame)
}

fn render_codestream_box(
    model: &Model,
    pkg: &Package,
    cs: &Codestream,
    frame: BoxFrame,
) -> Vec<Line<'static>> {
    let inner_width = frame.inner_width();
    let title = format!("{} ({})", cs.project, cs.instance.to_uppercase());

    let key = (pkg.clone(), cs.clone());
    let info = match model.packages.package_info.get(&key) {
        Some(i) if !i.version.is_empty() => i,
        _ => {
            let content = if model.packages.not_found.contains(&key) {
                vec![
                    Line::default(),
                    Line::from(vec![Span::styled(
                        "  not found in this codestream",
                        Style::new().fg(Color::DarkGray),
                    )]),
                ]
            } else if let Some(err) = model.packages.errors.get(&key) {
                vec![
                    Line::default(),
                    Line::from(vec![
                        Span::styled("  ✗ ", Style::new().fg(Color::Red)),
                        Span::styled(err.clone(), Style::new().fg(Color::Red)),
                    ]),
                ]
            } else {
                vec![
                    Line::default(),
                    Line::from(vec![Span::styled(
                        format!("  {} loading…", super::spinner(model)),
                        Style::new().fg(Color::Yellow),
                    )]),
                ]
            };
            return boxed_section(&title, content, frame);
        }
    };

    let use_two_columns = inner_width >= 60;
    let (left_w, right_w) = if use_two_columns {
        let lw = (inner_width * 55) / 100;
        let rw = inner_width.saturating_sub(lw + 3);
        (lw, rw)
    } else {
        (inner_width, inner_width)
    };

    // Column 1: Left
    let mut left_lines = Vec::new();
    let mut ver_spans = vec![
        Span::styled("Version: ", Style::new().bold()),
        Span::raw(info.version.clone()),
    ];
    if let Some(dev) = &info.devel_project {
        ver_spans.push(Span::styled(
            format!(" (devel: {dev})"),
            Style::new().fg(Color::DarkGray),
        ));
    }
    left_lines.push(Line::from(ver_spans));
    left_lines.push(Line::default());

    let details_loading = !model.packages.details_loaded.contains(&key)
        && !model.packages.not_found.contains(&key)
        && !model.packages.errors.contains_key(&key);
    let is_expanded = model.packages.expanded_projects.contains(cs);
    let wrap_width = left_w.saturating_sub(6).max(10);

    left_lines.push(Line::styled("Open requests:", Style::new().bold()));
    if details_loading {
        left_lines.push(loading_line(model));
    } else if info.open_requests.is_empty() {
        left_lines.push(none_line());
    } else {
        for request in &info.open_requests {
            left_lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    one_line(&request.id),
                    Style::new().fg(PRIMARY).bold(),
                ),
            ]));
            if is_expanded && !request.description.is_empty() {
                for line in wrap(&sanitize(&request.description), wrap_width) {
                    left_lines.push(Line::from(vec![
                        Span::raw("    "),
                        Span::raw(line),
                    ]));
                }
            }
        }
    }
    left_lines.push(Line::default());

    left_lines.push(Line::styled("Patches:", Style::new().bold()));
    if details_loading {
        left_lines.push(loading_line(model));
    } else if info.patches.is_empty() {
        left_lines.push(none_line());
    } else {
        for patch in &info.patches {
            left_lines.push(Line::from(vec![
                Span::styled("  • ", Style::new().fg(Color::DarkGray)),
                Span::raw(one_line(patch)),
            ]));
        }
    }
    left_lines.push(Line::default());

    if details_loading {
        left_lines.push(Line::styled("Build status:", Style::new().bold()));
        left_lines.push(Line::from(vec![Span::styled(
            format!("  {} loading…", super::spinner(model)),
            Style::new().fg(Color::Yellow),
        )]));
        left_lines.push(Line::default());
    } else {
        let active_builds: Vec<&BuildStatus> = info
            .build_status
            .iter()
            .filter(|bs| bs.is_active())
            .collect();
        if !active_builds.is_empty() {
            left_lines.push(Line::styled("Build status:", Style::new().bold()));
            for bs in active_builds {
                left_lines.push(render_build_status_line(bs));
            }
            left_lines.push(Line::default());
        }
    }

    if details_loading {
        left_lines.push(Line::styled("Changelog:", Style::new().bold()));
        left_lines.push(Line::from(vec![Span::styled(
            format!("  {} loading…", super::spinner(model)),
            Style::new().fg(Color::Yellow),
        )]));
    } else if !info.changelog.is_empty() {
        left_lines.push(Line::styled("Changelog:", Style::new().bold()));
        for entry in info.changelog.iter().take(3) {
            left_lines.push(Line::from(vec![
                Span::styled("• ", Style::new().fg(Color::DarkGray)),
                Span::styled(
                    entry.date.strftime("%Y-%m-%d").to_string(),
                    Style::new().fg(Color::DarkGray),
                ),
                Span::styled(" - ", Style::new().fg(Color::DarkGray)),
                Span::styled(
                    entry.author.clone(),
                    Style::new().fg(Color::DarkGray),
                ),
            ]));
            for l in entry.text.lines().take(3) {
                left_lines.push(render_changelog_line(l));
            }
        }
    }

    // Column 2: Right (Referenced in Changelog)
    static EMPTY_REFS: (
        Vec<b2p_app::domain::Cve>,
        Vec<b2p_app::domain::BugId>,
    ) = (Vec::new(), Vec::new());
    let (cves, bugs) =
        model.packages.references.get(&key).unwrap_or(&EMPTY_REFS);
    let mut right_lines = Vec::new();
    right_lines.push(Line::styled(
        "Referenced in Changelog:",
        Style::new().bold(),
    ));

    // CVEs section
    right_lines.push(Line::styled("  CVEs:", Style::new().bold()));
    if details_loading {
        right_lines.push(Line::from(vec![Span::styled(
            format!("    {} loading…", super::spinner(model)),
            Style::new().fg(Color::Yellow),
        )]));
    } else if cves.is_empty() {
        right_lines
            .push(Line::styled("    (none)", Style::new().fg(Color::DarkGray)));
    } else if !is_expanded && cves.len() > 5 {
        for cve in cves.iter().take(5) {
            right_lines.push(Line::from(vec![
                Span::styled("    • ", Style::new().fg(PRIMARY)),
                Span::raw(cve.to_string()),
            ]));
        }
        let remaining = cves.len() - 5;
        right_lines.push(Line::from(vec![Span::styled(
            format!("    ... ({remaining} more, Enter to see more)"),
            Style::new().fg(Color::Yellow),
        )]));
    } else {
        for cve in cves {
            right_lines.push(Line::from(vec![
                Span::styled("    • ", Style::new().fg(PRIMARY)),
                Span::raw(cve.to_string()),
            ]));
        }
        if is_expanded && cves.len() > 5 {
            right_lines.push(Line::styled(
                "    (Enter to collapse)",
                Style::new().fg(Color::DarkGray),
            ));
        }
    }

    right_lines.push(Line::default());

    // Bugzilla section
    right_lines.push(Line::styled("  Bugzilla:", Style::new().bold()));
    if details_loading {
        right_lines.push(Line::from(vec![Span::styled(
            format!("    {} loading…", super::spinner(model)),
            Style::new().fg(Color::Yellow),
        )]));
    } else if bugs.is_empty() {
        right_lines
            .push(Line::styled("    (none)", Style::new().fg(Color::DarkGray)));
    } else if !is_expanded && bugs.len() > 5 {
        for bug in bugs.iter().take(5) {
            right_lines.push(Line::from(vec![
                Span::styled("    • ", Style::new().fg(PRIMARY)),
                Span::raw(bug.to_string()),
            ]));
        }
        let remaining = bugs.len() - 5;
        right_lines.push(Line::from(vec![Span::styled(
            format!("    ... ({remaining} more, Enter to see more)"),
            Style::new().fg(Color::Yellow),
        )]));
    } else {
        for bug in bugs {
            right_lines.push(Line::from(vec![
                Span::styled("    • ", Style::new().fg(PRIMARY)),
                Span::raw(bug.to_string()),
            ]));
        }
        if is_expanded && bugs.len() > 5 {
            right_lines.push(Line::styled(
                "    (Enter to collapse)",
                Style::new().fg(Color::DarkGray),
            ));
        }
    }

    let content = if use_two_columns {
        zip_columns(left_lines, right_lines, left_w, right_w)
    } else {
        let mut lines = left_lines;
        lines.push(Line::default());
        lines.extend(right_lines);
        lines
    };

    boxed_section(&title, content, frame)
}

fn zip_columns(
    left: Vec<Line<'static>>,
    right: Vec<Line<'static>>,
    left_w: usize,
    right_w: usize,
) -> Vec<Line<'static>> {
    let row_count = left.len().max(right.len());
    let mut rows = Vec::with_capacity(row_count);
    let sep_style = Style::new().fg(Color::DarkGray);

    for i in 0..row_count {
        let mut spans = Vec::new();
        // Left column
        if let Some(l) = left.get(i) {
            let lw = l.width();
            if lw <= left_w {
                spans.extend(l.spans.clone());
                let pad = left_w - lw;
                if pad > 0 {
                    spans.push(Span::raw(" ".repeat(pad)));
                }
            } else {
                let mut rem = left_w;
                for s in &l.spans {
                    let sw = text_width(&s.content);
                    if sw <= rem {
                        rem -= sw;
                        spans.push(s.clone());
                    } else if rem > 0 {
                        let part: String =
                            s.content.chars().take(rem).collect();
                        rem = 0;
                        spans.push(Span::styled(part, s.style));
                    }
                }
            }
        } else {
            spans.push(Span::raw(" ".repeat(left_w)));
        }

        // Separator
        spans.push(Span::styled(" │ ", sep_style));

        // Right column
        if let Some(r) = right.get(i) {
            let rw = r.width();
            if rw <= right_w {
                spans.extend(r.spans.clone());
                let pad = right_w - rw;
                if pad > 0 {
                    spans.push(Span::raw(" ".repeat(pad)));
                }
            } else {
                let mut rem = right_w;
                for s in &r.spans {
                    let sw = text_width(&s.content);
                    if sw <= rem {
                        rem -= sw;
                        spans.push(s.clone());
                    } else if rem > 0 {
                        let part: String =
                            s.content.chars().take(rem).collect();
                        rem = 0;
                        spans.push(Span::styled(part, s.style));
                    }
                }
            }
        } else {
            spans.push(Span::raw(" ".repeat(right_w)));
        }

        rows.push(Line::from(spans));
    }
    rows
}

/// A dim `(none)` under a heading, for a section with no entry.
fn none_line() -> Line<'static> {
    Line::styled("  (none)", Style::new().fg(Color::DarkGray))
}

/// A yellow `loading…` line under a heading, with the spinner running.
fn loading_line(model: &Model) -> Line<'static> {
    Line::from(vec![Span::styled(
        format!("  {} loading…", super::spinner(model)),
        Style::new().fg(Color::Yellow),
    )])
}

fn render_build_status_line(bs: &BuildStatus) -> Line<'static> {
    let state_style = match bs.state.as_str() {
        "succeeded" => Style::new().fg(super::PRIMARY).bold(),
        "failed" | "broken" | "unresolvable" => {
            Style::new().fg(Color::Red).bold()
        }
        "building" | "scheduled" => Style::new().fg(Color::Yellow),
        _ => Style::new().fg(Color::DarkGray),
    };
    Line::from(vec![
        Span::raw(format!("  {:<20} {:<8} ", bs.repository, bs.arch)),
        Span::styled(bs.state.clone(), state_style),
    ])
}

fn render_changelog_line(line: &str) -> Line<'static> {
    let targets = extract_references(line);
    if targets.is_empty() {
        return Line::from(vec![Span::raw("    "), Span::raw(line.to_owned())]);
    }
    let mut spans = vec![Span::raw("    ")];
    let mut last = 0;
    for target in targets {
        let needle = target.to_string();
        if let Some(idx) = line[last..].find(&needle) {
            let start = last + idx;
            if start > last {
                spans.push(Span::raw(line[last..start].to_owned()));
            }
            spans.push(Span::styled(
                needle.clone(),
                Style::new().fg(super::PRIMARY).bold(),
            ));
            last = start + needle.len();
        }
    }
    if last < line.len() {
        spans.push(Span::raw(line[last..].to_owned()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_codestreams_preserves_config_order_with_factory_first() {
        let codestreams = vec![
            Codestream::new("ibs", "SUSE:SLFO:Main"),
            Codestream::new("ibs", "SUSE:SLFO:1.3"),
            Codestream::new("ibs", "SUSE:SLFO:1.2"),
            Codestream::new("ibs", "SUSE:SLFO:1.1"),
            Codestream::new("ibs", "SUSE:ALP:Source:Standard:1.0"),
            Codestream::new("ibs", "SUSE:SLE-15-SP7:Update"),
            Codestream::new("ibs", "SUSE:SLE-15-SP6:Update"),
            Codestream::new("ibs", "SUSE:SLE-15:Update"),
            Codestream::new("ibs", "SUSE:SLE-12-SP6:Update"),
            Codestream::new("ibs", "SUSE:SLE-12:Update"),
        ];

        let sorted = sorted_codestreams(&codestreams);
        assert_eq!(sorted[0].project, "SUSE:SLFO:Main");
        assert_eq!(sorted[1].project, "SUSE:SLFO:1.3");
        assert_eq!(sorted[9].project, "SUSE:SLE-12:Update");

        // When openSUSE:Factory is in the list, it is always first
        let mut with_factory = codestreams.clone();
        with_factory.push(Codestream::new("obs", "openSUSE:Factory"));
        let sorted_factory = sorted_codestreams(&with_factory);
        assert_eq!(sorted_factory[0].project, "openSUSE:Factory");
        assert_eq!(sorted_factory[1].project, "SUSE:SLFO:Main");
        assert_eq!(sorted_factory[2].project, "SUSE:SLFO:1.3");
        assert_eq!(sorted_factory[10].project, "SUSE:SLE-12:Update");
    }
}

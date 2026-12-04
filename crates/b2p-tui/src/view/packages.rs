//! Packages view (tab 4): versions, devel projects, build status, and
//! changelogs per Codestream for Packages carrying a Package Link.

use b2p_app::BuildStatus;
use b2p_app::domain::{Package, extract_references};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::panel;
use crate::model::{Model, Zone};

/// Render the Packages screen (tab 4).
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
            Line::styled("  No Packages linked yet.", Style::new().bold()),
            Line::default(),
            Line::styled(
                "  Link a Package to a Bug with 'l' in the Details view",
                Style::new().fg(Color::DarkGray),
            ),
            Line::styled(
                "  to follow its Codestreams, versions and build status here.",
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
        let prefix = if is_selected { "▶ " } else { "  " };
        let style = if is_selected {
            Style::new().fg(super::PRIMARY).bold()
        } else {
            Style::new().fg(Color::Gray)
        };
        let count_str = if *count == 1 {
            " (1 bug)".to_owned()
        } else {
            format!(" ({count} bugs)")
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

fn render_package_details(model: &Model, frame: &mut Frame, area: Rect) {
    let pkg_name = model
        .packages
        .active_package
        .as_ref()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_else(|| "Package Details".to_owned());

    let is_focused =
        model.packages.focus == crate::model::PackagesFocus::Details;
    let block = panel(&pkg_name, is_focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(pkg) = &model.packages.active_package else {
        let lines = vec![
            Line::default(),
            Line::styled(
                "  Select a Package from the list on the left.",
                Style::new().dim(),
            ),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    };

    let mut lines = Vec::new();

    for cs in &model.codestreams {
        lines.push(Line::default());
        let cs_hdr = format!("─── {}:{} ───", cs.instance, cs.project);
        lines
            .push(Line::styled(cs_hdr, Style::new().fg(super::PRIMARY).bold()));

        let key = (pkg.clone(), cs.clone());
        if let Some(info) = model.packages.package_info.get(&key) {
            let mut info_spans = vec![
                Span::styled("  Version: ", Style::new().bold()),
                Span::raw(info.version.clone()),
            ];
            if let Some(devel) = &info.devel_project {
                info_spans.push(Span::raw("   "));
                info_spans.push(Span::styled("Devel: ", Style::new().bold()));
                info_spans.push(Span::raw(devel.clone()));
            }
            lines.push(Line::from(info_spans));

            let req_text = if info.open_requests.is_empty() {
                "none".to_owned()
            } else {
                info.open_requests.join(", ")
            };
            lines.push(Line::from(vec![
                Span::styled("  Open requests: ", Style::new().bold()),
                Span::raw(req_text),
            ]));

            let active_builds: Vec<&b2p_app::BuildStatus> = info
                .build_status
                .iter()
                .filter(|bs| bs.is_active())
                .collect();
            if !active_builds.is_empty() {
                lines
                    .push(Line::styled("  Build status:", Style::new().bold()));
                for bs in active_builds {
                    lines.push(render_build_status_line(bs));
                }
            }

            if !info.changelog.is_empty() {
                lines.push(Line::styled("  Changelog:", Style::new().bold()));
                for entry in info.changelog.iter().take(3) {
                    lines.push(Line::from(vec![
                        Span::styled(
                            "    • ",
                            Style::new().fg(Color::DarkGray),
                        ),
                        Span::styled(
                            entry.date.to_string(),
                            Style::new().fg(Color::DarkGray),
                        ),
                        Span::styled(" - ", Style::new().fg(Color::DarkGray)),
                        Span::styled(
                            entry.author.clone(),
                            Style::new().fg(Color::DarkGray),
                        ),
                    ]));
                    for l in entry.text.lines().take(4) {
                        lines.push(render_changelog_line(l));
                    }
                }
            }
        } else if let Some(err) = model.packages.errors.get(&key) {
            lines.push(Line::from(vec![
                Span::styled("  ✗ ", Style::new().fg(Color::Red)),
                Span::styled(err.clone(), Style::new().fg(Color::Red)),
            ]));
        } else {
            lines.push(Line::from(vec![Span::styled(
                format!("  {} loading…", crate::view::spinner(model)),
                Style::new().fg(Color::Yellow),
            )]));
        }
    }

    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((model.packages.scroll as u16, 0));
    frame.render_widget(p, inner);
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
        Span::raw(format!("    {:<24} {:<8} ", bs.repository, bs.arch)),
        Span::styled(bs.state.clone(), state_style),
    ])
}

fn render_changelog_line(line: &str) -> Line<'static> {
    let targets = extract_references(line);
    if targets.is_empty() {
        return Line::from(vec![
            Span::raw("      "),
            Span::raw(line.to_owned()),
        ]);
    }
    let mut spans = vec![Span::raw("      ")];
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

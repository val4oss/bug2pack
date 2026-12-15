//! Overlays for Annotations: Tag, Package Link and Note dialogs.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use super::PRIMARY;
use crate::model::Model;

pub(super) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height),
        Constraint::Fill(1),
    ]);
    let [_, row, _] = area.layout(&vertical);
    let horizontal = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width),
        Constraint::Fill(1),
    ]);
    let [_, popup, _] = row.layout(&horizontal);
    popup
}

/// Wrap error text across multiple lines so long messages are never truncated.
pub(super) fn wrap_error_lines(
    err: &str,
    max_width: usize,
) -> Vec<Line<'static>> {
    let prefix = "Error: ";
    let indent = "       ";
    let text_width = max_width.saturating_sub(7).max(20);

    let mut lines = Vec::new();
    let mut current_line = String::new();
    let mut is_first = true;

    for word in err.split_whitespace() {
        if current_line.is_empty() {
            current_line.push_str(word);
        } else if current_line.len() + 1 + word.len() <= text_width {
            current_line.push(' ');
            current_line.push_str(word);
        } else {
            let p = if is_first { prefix } else { indent };
            lines.push(Line::from(vec![
                Span::styled(p, Style::new().fg(Color::Red).bold()),
                Span::styled(
                    std::mem::take(&mut current_line),
                    Style::new().fg(Color::Red),
                ),
            ]));
            is_first = false;
            current_line.push_str(word);
        }
    }

    if !current_line.is_empty() {
        let p = if is_first { prefix } else { indent };
        lines.push(Line::from(vec![
            Span::styled(p, Style::new().fg(Color::Red).bold()),
            Span::styled(current_line, Style::new().fg(Color::Red)),
        ]));
    }

    lines
}

/// Render active overlay dialogs.
pub(crate) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if let Some(dialog) = &model.track_dialog {
        let width = 60.min(area.width);
        let inner_width = usize::from(width.saturating_sub(2));

        let mut input_line =
            vec![Span::styled("Package: ", Style::new().fg(PRIMARY).bold())];
        input_line.extend(dialog.input.spans(true));

        let mut lines = vec![Line::from(input_line), Line::default()];
        if model.track_pending {
            lines.push(Line::from(Span::styled(
                format!("{} checking…", super::spinner(model)),
                Style::new().fg(Color::Yellow),
            )));
        } else if let Some(error) = &dialog.error {
            lines.extend(wrap_error_lines(error, inner_width));
        } else {
            lines.push(Line::styled(
                "It must exist in one of the configured Codestreams.",
                Style::new().fg(Color::DarkGray),
            ));
        }
        lines.push(Line::default());
        lines.push(Line::from("Enter: track · Esc: close").dim());

        let height = u16::try_from(lines.len() + 2).unwrap_or(12);
        let popup = centered(area, width, height.min(area.height));
        frame.render_widget(Clear, popup);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(" Track a Package ");
        let inner = block.inner(popup);
        frame.render_widget(block, popup);
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(package) = &model.untrack_confirm {
        let popup = centered(area, 60.min(area.width), 7.min(area.height));
        frame.render_widget(Clear, popup);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(" Stop tracking ");
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let lines = vec![
            Line::styled(
                format!("Stop tracking {package}?"),
                Style::new().bold(),
            ),
            Line::default(),
            Line::styled(
                "No Bug links it, so nothing else changes.",
                Style::new().fg(Color::DarkGray),
            ),
            Line::default(),
            Line::from("y: yes · n / Esc: no").dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(tag_dlg) = &model.tag_dialog {
        let popup = centered(area, 60.min(area.width), 7.min(area.height));
        frame.render_widget(Clear, popup);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(format!(" Tags on {} ", tag_dlg.bug_id));
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let existing = model
            .annotations
            .get(&tag_dlg.bug_id)
            .map(|a| {
                if a.tags.is_empty() {
                    "(none)".to_owned()
                } else {
                    a.tags
                        .iter()
                        .map(|t| format!("#{}", t.name()))
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            })
            .unwrap_or_else(|| "(none)".to_owned());

        let mut input_line =
            vec![Span::styled("Tag: ", Style::new().fg(PRIMARY).bold())];
        input_line.extend(tag_dlg.input.spans(true));

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(input_line),
            Line::default(),
            Line::from("Enter: toggle · Esc: close").dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(pkg_dlg) = &model.package_dialog {
        let popup = centered(area, 60.min(area.width), 7.min(area.height));
        frame.render_widget(Clear, popup);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(format!(" Package Links on {} ", pkg_dlg.bug_id));
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let existing = model
            .annotations
            .get(&pkg_dlg.bug_id)
            .map(|a| {
                if a.package_links.is_empty() {
                    "(none)".to_owned()
                } else {
                    a.package_links
                        .iter()
                        .map(|l| l.package.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            })
            .unwrap_or_else(|| "(none)".to_owned());

        let mut input_line =
            vec![Span::styled("Package: ", Style::new().fg(PRIMARY).bold())];
        input_line.extend(pkg_dlg.input.spans(true));

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(input_line),
            Line::default(),
            Line::from("Enter: toggle · Esc: close").dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(note_dlg) = &model.note_dialog {
        let width = 68.min(area.width.saturating_sub(2));
        let height = 14.min(area.height.saturating_sub(2));
        let popup = centered(area, width, height);
        frame.render_widget(Clear, popup);

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(format!(" Note on {} ", note_dlg.bug_id));
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let existing = model
            .annotations
            .get(&note_dlg.bug_id)
            .and_then(|a| a.notes.last())
            .map(|n| {
                let text = n.text();
                if let Some((first, _)) = text.split_once('\n') {
                    format!("{first}…")
                } else {
                    text.to_owned()
                }
            })
            .unwrap_or_else(|| "(none)".to_owned());

        let mut lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
        ];

        // Wrap here so rendered rows and cursor navigation agree.
        note_dlg
            .input
            .set_wrap_width(usize::from(inner.width).saturating_sub(4).max(1));
        let shown = usize::from(inner.height.saturating_sub(4)).max(1);
        let rows = note_dlg.input.lines(true);
        let (cursor_row, _) = note_dlg.input.cursor_line_col();
        let first = cursor_row.saturating_sub(shown - 1);
        let start_len = lines.len();
        for l in rows.into_iter().skip(first).take(shown) {
            let mut spans = vec![Span::raw("  ")];
            spans.extend(l.spans);
            lines.push(Line::from(spans));
        }
        for _ in (lines.len() - start_len)..shown {
            lines.push(Line::default());
        }

        lines.push(Line::default());
        lines.push(
            Line::from(
                "Enter: new line · Ctrl+Enter / Ctrl+S: save · Esc: cancel",
            )
            .dim(),
        );
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

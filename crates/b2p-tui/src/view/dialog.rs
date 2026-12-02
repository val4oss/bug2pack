//! Overlays for Annotations: Tag dialog, Package Link dialog, and Note editor.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use super::PRIMARY;
use crate::model::{GroupDialogField, Model};

fn centered(area: Rect, width: u16, height: u16) -> Rect {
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

/// Render active overlay dialogs (Tag, Package Link, Note Editor).
pub(crate) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if let Some(tag_dlg) = &model.tag_dialog {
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

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("Tag: ", Style::new().fg(PRIMARY).bold()),
                Span::styled(tag_dlg.input.text(), Style::new().bold()),
                Span::styled("█", Style::new().fg(PRIMARY)),
            ]),
            Line::default(),
            Line::from(
                "Type name and press Enter to toggle (add/remove). Esc to close.",
            )
            .dim(),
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

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("Package: ", Style::new().fg(PRIMARY).bold()),
                Span::styled(pkg_dlg.input.text(), Style::new().bold()),
                Span::styled("█", Style::new().fg(PRIMARY)),
            ]),
            Line::default(),
            Line::from(
                "Type name and press Enter to toggle (add/remove). Esc to close.",
            )
            .dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(note_dlg) = &model.note_dialog {
        let popup = centered(area, 60.min(area.width), 7.min(area.height));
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
            .map(|n| n.text().to_owned())
            .unwrap_or_else(|| "(none)".to_owned());

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("Note: ", Style::new().fg(PRIMARY).bold()),
                Span::styled(note_dlg.input.text(), Style::new().bold()),
                Span::styled("█", Style::new().fg(PRIMARY)),
            ]),
            Line::default(),
            Line::from("Type note and press Enter to save. Esc to cancel.")
                .dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    } else if let Some(grp_dlg) = &model.group_dialog {
        let height = if grp_dlg.error.is_some() { 13 } else { 11 };
        let popup = centered(
            area,
            68.min(area.width.saturating_sub(2)),
            height.min(area.height.saturating_sub(2)),
        );
        frame.render_widget(Clear, popup);

        let title = if grp_dlg.editing_index.is_some() {
            " Edit Group "
        } else {
            " Add Group "
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(PRIMARY))
            .title_style(Style::new().fg(PRIMARY).bold())
            .title(title);
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let label_style = |field: GroupDialogField| {
            if grp_dlg.field == field {
                Style::new().fg(PRIMARY).bold()
            } else {
                Style::new().fg(Color::DarkGray)
            }
        };

        let cursor_span = |field: GroupDialogField| {
            if grp_dlg.field == field {
                Span::styled("█", Style::new().fg(PRIMARY))
            } else {
                Span::raw("")
            }
        };

        let mut lines = vec![
            Line::from(vec![
                Span::styled("Name: ", label_style(GroupDialogField::Name)),
                Span::styled(grp_dlg.name.text(), Style::new().bold()),
                cursor_span(GroupDialogField::Name),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("Rule: ", label_style(GroupDialogField::Rule)),
                Span::styled(grp_dlg.rule.text(), Style::new().bold()),
                cursor_span(GroupDialogField::Rule),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("From: ", label_style(GroupDialogField::From)),
                Span::styled(grp_dlg.from.text(), Style::new().bold()),
                cursor_span(GroupDialogField::From),
                Span::styled(
                    " (optional saved search names)",
                    Style::new().fg(Color::DarkGray).dim(),
                ),
            ]),
        ];

        if let Some(err) = &grp_dlg.error {
            lines.push(Line::default());
            lines.push(Line::from(vec![
                Span::styled("Error: ", Style::new().fg(Color::Red).bold()),
                Span::styled(err.clone(), Style::new().fg(Color::Red)),
            ]));
        }

        lines.push(Line::default());
        lines.push(
            Line::from("Tab/↓: next field · Enter: save · Esc: cancel").dim(),
        );

        frame.render_widget(Paragraph::new(lines), inner);
    }
}

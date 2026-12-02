//! Overlays for Annotations: Tag, Package Link, Note, and Group dialogs.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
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

/// Render active overlay dialogs.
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
            Line::from(
                "Type name and press Enter to toggle (add/remove). Esc to close.",
            )
            .dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);

        let cur_x = inner.x
            + 5
            + u16::try_from(tag_dlg.input.cursor_width()).unwrap_or(0);
        let cur_y = inner.y + 2;
        if cur_x < inner.x + inner.width && cur_y < inner.y + inner.height {
            frame.set_cursor_position(Position::new(cur_x, cur_y));
        }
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
            Line::from(
                "Type name and press Enter to toggle (add/remove). Esc to close.",
            )
            .dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);

        let cur_x = inner.x
            + 9
            + u16::try_from(pkg_dlg.input.cursor_width()).unwrap_or(0);
        let cur_y = inner.y + 2;
        if cur_x < inner.x + inner.width && cur_y < inner.y + inner.height {
            frame.set_cursor_position(Position::new(cur_x, cur_y));
        }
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

        let mut input_line =
            vec![Span::styled("Note: ", Style::new().fg(PRIMARY).bold())];
        input_line.extend(note_dlg.input.spans(true));

        let lines = vec![
            Line::from(vec![
                Span::styled("Existing: ", Style::new().fg(Color::DarkGray)),
                Span::styled(existing, Style::new().bold()),
            ]),
            Line::default(),
            Line::from(input_line),
            Line::default(),
            Line::from("Type note and press Enter to save. Esc to cancel.")
                .dim(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);

        let cur_x = inner.x
            + 6
            + u16::try_from(note_dlg.input.cursor_width()).unwrap_or(0);
        let cur_y = inner.y + 2;
        if cur_x < inner.x + inner.width && cur_y < inner.y + inner.height {
            frame.set_cursor_position(Position::new(cur_x, cur_y));
        }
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

        let mut name_line =
            vec![Span::styled("Name: ", label_style(GroupDialogField::Name))];
        name_line.extend(
            grp_dlg.name.spans(grp_dlg.field == GroupDialogField::Name),
        );

        let mut rule_line =
            vec![Span::styled("Rule: ", label_style(GroupDialogField::Rule))];
        rule_line.extend(
            grp_dlg.rule.spans(grp_dlg.field == GroupDialogField::Rule),
        );

        let mut from_line =
            vec![Span::styled("From: ", label_style(GroupDialogField::From))];
        from_line.extend(
            grp_dlg.from.spans(grp_dlg.field == GroupDialogField::From),
        );
        from_line.push(Span::styled(
            " (optional saved search names)",
            Style::new().fg(Color::DarkGray).dim(),
        ));

        let mut lines = vec![
            Line::from(name_line),
            Line::default(),
            Line::from(rule_line),
            Line::default(),
            Line::from(from_line),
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

        let (cur_x, cur_y) = match grp_dlg.field {
            GroupDialogField::Name => (
                inner.x
                    + 6
                    + u16::try_from(grp_dlg.name.cursor_width()).unwrap_or(0),
                inner.y,
            ),
            GroupDialogField::Rule => (
                inner.x
                    + 6
                    + u16::try_from(grp_dlg.rule.cursor_width()).unwrap_or(0),
                inner.y + 2,
            ),
            GroupDialogField::From => (
                inner.x
                    + 6
                    + u16::try_from(grp_dlg.from.cursor_width()).unwrap_or(0),
                inner.y + 4,
            ),
        };
        if cur_x < inner.x + inner.width && cur_y < inner.y + inner.height {
            frame.set_cursor_position(Position::new(cur_x, cur_y));
        }
    }
}

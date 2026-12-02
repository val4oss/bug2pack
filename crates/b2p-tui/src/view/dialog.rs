//! Overlays for Annotations: Tag, Package Link, Note, and Group dialogs.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use super::PRIMARY;
use crate::model::{GroupDialogField, Model};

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
            Line::from("Enter: toggle · Esc: close").dim(),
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
            Line::from("Enter: toggle · Esc: close").dim(),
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
        let popup_width = 68.min(area.width.saturating_sub(2));
        let inner_width = usize::from(popup_width.saturating_sub(2));

        let err_lines = grp_dlg
            .error
            .as_deref()
            .map(|err| wrap_error_lines(err, inner_width))
            .unwrap_or_default();

        let base_height = if grp_dlg.from_open {
            11 + u16::try_from(grp_dlg.from_options.len()).unwrap_or(0)
        } else {
            11
        };
        let err_height = if err_lines.is_empty() {
            0
        } else {
            1 + u16::try_from(err_lines.len()).unwrap_or(1)
        };
        let height = base_height + err_height;
        let popup = centered(
            area,
            popup_width,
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

        let from_text = if grp_dlg.from_selected.is_empty() {
            "(all)".to_owned()
        } else {
            grp_dlg.from_selected.join(", ")
        };
        let from_style = if grp_dlg.field == GroupDialogField::From {
            Style::new().fg(PRIMARY).bold()
        } else {
            Style::new().bold()
        };
        let arrow = if grp_dlg.from_open { "▲" } else { "▼" };
        let from_line = vec![
            Span::styled("From: ", label_style(GroupDialogField::From)),
            Span::styled(format!("[ {from_text} ] {arrow}"), from_style),
        ];

        let mut lines = vec![
            Line::from(name_line),
            Line::default(),
            Line::from(rule_line),
            Line::default(),
            Line::from(from_line),
        ];

        if grp_dlg.from_open {
            lines.push(Line::default());
            for (i, opt) in grp_dlg.from_options.iter().enumerate() {
                let is_hovered = grp_dlg.from_cursor == i;
                let is_checked = if i == 0 {
                    grp_dlg.from_selected.is_empty()
                } else {
                    grp_dlg.from_selected.contains(opt)
                };
                let check = if is_checked { "[x] " } else { "[ ] " };
                let prefix = if is_hovered { " ▸ " } else { "   " };
                let item_style = if is_hovered {
                    Style::new()
                        .fg(PRIMARY)
                        .bold()
                        .bg(Color::Rgb(0x20, 0x40, 0x30))
                } else if is_checked {
                    Style::new().bold()
                } else {
                    Style::new().fg(Color::Gray)
                };
                lines.push(Line::from(vec![Span::styled(
                    format!("{prefix}{check}{opt}"),
                    item_style,
                )]));
            }
        }

        if !err_lines.is_empty() {
            lines.push(Line::default());
            lines.extend(err_lines);
        }

        lines.push(Line::default());
        let hint_text = if grp_dlg.from_open {
            "↑/↓: move · Space: toggle · Enter: done · Esc: close"
        } else {
            "Tab: field · Space on From: dropdown · Enter: save · Esc: cancel"
        };
        lines.push(Line::from(hint_text).dim());

        frame.render_widget(Paragraph::new(lines), inner);

        if !grp_dlg.from_open && grp_dlg.field != GroupDialogField::From {
            let (cur_x, cur_y) = match grp_dlg.field {
                GroupDialogField::Name => (
                    inner.x
                        + 6
                        + u16::try_from(grp_dlg.name.cursor_width())
                            .unwrap_or(0),
                    inner.y,
                ),
                GroupDialogField::Rule => (
                    inner.x
                        + 6
                        + u16::try_from(grp_dlg.rule.cursor_width())
                            .unwrap_or(0),
                    inner.y + 2,
                ),
                GroupDialogField::From => (inner.x + 6, inner.y + 4),
            };
            if cur_x < inner.x + inner.width && cur_y < inner.y + inner.height {
                frame.set_cursor_position(Position::new(cur_x, cur_y));
            }
        }
    }
}

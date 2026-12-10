//! The Groups screen: Bugs organised by Rules.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table};

use super::badge::status_style;
use super::panel;
use super::spinner;
use super::text::one_line;
use crate::model::{GroupsFocus, Model};

/// Highlight background for the selected item in the focused panel.
const SELECTED_BG: Color = Color::Rgb(0x28, 0x38, 0x30);
/// Highlight background for the selected item in an unfocused panel.
const SELECTED_BG_DIM: Color = Color::Rgb(0x20, 0x24, 0x22);

/// Draw the Groups screen: list of Groups on the left, Bugs on the right.
pub(crate) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if area.width < 10 || area.height < 4 {
        return;
    }

    let split = Layout::horizontal([
        Constraint::Percentage(30),
        Constraint::Percentage(70),
    ]);
    let [left, right] = area.layout(&split);

    render_groups_list(model, frame, left);
    render_group_bugs(model, frame, right);
}

fn render_groups_list(model: &Model, frame: &mut Frame, area: Rect) {
    let focused = model.groups.focus == GroupsFocus::Groups;
    let block = panel("Groups", focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }

    if model.groups.groups.is_empty() {
        let msg = Line::from("No Groups configured").dim();
        frame.render_widget(Paragraph::new(msg), inner);
        return;
    }

    let tint = if focused {
        SELECTED_BG
    } else {
        SELECTED_BG_DIM
    };

    let mut lines = Vec::new();
    for (i, gb) in model.groups.groups.iter().enumerate() {
        let name = &gb.group.name;
        let mut line = if model.groups.loading && gb.hits.is_empty() {
            Line::from(vec![
                Span::raw(format!("  {name} (")),
                Span::styled(spinner(model), Style::new().fg(Color::Yellow)),
                Span::raw(" …)"),
            ])
        } else {
            let count = gb.hits.len();
            Line::from(format!("  {name} ({count})"))
        };
        if i == model.groups.selected_group {
            line = line.bg(tint).bold();
        }
        lines.push(line);
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_group_bugs(model: &Model, frame: &mut Frame, area: Rect) {
    let focused = model.groups.focus == GroupsFocus::Bugs;
    let title = model
        .groups
        .selected_group()
        .map(|gb| format!("{} ({})", gb.group.name, gb.hits.len()))
        .unwrap_or_else(|| "Bugs".into());
    let block = panel(&title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let Some(gb) = model.groups.selected_group() else {
        let msg = Line::from("Select a Group").dim();
        frame.render_widget(Paragraph::new(msg), inner);
        return;
    };

    if model.groups.loading && gb.hits.is_empty() {
        let msg = Line::from(vec![
            Span::styled(
                format!("{} ", spinner(model)),
                Style::new().fg(Color::Yellow),
            ),
            Span::styled("Loading…", Style::new().fg(Color::Yellow)),
        ]);
        frame.render_widget(Paragraph::new(msg), inner);
        return;
    }

    if gb.hits.is_empty() {
        let msg = Line::from("No Bugs in this Group").dim();
        frame.render_widget(Paragraph::new(msg), inner);
        return;
    }

    let tint = if focused {
        SELECTED_BG
    } else {
        SELECTED_BG_DIM
    };

    let header = Row::new([
        Cell::from("Bug"),
        Cell::from("Status"),
        Cell::from("Summary"),
    ])
    .style(Style::new().add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = gb
        .hits
        .iter()
        .enumerate()
        .map(|(i, hit)| {
            let id_str = hit.bug.id.to_string();
            let status_str = hit.bug.status.native();
            let style = status_style(status_str).unwrap_or_default();
            let summary = one_line(&hit.bug.summary);

            let row = Row::new([
                Cell::from(id_str),
                Cell::from(format!(" {status_str} ")).style(style),
                Cell::from(summary),
            ]);
            if i == model.groups.selected_bug {
                row.style(Style::new().bg(tint).bold())
            } else {
                row
            }
        })
        .collect();

    let widths = [
        Constraint::Length(14),
        Constraint::Length(16),
        Constraint::Fill(1),
    ];
    let table = Table::new(rows, widths).header(header);
    frame.render_widget(table, inner);
}

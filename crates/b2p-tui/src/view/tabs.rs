//! The top tab bar: available screens and number shortcuts to switch.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::PRIMARY;
use crate::model::{Model, Screen, Zone};

/// Highlight background for the active tab.
const ACTIVE_BG: Color = Color::Rgb(0x20, 0x40, 0x30);

/// Draw the top tab navigation bar.
pub(crate) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if area.width < 20 || area.height == 0 {
        return;
    }

    let active_tab = match model.screen() {
        Screen::Search => 1,
        Screen::Results => 2,
        Screen::Details => {
            if model.details.as_ref().is_some_and(|d| d.as_popup) {
                4
            } else {
                2
            }
        }
        Screen::Groups => 3,
        Screen::Packages => 4,
    };
    let bugs_available = model.results.is_some();

    let tab_style = |tab_num: u8, available: bool| -> (Style, Style) {
        if tab_num == active_tab {
            (
                Style::new().fg(PRIMARY).bold().bg(ACTIVE_BG),
                Style::new().fg(PRIMARY).bold().bg(ACTIVE_BG),
            )
        } else if available {
            (Style::new().fg(PRIMARY), Style::new().fg(Color::Gray))
        } else {
            (
                Style::new().fg(Color::DarkGray),
                Style::new().fg(Color::DarkGray).dim(),
            )
        }
    };

    let (num1_s, text1_s) = tab_style(1, true);
    let (num2_s, text2_s) = tab_style(2, bugs_available);
    let (num3_s, text3_s) = tab_style(3, true);
    let (num4_s, text4_s) = tab_style(4, true);

    let sep_s = Style::new().fg(Color::DarkGray);

    let left_spans = vec![
        Span::styled(" ", Style::new()),
        Span::styled("1", num1_s),
        Span::styled(" Search", text1_s),
        Span::styled(" ", text1_s),
        Span::styled(" │ ", sep_s),
        Span::styled("2", num2_s),
        Span::styled(" Bugs", text2_s),
        Span::styled(" ", text2_s),
        Span::styled(" │ ", sep_s),
        Span::styled("3", num3_s),
        Span::styled(" Groups", text3_s),
        Span::styled(" ", text3_s),
        Span::styled(" │ ", sep_s),
        Span::styled("4", num4_s),
        Span::styled(" Packages", text4_s),
        Span::styled(" ", text4_s),
    ];

    let right_spans = vec![
        Span::styled("1-4 switch tab", Style::new().fg(Color::DarkGray)),
        Span::styled(" ", Style::new()),
    ];

    let right_width = 16u16;
    if area.width > right_width + 45 {
        let split = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(right_width),
        ]);
        let [left_area, right_area] = area.layout(&split);
        frame.render_widget(Paragraph::new(Line::from(left_spans)), left_area);
        frame.render_widget(
            Paragraph::new(Line::from(right_spans))
                .alignment(ratatui::layout::Alignment::Right),
            right_area,
        );
    } else {
        frame.render_widget(Paragraph::new(Line::from(left_spans)), area);
    }

    // Register clickable regions for the tabs
    let y = area.y;
    model.register(Rect::new(area.x + 1, y, 10, 1), "Search Tab", Zone::Plain);
    model.register(Rect::new(area.x + 14, y, 8, 1), "Bugs Tab", Zone::Plain);
    model.register(Rect::new(area.x + 25, y, 10, 1), "Groups Tab", Zone::Plain);
    model.register(
        Rect::new(area.x + 38, y, 12, 1),
        "Packages Tab",
        Zone::Plain,
    );
}

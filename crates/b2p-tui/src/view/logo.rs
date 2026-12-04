//! The header: the B2P logo with the application title beside it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::PRIMARY;

/// The logo in half blocks: each row of text is two pixel rows, so the 8
/// pixel tall letters take 4 rows.
pub(super) const LOGO: [&str; 4] = [
    "██▀▀█▄ ▄█▀▀█▄ ██▀▀█▄",
    "██▄▄█▀    ▄█▀ ██▄▄█▀",
    "██▀▀█▄  ▄█▀   ██    ",
    "██▄▄█▀ ██▄▄▄▄ ██    ",
];

/// Height of the header, in rows.
pub(super) const HEIGHT: u16 = 4;

/// Gap between the logo and the title, in columns.
const GAP: u16 = 3;

/// Draw the logo and title centered horizontally in `area`.
pub(super) fn render(frame: &mut Frame, area: Rect) {
    let logo_width = u16::try_from(Line::from(LOGO[0]).width()).unwrap_or(20);
    let title_line1 = "bug2pack";
    let title_line2 = concat!("v", env!("CARGO_PKG_VERSION"));
    let title_width =
        u16::try_from(title_line1.len().max(title_line2.len())).unwrap_or(8);

    let content_width = logo_width + GAP + title_width;
    let left_margin = area.width.saturating_sub(content_width) / 2;

    let split = Layout::horizontal([
        Constraint::Length(left_margin),
        Constraint::Length(logo_width),
        Constraint::Length(GAP),
        Constraint::Length(title_width),
        Constraint::Fill(1),
    ]);
    let [_, logo_area, _, title_area, _] = area.layout(&split);

    let style = Style::new().fg(PRIMARY);
    let lines: Vec<Line> = LOGO
        .iter()
        .map(|row| Line::from(*row).style(style))
        .collect();
    frame.render_widget(Paragraph::new(lines), logo_area);

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ]);
    let [_, name_row, ver_row, _] = title_area.layout(&rows);

    frame.render_widget(
        Line::from(Span::styled("bug2pack", Style::new().fg(PRIMARY).bold())),
        name_row,
    );
    frame.render_widget(
        Line::from(Span::styled(title_line2, Style::new().fg(Color::DarkGray))),
        ver_row,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_a_regular_block_of_four_rows() {
        assert_eq!(LOGO.len(), usize::from(HEIGHT));
        let width = Line::from(LOGO[0]).width();
        assert!(LOGO.iter().all(|row| Line::from(*row).width() == width));
    }
}

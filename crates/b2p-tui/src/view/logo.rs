//! The header: the B2P logo with the application title beside it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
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

/// Draw the logo at the left of `area` and the title beside it, on the
/// second row of the logo.
pub(super) fn render(frame: &mut Frame, area: Rect) {
    let width = u16::try_from(Line::from(LOGO[0]).width()).unwrap_or(0);
    let split = Layout::horizontal([
        Constraint::Length(width),
        Constraint::Length(GAP),
        Constraint::Fill(1),
    ]);
    let [logo, _, title] = area.layout(&split);

    let style = Style::new().fg(PRIMARY);
    let lines: Vec<Line> = LOGO
        .iter()
        .map(|row| Line::from(*row).style(style))
        .collect();
    frame.render_widget(Paragraph::new(lines), logo);

    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]);
    let [_, title_row] = title.layout(&rows);
    frame.render_widget(
        Line::from("bug2pack: Bug to Package").bold(),
        title_row,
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

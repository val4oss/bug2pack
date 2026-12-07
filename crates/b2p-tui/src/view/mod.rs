//! Drawing the [`Model`] (the View of the Elm architecture). A pure
//! function of the model: it never changes it.

mod badge;
mod bar;
mod details;
mod dialog;
mod edit;
mod groups;
mod help;
mod logo;
mod packages;
mod preview;
mod results;
mod search;
mod select;
mod tabs;
mod text;

pub(crate) use packages::sorted_codestreams;
pub(crate) use search::is_email;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};

use text::width as text_width;

use crate::model::{Model, Screen};

/// The size and focus state of one box on a screen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoxFrame {
    /// The outer width of the box, in columns.
    pub width: usize,
    /// Whether the box currently holds the focus.
    pub focused: bool,
}

impl BoxFrame {
    /// The width inside the box borders, in columns.
    #[must_use]
    pub fn inner_width(&self) -> usize {
        self.width.saturating_sub(2)
    }
}

/// The primary colour: SUSE green (#30BA78). Used for the logo, the focused
/// panel and everything that belongs to it, such as the `>` prompt.
pub(crate) const PRIMARY: Color = Color::Rgb(0x30, 0xBA, 0x78);

/// Colour of information messages, such as the hint under the search box.
pub(crate) const INFO: Color = Color::Cyan;

/// Colour of a panel that does not have the focus.
const UNFOCUSED: Color = Color::DarkGray;

/// A panel: rounded corners, and a title with a space on each side so it
/// does not touch the border. The focused panel is drawn in [`PRIMARY`] with a
/// bold title, the others in grey.
pub(crate) fn panel(title: &str, focused: bool) -> Block<'static> {
    let (colour, title_style) = if focused {
        (PRIMARY, Style::new().fg(PRIMARY).bold())
    } else {
        (UNFOCUSED, Style::new().fg(UNFOCUSED))
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(colour))
        .title_style(title_style)
        .title(format!(" {title} "))
}

/// Wrap `content` in a rounded box with `title` styled in [`PRIMARY`] green
/// when focused, or [`UNFOCUSED`] gray when unfocused.
pub(crate) fn boxed_section(
    title: &str,
    content: Vec<Line<'static>>,
    frame: BoxFrame,
) -> Vec<Line<'static>> {
    if frame.width < 2 {
        return Vec::new();
    }
    let (border_style, title_style) = if frame.focused {
        (Style::new().fg(PRIMARY), Style::new().fg(PRIMARY).bold())
    } else {
        (Style::new().fg(UNFOCUSED), Style::new().fg(UNFOCUSED))
    };

    let mut lines = Vec::new();
    let inner_width = frame.inner_width();

    // Top border: ╭ Title ──────────╮
    let title_text = format!(" {title} ");
    let title_w = text_width(&title_text);
    let (shown_title, dashes) = if title_w <= inner_width {
        (title_text, inner_width - title_w)
    } else {
        let safe: String = title_text.chars().take(inner_width).collect();
        let safe_w = text_width(&safe);
        (safe, inner_width.saturating_sub(safe_w))
    };

    lines.push(Line::from(vec![
        Span::styled("╭", border_style),
        Span::styled(shown_title, title_style),
        Span::styled("─".repeat(dashes), border_style),
        Span::styled("╮", border_style),
    ]));

    // Content lines: │ content ...   │
    for line in content {
        let line_w = line.width();
        let mut spans = vec![Span::styled("│", border_style)];
        if line_w <= inner_width {
            spans.extend(line.spans);
            spans.push(Span::raw(" ".repeat(inner_width - line_w)));
        } else {
            let mut remaining = inner_width;
            for span in line.spans {
                let sw = text_width(&span.content);
                if sw <= remaining {
                    remaining -= sw;
                    spans.push(span);
                } else if remaining > 0 {
                    let part: String =
                        span.content.chars().take(remaining).collect();
                    remaining = 0;
                    spans.push(Span::styled(part, span.style));
                }
            }
        }
        spans.push(Span::styled("│", border_style));
        lines.push(Line::from(spans));
    }

    // Bottom border: ╰───────────────╯
    lines.push(Line::from(vec![
        Span::styled("╰", border_style),
        Span::styled("─".repeat(inner_width), border_style),
        Span::styled("╯", border_style),
    ]));

    lines
}

/// The frames of the loading spinner.
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// The current frame of the loading spinner.
pub(crate) fn spinner(model: &Model) -> &'static str {
    SPINNER[model.spinner % SPINNER.len()]
}

/// Draw the visible screen, the top tabs, bottom bar, and overlays.
pub fn view(model: &Model, frame: &mut Frame) {
    model.clear_regions();
    if frame.area().height >= 6 {
        let layout = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ]);
        let [top, body, bottom] = frame.area().layout(&layout);
        tabs::render(model, frame, top);
        match model.screen() {
            Screen::Search => search::render(model, frame, body),
            Screen::Results => results::render(model, frame, body),
            Screen::Details => details::render(model, frame, body),
            Screen::Groups => groups::render(model, frame, body),
            Screen::Packages => packages::render(model, frame, body),
        }
        bar::render(model, frame, bottom);
        help::render(model, frame, body);
        dialog::render(model, frame, body);
        edit::render(model, frame, body);
    } else {
        match model.screen() {
            Screen::Search => search::render(model, frame, frame.area()),
            Screen::Results => results::render(model, frame, frame.area()),
            Screen::Details => details::render(model, frame, frame.area()),
            Screen::Groups => groups::render(model, frame, frame.area()),
            Screen::Packages => packages::render(model, frame, frame.area()),
        }
    }
    select::apply(model, frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::render;

    #[test]
    fn tiny_terminals_do_not_panic() {
        let model = Model::new();
        for (w, h) in [(0, 0), (1, 1), (5, 2), (200, 1), (3, 40)] {
            render(w, h, |f| view(&model, f));
        }
    }
}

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

pub(crate) use search::is_email;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, BorderType};

use crate::model::{Model, Screen};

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

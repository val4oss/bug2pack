//! Drawing the [`Model`] (the View of the Elm architecture). A pure
//! function of the model: it never changes it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::model::{Model, Screen};

/// Draw the visible screen.
pub fn view(model: &Model, frame: &mut Frame) {
    match model.screen() {
        Screen::Search => search_placeholder(frame),
    }
}

/// Stand-in until the search view exists (next step of Slice 1).
fn search_placeholder(frame: &mut Frame) {
    let layout = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ]);
    let [title, body, hint] = frame.area().layout(&layout);
    frame.render_widget(
        Line::from("bug2pack: Bug to Package").bold().centered(),
        title,
    );
    frame.render_widget(
        Paragraph::new("The search view arrives in the next step.").centered(),
        body,
    );
    frame.render_widget(Line::from("q quit").dim(), hint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::render;

    #[test]
    fn search_placeholder_80x10() {
        let model = Model::new();
        insta::assert_snapshot!(render(80, 10, |f| view(&model, f)));
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let model = Model::new();
        for (w, h) in [(0, 0), (1, 1), (5, 2), (200, 1)] {
            render(w, h, |f| view(&model, f));
        }
    }
}

//! The help overlay: the keys of the screen underneath, in a popup.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::{PRIMARY, panel};
use crate::help::sections;
use crate::model::Model;

/// The widest the popup gets; wider screens leave room around it.
const MAX_WIDTH: u16 = 72;

/// Room kept for the keys before their description.
const KEYS_WIDTH: usize = 20;

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let Some(help) = model.help.as_ref() else {
        return;
    };
    let lines = content(model);

    // As tall as the content when it fits, else as tall as the screen.
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2)
        .min(area.height);
    let popup = centered(area, MAX_WIDTH.min(area.width), height);

    frame.render_widget(Clear, popup);
    let block = panel("Help", true);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let scroll = help.scroll.fit(lines.len(), inner.height);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

/// A `width` by `height` rectangle in the middle of `area`.
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = area.layout(
        &Layout::vertical([Constraint::Length(height)])
            .flex(ratatui::layout::Flex::Center),
    );
    let [popup] = row.layout(
        &Layout::horizontal([Constraint::Length(width)])
            .flex(ratatui::layout::Flex::Center),
    );
    popup
}

fn content(model: &Model) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (i, section) in
        sections(model.screen(), &model.keymap).iter().enumerate()
    {
        if i > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::from(section.title).fg(PRIMARY).bold());
        for row in &section.rows {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {:<KEYS_WIDTH$}", row.keys),
                    Style::new().bold(),
                ),
                Span::styled(row.text, Style::new().fg(Color::Gray)),
            ]));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::testing::{
        answer_all, buffer_after, press, render, searched, typed,
    };
    use crate::update::update;
    use crate::view::view;

    fn screen(model: &Model, w: u16, h: u16) -> String {
        render(w, h, |f| view(model, f))
    }

    fn open(model: &mut Model) {
        update(model, press(KeyCode::F(1)));
    }

    #[test]
    fn the_help_of_the_search_screen() {
        let mut model = typed("curl");
        open(&mut model);
        let shown = screen(&model, 100, 34);
        assert!(shown.contains("╭ Help ─"));
        assert!(shown.contains("Run the search"));
        assert!(shown.contains("F1 in a text box"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_help_of_the_results_screen() {
        let (mut model, commands) = searched("alice@example.com").await;
        answer_all(&mut model, commands).await;
        open(&mut model);
        let shown = screen(&model, 100, 34);
        assert!(shown.contains("Results") && shown.contains("Filter box"));
        assert!(shown.contains("j/↓, k/↑"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_help_of_the_details_screen() {
        let (mut model, commands) = searched("CVE-2024-1001").await;
        answer_all(&mut model, commands).await;
        update(&mut model, press(KeyCode::Enter));
        open(&mut model);
        let shown = screen(&model, 100, 34);
        assert!(shown.contains("Scroll a page"));
        assert!(!shown.contains("Filter the list"));
        insta::assert_snapshot!(shown);
    }

    #[test]
    fn the_screen_underneath_stays_visible_around_the_popup() {
        let mut model = Model::new();
        open(&mut model);
        let shown = screen(&model, 120, 40);
        // The logo above the popup and the bar below it are still there.
        assert!(shown.lines().nth(2).is_some_and(|l| l.contains("██▀▀█▄")));
        assert!(
            shown
                .lines()
                .last()
                .is_some_and(|l| l.contains("Esc close"))
        );
    }

    #[test]
    fn the_popup_is_centered_and_capped_in_width() {
        let mut model = Model::new();
        open(&mut model);
        let shown = screen(&model, 120, 40);
        let top = shown
            .lines()
            .find(|l| l.contains("╭ Help"))
            .and_then(|l| l.find("╭ Help").map(|at| l[..at].chars().count()));
        // 120 columns, 72 wide: 24 columns on each side, after the quote.
        assert_eq!(top, Some(1 + 24));
    }

    #[test]
    fn the_popup_is_drawn_in_the_focus_colour() {
        let mut model = Model::new();
        open(&mut model);
        let buffer = buffer_after(100, 34, |f| view(&model, f));
        let symbol = |x: u16, y: u16| {
            buffer
                .cell((x, y))
                .map(|c| c.symbol().to_owned())
                .unwrap_or_default()
        };
        // Find the corner by the title next to it, wherever it is centered.
        let corner = (0..34u16)
            .flat_map(|y| (0..100u16).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let word: String =
                    (x + 2..x + 6).map(|c| symbol(c, y)).collect();
                symbol(x, y) == "╭" && word == "Help"
            })
            .expect("no popup on the screen");
        assert_eq!(buffer[corner].fg, PRIMARY);
    }

    #[test]
    fn a_short_terminal_scrolls_to_the_end_of_the_help() {
        let mut model = Model::new();
        open(&mut model);
        update(&mut model, press(KeyCode::Char('G')));
        // 8 rows: the popup is at most 7 tall, 5 lines of content.
        let shown = screen(&model, 100, 8);
        assert!(shown.contains("Quit"), "{shown}");
        // And back to the top again.
        update(&mut model, press(KeyCode::Char('g')));
        assert!(screen(&model, 100, 8).contains("Search"));
    }

    #[test]
    fn the_help_never_panics_on_odd_sizes() {
        let mut model = Model::new();
        open(&mut model);
        for (w, h) in [
            (0, 0),
            (1, 1),
            (2, 40),
            (10, 3),
            (200, 2),
            (40, 9),
            (72, 20),
        ] {
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('G')));
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('g')));
        }
    }

    #[test]
    fn a_remapped_key_shows_in_the_help() {
        use ratatui::crossterm::event::KeyModifiers;

        use crate::keymap::Action;

        let mut model = Model::new();
        model.results = Some(crate::results::ResultsState::new(Vec::new()));
        model.push(crate::model::Screen::Results);
        model
            .keymap
            .bind(KeyCode::Char('x'), KeyModifiers::NONE, Action::Open);
        open(&mut model);
        let shown = screen(&model, 100, 34);
        // The characters come first, then the named keys.
        assert!(shown.contains("x/Enter"), "{shown}");

        // In the search box `x` is typed, so it is not listed there.
        let mut search = Model::new();
        search.keymap.bind(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
            Action::Open,
        );
        open(&mut search);
        let shown = screen(&search, 100, 34);
        assert!(!shown.contains("x/Enter") && shown.contains("Run the search"));
    }
}

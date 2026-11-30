//! The bar at the bottom: a search in progress, a message, or key hints.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use crate::model::{Model, NoticeKind, Screen};

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let line = if model.search.pending.is_some() {
        Line::from("Searching…").yellow()
    } else if let Some(notice) = &model.notice {
        match notice.kind {
            NoticeKind::Info => Line::from(notice.text.as_str()),
            NoticeKind::Error => {
                Line::from(format!("Error: {}", notice.text)).red().bold()
            }
        }
    } else {
        Line::from(hint(model)).dim()
    };
    frame.render_widget(line, area);
}

/// The keys that matter on the visible screen.
fn hint(model: &Model) -> &'static str {
    match model.screen() {
        Screen::Search => "Enter search · Ctrl-U clear · Esc quit",
        Screen::Details => {
            "j/k scroll · PgUp/PgDn page · g/G top/bottom · Esc back"
        }
        Screen::Results => {
            if model.results.as_ref().is_some_and(|r| r.filtering) {
                "type to filter · ↑/↓ move · Enter keep · Esc clear"
            } else {
                "j/k move · Tab panel · / filter · b/B split · s sort · \
                 p/P panels · Enter open · Esc back"
            }
        }
    }
}

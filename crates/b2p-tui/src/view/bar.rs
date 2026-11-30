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
        Line::from(hint(model.screen())).dim()
    };
    frame.render_widget(line, area);
}

/// The keys that matter on `screen`.
fn hint(screen: Screen) -> &'static str {
    match screen {
        Screen::Search => "Enter search · Ctrl-U clear · Esc quit",
        Screen::Results => {
            "j/k move · Tab panel · s sort · S reverse · Esc back"
        }
    }
}

//! The mouse selection: highlight it, and extract its text from what was
//! drawn. A selection never leaves its box, so neighbouring columns and
//! borders are never part of it.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::style::Modifier;

use crate::model::{Model, TextSelection};

/// Highlight the selection, and extract its text when a copy is due.
pub(super) fn apply(model: &Model, frame: &mut Frame) {
    let Some(selection) = model.selection.as_ref() else {
        return;
    };
    let buffer = frame.buffer_mut();
    if model.copy_requested() {
        let text = extract(buffer, selection);
        model.set_copied(selection.label.clone(), text);
    }
    for (x, y, width) in rows(selection) {
        for col in x..x.saturating_add(width) {
            if let Some(cell) = buffer.cell_mut((col, y)) {
                cell.modifier.insert(Modifier::REVERSED);
            }
        }
    }
}

/// The selected part of each row: `(first column, row, width)`. The first
/// and last rows start and stop at the anchor and the pointer; the rows
/// between span the whole box.
fn rows(selection: &TextSelection) -> Vec<(u16, u16, u16)> {
    let b = selection.bounds;
    let ((sx, sy), (ex, ey)) = selection.ordered_points();
    let right = b.x.saturating_add(b.width).saturating_sub(1);
    (sy..=ey)
        .map(|y| {
            let from = if y == sy { sx } else { b.x };
            let to = if y == ey { ex } else { right };
            (from, y, to.saturating_sub(from).saturating_add(1))
        })
        .collect()
}

/// The text of the selection, one line per row, without trailing blanks.
fn extract(buffer: &Buffer, selection: &TextSelection) -> String {
    let lines: Vec<String> = rows(selection)
        .into_iter()
        .map(|(x, y, width)| {
            let mut line = String::new();
            for col in x..x.saturating_add(width) {
                if let Some(cell) = buffer.cell((col, y)) {
                    line.push_str(cell.symbol());
                }
            }
            line.trim_end().to_owned()
        })
        .collect();
    lines.join("\n").trim_end().to_owned()
}

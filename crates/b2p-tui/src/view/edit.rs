//! The update dialog: the form, the summary, and the warnings.

use b2p_app::EmailStatus;
use b2p_app::domain::QA_CONTACT;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use super::PRIMARY;
use super::dialog::{centered, wrap_error_lines};
use crate::edit::{
    Back, Field, Mode, Person, ReplyPicker, Stage, UpdateDialog, problems,
};
use crate::model::Model;

/// Width of the labels column.
const LABEL: u16 = 15;

/// Lines of the comment shown at once.
const COMMENT_LINES: usize = 5;

/// Lines of the comment shown at once when it is the whole dialog.
const COMMENT_LINES_ALONE: usize = 10;

fn label(field: Field) -> &'static str {
    match field {
        Field::Status => "Status",
        Field::Resolution => "Resolution",
        Field::Assignee => "Assignee",
        Field::QaContact => "QA contact",
        Field::Priority => "Priority",
        Field::Severity => "Severity",
        Field::Cc => "CC",
        Field::Needinfo => "Needinfo",
        Field::Comment => "Comment",
        Field::Private => "Private",
    }
}

/// The value a select field shows next to what the Bug has now.
fn current(dialog: &UpdateDialog, field: Field) -> String {
    let bug = &dialog.base;
    match field {
        Field::Status => bug.status.native().to_owned(),
        Field::Resolution => bug.resolution.clone().unwrap_or_default(),
        Field::Priority => bug.priority.clone().unwrap_or_default(),
        Field::Severity => bug.severity.clone().unwrap_or_default(),
        Field::Assignee => bug.assignee.clone().unwrap_or_default(),
        Field::QaContact => {
            bug.extra.get(QA_CONTACT).cloned().unwrap_or_default()
        }
        _ => String::new(),
    }
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// The list of Comments to choose the one to reply to.
fn render_picker(picker: &ReplyPicker, frame: &mut Frame, area: Rect) {
    let popup = centered(area, 78.min(area.width), area.height.min(20));
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(PRIMARY))
        .title_style(Style::new().fg(PRIMARY).bold())
        .title(format!(" Reply to which Comment of {}? ", picker.base.id));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let rows = usize::from(inner.height);
    let first = picker.cursor.saturating_sub(rows.saturating_sub(1));
    let lines: Vec<Line<'static>> = picker
        .base
        .comments
        .iter()
        .enumerate()
        .skip(first)
        .take(rows)
        .map(|(i, c)| {
            let first_line = c.text.lines().next().unwrap_or_default();
            let mark = if c.private { " 🔒" } else { "" };
            let text = format!(
                "{} #{:<3} {}{mark}: {first_line}",
                if i == picker.cursor { "▸" } else { " " },
                c.number,
                c.author,
            );
            if i == picker.cursor {
                Line::styled(text, Style::new().fg(PRIMARY).bold())
            } else {
                Line::raw(text)
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

pub(crate) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    if let Some(picker) = &model.reply_picker {
        render_picker(picker, frame, area);
    }
    let Some(dialog) = &model.update_dialog else {
        return;
    };
    let width = 78.min(area.width);
    let height = if dialog.mode == Mode::Comment { 22 } else { 30 };
    let popup = centered(area, width, area.height.min(height));
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(PRIMARY))
        .title_style(Style::new().fg(PRIMARY).bold())
        .title(format!(
            " {} {} ",
            if dialog.mode == Mode::Comment {
                if dialog.reply.is_some() {
                    "Reply on"
                } else {
                    "Comment on"
                }
            } else {
                "Update"
            },
            dialog.base.id
        ));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let (mut lines, hint) = match &dialog.stage {
        Stage::Editing | Stage::Checking(_) => form(dialog, inner.width),
        Stage::Confirm(checks) => {
            (summary(dialog, checks), confirm_hint(checks))
        }
        Stage::ForceConfirm { reasons, back } => {
            (force(dialog, reasons, back), "Y force the write · Esc back")
        }
        Stage::Submitting(_) => {
            (vec![Line::styled("Writing…", Style::new().fg(PRIMARY))], "")
        }
        Stage::Collision(c) => (
            collision(c),
            "F force · r rework on the current Bug · Esc cancel",
        ),
    };
    if let Stage::Checking(_) = dialog.stage {
        lines.push(Line::styled(
            "Checking the emails with the Bug Tracker…",
            Style::new().fg(PRIMARY),
        ));
    }
    if let Some(error) = &dialog.error {
        lines.extend(wrap_error_lines(error, usize::from(inner.width)));
    }
    let hint = if matches!(dialog.stage, Stage::Checking(_)) {
        "Esc stop waiting"
    } else {
        hint
    };
    let body_height = inner.height.saturating_sub(1);
    let body = Rect::new(inner.x, inner.y, inner.width, body_height);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    let hint_area = Rect::new(
        inner.x,
        inner.y + body_height,
        inner.width,
        inner.height.min(1),
    );
    frame.render_widget(Paragraph::new(Span::styled(hint, dim())), hint_area);
}

fn confirm_hint(checks: &[b2p_app::EmailCheck]) -> &'static str {
    if checks.iter().all(|(_, s)| *s == EmailStatus::Known) {
        "Enter/y write it · Esc back to the form"
    } else {
        "F force… · Esc back to the form"
    }
}

/// The form.
fn form(
    dialog: &UpdateDialog,
    width: u16,
) -> (Vec<Line<'static>>, &'static str) {
    let mut lines = vec![
        Line::styled(dialog.base.summary.clone(), dim()),
        Line::default(),
    ];
    if let Some(to) = dialog.reply_target() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("Replying to #{} by {}", to.number, to.author),
                Style::new().fg(PRIMARY).bold(),
            ),
            Span::styled(
                if to.private { "  (private)" } else { "" },
                Style::new().fg(Color::Yellow),
            ),
        ]));
        lines.extend(
            to.text
                .lines()
                .take(3)
                .map(|l| Line::styled(format!("  │ {l}"), dim())),
        );
        lines.push(Line::default());
    }
    for field in dialog.fields() {
        let focused = field == dialog.field;
        let name = Span::styled(
            format!("{:<w$}", label(field), w = usize::from(LABEL)),
            if focused {
                Style::new().fg(PRIMARY).bold()
            } else {
                Style::new()
            },
        );
        if let Some((options, index)) = dialog.select(field) {
            let shown = if index == 0 {
                if field == Field::Resolution {
                    "(choose)".to_owned()
                } else {
                    "(unchanged)".to_owned()
                }
            } else {
                options[index - 1].to_owned()
            };
            let value = if focused {
                format!("◀ {shown} ▶")
            } else {
                format!("  {shown}")
            };
            let now = current(dialog, field);
            let mut spans = vec![name, Span::styled(value, focus(focused))];
            if !now.is_empty() {
                spans.push(Span::styled(format!("   now: {now}"), dim()));
            }
            lines.push(Line::from(spans));
        } else if field == Field::Private {
            let mark = if dialog.is_private() { "[x]" } else { "[ ]" };
            lines.push(Line::from(vec![
                name,
                Span::styled(format!("{mark} private comment"), focus(focused)),
            ]));
        } else if field == Field::Comment {
            lines.push(Line::from(name));
            // Wrap here, so that what is drawn and where the cursor moves
            // agree; one column is kept for the cursor at the end of a row.
            dialog
                .comment
                .set_wrap_width(usize::from(width).saturating_sub(3).max(1));
            let shown = if dialog.mode == Mode::Comment {
                COMMENT_LINES_ALONE
            } else {
                COMMENT_LINES
            };
            let rows = dialog.comment.lines(focused);
            let (line, _) = dialog.comment.cursor_line_col();
            let first = line.saturating_sub(shown - 1);
            let row = lines.len();
            for l in rows.into_iter().skip(first).take(shown) {
                let mut spans = vec![Span::raw("  ")];
                spans.extend(l.spans);
                lines.push(Line::from(spans));
            }
            for _ in lines.len() - row..shown {
                lines.push(Line::default());
            }
        } else if let Some(input) = dialog.input(field) {
            let mut spans = vec![name];
            if input.is_empty() && !focused {
                spans.push(Span::styled(placeholder(dialog, field), dim()));
            } else {
                spans.extend(input.spans(focused));
            }
            lines.push(Line::from(spans));
            if let Some(line) = checked(dialog, field) {
                lines.push(line);
            }
        }
    }
    (
        lines,
        "Tab field · p private · Ctrl-S review · Esc draft · Ctrl-X drop",
    )
}

fn focus(focused: bool) -> Style {
    if focused {
        Style::new().fg(PRIMARY)
    } else {
        Style::new()
    }
}

fn placeholder(dialog: &UpdateDialog, field: Field) -> String {
    match field {
        Field::Assignee | Field::QaContact => current(dialog, field)
            .is_empty()
            .then(String::new)
            .unwrap_or_else(|| {
                format!("(unchanged: {})", current(dialog, field))
            }),
        Field::Cc | Field::Needinfo => "(nobody)".to_owned(),
        _ => String::new(),
    }
}

/// What the Bug Tracker said about the emails a field writes, on the line
/// below it: `✓ known`, `✗ not known`, `… checking`, `? not checked`.
fn checked(dialog: &UpdateDialog, field: Field) -> Option<Line<'static>> {
    let mut spans = vec![Span::raw(" ".repeat(usize::from(LABEL)))];
    for email in dialog.written_emails(field) {
        let Some(person) = dialog.person(&email) else {
            continue;
        };
        let (mark, style, text) = match person {
            Person::Checking => ("…", dim(), "checking".to_owned()),
            Person::Checked(EmailStatus::Known) => {
                ("✓", Style::new().fg(PRIMARY), "known".to_owned())
            }
            Person::Checked(EmailStatus::Unknown) => {
                ("✗", Style::new().fg(Color::Red), "not known".to_owned())
            }
            Person::Checked(EmailStatus::Unverified(e)) => (
                "?",
                Style::new().fg(Color::Yellow),
                format!("not checked: {e}"),
            ),
        };
        if spans.len() > 1 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(format!("{mark} {email} {text}"), style));
    }
    (spans.len() > 1).then(|| Line::from(spans))
}

/// The summary of what will be written, and what the emails check says.
fn summary(
    dialog: &UpdateDialog,
    checks: &[b2p_app::EmailCheck],
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::styled(dialog.base.summary.clone(), dim()),
        Line::default(),
        Line::styled(
            "This will be written to the Bug Tracker:",
            Style::new().bold(),
        ),
    ];
    match dialog.build() {
        Ok(update) => {
            lines.extend(
                update
                    .summary(&dialog.base)
                    .into_iter()
                    .map(|l| Line::from(vec![Span::raw("  • "), Span::raw(l)])),
            );
            if let Some(c) = &update.comment {
                lines.push(Line::default());
                lines.extend(
                    c.text
                        .lines()
                        .take(8)
                        .map(|l| Line::styled(format!("    {l}"), dim())),
                );
            }
        }
        Err(e) => lines.push(Line::styled(e, Style::new().fg(Color::Red))),
    }
    if !checks.is_empty() {
        lines.push(Line::default());
        lines.push(Line::styled("People:", Style::new().bold()));
        for (email, status) in checks {
            let (mark, style, text) = match status {
                EmailStatus::Known => ("✓", Style::new().fg(PRIMARY), "known"),
                EmailStatus::Unknown => {
                    ("✗", Style::new().fg(Color::Red), "not known")
                }
                EmailStatus::Unverified(_) => {
                    ("?", Style::new().fg(Color::Yellow), "not checked")
                }
            };
            lines.push(Line::from(vec![
                Span::styled(format!("  {mark} "), style),
                Span::raw(format!("{email}: ")),
                Span::styled(text, style),
            ]));
        }
        for problem in problems(checks) {
            lines.push(Line::styled(problem, Style::new().fg(Color::Red)));
        }
    }
    lines
}

/// The second question before going past a failed check.
fn force(
    dialog: &UpdateDialog,
    reasons: &[String],
    back: &Back,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::styled("FORCE THE WRITE?", Style::new().fg(Color::Red).bold()),
        Line::default(),
        Line::raw("You are about to go past these warnings:"),
    ];
    lines.extend(reasons.iter().map(|r| {
        Line::styled(format!("  • {r}"), Style::new().fg(Color::Red))
    }));
    lines.push(Line::default());
    lines.push(Line::raw("and write on the Bug Tracker:"));
    if let Ok(update) = dialog.build() {
        lines.extend(
            update
                .summary(&dialog.base)
                .into_iter()
                .map(|l| Line::raw(format!("  • {l}"))),
        );
    }
    if matches!(back, Back::Collision(_)) {
        lines.push(Line::default());
        lines.push(Line::raw(
            "Other people's changes stay, but yours are written over theirs \
             where they overlap.",
        ));
    }
    lines
}

/// What changed on the Bug while the Maintainer was editing.
fn collision(c: &b2p_app::Collision) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::styled(
            "The Bug changed while you were editing.",
            Style::new().fg(Color::Yellow).bold(),
        ),
        Line::default(),
    ];
    for comment in &c.new_comments {
        lines.push(Line::from(vec![
            Span::styled(
                format!(
                    "  comment #{} by {}: ",
                    comment.number, comment.author
                ),
                Style::new().bold(),
            ),
            Span::raw(comment.text.lines().next().unwrap_or("").to_owned()),
        ]));
    }
    for a in &c.new_activity {
        lines.push(Line::raw(format!(
            "  {} changed {}: {} → {}",
            a.who,
            a.field,
            if a.old.is_empty() { "(none)" } else { &a.old },
            if a.new.is_empty() { "(none)" } else { &a.new },
        )));
    }
    if c.new_comments.is_empty() && c.new_activity.is_empty() {
        lines.push(Line::raw("  (the Bug Tracker gives no details)"));
    }
    lines
}

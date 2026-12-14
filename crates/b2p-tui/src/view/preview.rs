//! The preview panel: the selected Bug, with its Comments as Threads.

use b2p_app::SearchHit;
use b2p_app::domain::{Bug, Openness, Role, build_threads};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::badge::{priority_style, status_style};
use super::results::role_name;
use super::text::{one_line, sanitize, width as text_width, wrap};
use super::{INFO, PRIMARY, note_header_line, panel, spinner};
use crate::model::{Model, Zone};
use crate::results::{Panel, ResultsState};

/// Width of the label column of the fields.
const LABEL_WIDTH: usize = 10;

/// Shown before the author of a Private Comment.
const PRIVATE_MARKER: &str = "[private] ";

/// The deepest indentation of a Reply; deeper ones stay on that level.
const MAX_INDENT_LEVEL: usize = 5;

pub(super) fn render(
    model: &Model,
    results: &ResultsState,
    frame: &mut Frame,
    area: Rect,
) {
    let block = panel("Preview", results.focus == Panel::Preview);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(hit) = results.selected_hit() else {
        return;
    };

    let (lines, segments) = content(model, hit, usize::from(inner.width));
    // Clamp the scroll to the content and remember the result, so that
    // scrolling up from the end moves at once.
    let hidden = lines.len().saturating_sub(usize::from(inner.height));
    let max_scroll = u16::try_from(hidden).unwrap_or(u16::MAX);
    let scroll = results.preview_scroll.get().min(max_scroll);
    results.preview_scroll.set(scroll);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
    register_segments(model, &segments, inner, scroll, 0, Zone::Preview);
}

/// Every line of the preview, already wrapped to `width` columns, and the
/// parts that can be selected on their own.
fn content(
    model: &Model,
    hit: &SearchHit,
    width: usize,
) -> (Vec<Line<'static>>, Segments) {
    bug_content(model, &hit.bug, &hit.roles, width, false)
}

/// A part of the content that is selected on its own: the range of its lines
/// (start included, end excluded) and its name.
pub(super) type Segments = Vec<(usize, usize, String)>;

/// Make the visible part of each segment selectable. `shift` is the number
/// of lines the caller put before the content.
pub(super) fn register_segments(
    model: &Model,
    segments: &Segments,
    inner: Rect,
    scroll: u16,
    shift: usize,
    zone: Zone,
) {
    let first = usize::from(scroll);
    let last = first + usize::from(inner.height);
    for (start, end, label) in segments {
        let (start, end) = (start + shift, end + shift);
        let (from, to) = (start.max(first), end.min(last));
        if from >= to {
            continue;
        }
        let y = inner.y + u16::try_from(from - first).unwrap_or(0);
        let height = u16::try_from(to - from).unwrap_or(0);
        model.register(Rect::new(inner.x, y, inner.width, height), label, zone);
    }
}

/// The lines describing a Bug, shared by the preview and the details view:
/// its ID and summary, its fields, then its Comments as Threads, or why they
/// are not there. `fallback` is what the search returned; the full Bug,
/// fetched later, replaces it. With `detailed`, the tracker-specific fields
/// and the Activity are added. Also returned are the parts that can be
/// selected on their own: the fields, each Comment, and the Activity.
pub(super) fn bug_content(
    model: &Model,
    fallback: &Bug,
    roles: &[Role],
    width: usize,
    detailed: bool,
) -> (Vec<Line<'static>>, Segments) {
    let mut segments: Segments = Vec::new();
    let id = &fallback.id;
    let bug = model.bugs.get(id).unwrap_or(fallback);

    let mut lines = vec![Line::from(id.to_string()).fg(PRIMARY).bold()];
    for row in wrap(&one_line(&bug.summary), width) {
        lines.push(Line::from(row).bold());
    }
    lines.push(Line::default());
    lines.extend(fields(
        roles,
        bug,
        width,
        detailed,
        model.annotations.get(id),
    ));
    segments.push((0, lines.len(), "Bug fields".to_owned()));
    lines.push(Line::default());

    if model.bugs.contains_key(id) {
        let base = lines.len();
        let (rows, parts) = comments(bug, width);
        lines.extend(rows);
        segments
            .extend(parts.into_iter().map(|(a, b, l)| (a + base, b + base, l)));
        if detailed
            && let Some(ann) = model.annotations.get(id)
            && !ann.notes.is_empty()
        {
            lines.push(Line::default());
            lines.push(
                Line::from("Notes").style(Style::new().fg(PRIMARY).bold()),
            );
            for (i, note) in ann.notes.iter().enumerate() {
                if i > 0 {
                    lines.push(Line::default());
                }
                lines.push(note_header_line(note));
                for text_line in note.text().lines() {
                    lines.push(Line::from(format!("  {text_line}")));
                }
            }
        }
        if detailed {
            lines.push(Line::default());
            let start = lines.len();
            lines.extend(activity(bug, width));
            segments.push((start, lines.len(), "Activity".to_owned()));
        }
    } else if let Some(reason) = model.failed.get(id) {
        let text = format!("Comments unavailable: {}", one_line(reason));
        for row in wrap(&text, width) {
            lines.push(Line::from(row).red());
        }
    } else {
        lines.push(
            Line::from(format!("{} Loading Comments…", spinner(model)))
                .yellow(),
        );
    }
    (lines, segments)
}

/// What a field shows: text to wrap, or a short piece already styled.
///
/// `Spans` start one column early, in the gap after the label, so that a
/// chip's padding does not push its text out of line with the other values.
enum Value {
    Text(String, Style),
    Spans(Vec<Span<'static>>),
}

/// The labelled fields; absent ones are left out. The Status is a chip and
/// the priority is coloured, as in the list.
pub(super) fn fields(
    roles: &[Role],
    bug: &Bug,
    width: usize,
    detailed: bool,
    annotations: Option<&b2p_app::domain::BugAnnotations>,
) -> Vec<Line<'static>> {
    let plain = |text: String| Value::Text(text, Style::new());
    // Labels computed from the Bug Tracker's own field names; they must
    // outlive the rows that borrow them.
    let extra_labels: Vec<String> = if detailed {
        bug.extra.keys().map(|name| extra_label(name)).collect()
    } else {
        Vec::new()
    };
    let mut rows: Vec<(&str, Value)> = Vec::new();

    rows.push(("URL", plain(bug.id.url())));

    let openness = match bug.status.openness() {
        Openness::Open => "open",
        Openness::Closed => "closed",
    };
    let native = bug.status.native();
    let chip = format!(" {} ", one_line(native));
    let chip = match status_style(native) {
        Some(style) => Span::styled(chip, style),
        None => Span::raw(chip),
    };
    let mut status_spans = vec![chip, Span::raw(format!("({openness})"))];
    if bug.stale {
        status_spans.push(Span::styled(
            " [stale]",
            Style::new().fg(Color::Yellow).bold(),
        ));
    }
    rows.push(("Status", Value::Spans(status_spans)));

    if let Some(resolution) = bug.resolution.as_deref() {
        rows.push(("Resolution", plain(one_line(resolution))));
    }
    if let Some(priority) = bug.priority.as_deref() {
        rows.push((
            "Priority",
            Value::Text(one_line(priority), priority_style(priority)),
        ));
    }
    let mut optional = |label, value: Option<&str>| {
        if let Some(value) = value {
            rows.push((label, plain(one_line(value))));
        }
    };
    optional("Severity", bug.severity.as_deref());
    optional("Assignee", bug.assignee.as_deref());
    optional("Reporter", bug.reporter.as_deref());
    if let Some(created) = bug.created {
        let date = created.strftime("%Y-%m-%d").to_string();
        rows.push(("Created", plain(date)));
    }
    if let Some(updated) = bug.updated {
        let date = updated.strftime("%Y-%m-%d").to_string();
        rows.push(("Updated", plain(date)));
    }
    if let Some(deadline) = bug.deadline {
        let date = deadline.to_string();
        rows.push(("Deadline", plain(date)));
    }
    if detailed {
        // The fields only this Bug Tracker has: product, component, ...
        for (label, value) in extra_labels.iter().zip(bug.extra.values()) {
            rows.push((label.as_str(), plain(one_line(value))));
        }
    }
    if !bug.cc.is_empty() {
        let cc: Vec<String> = bug.cc.iter().map(|c| one_line(c)).collect();
        rows.push(("CC", plain(cc.join(", "))));
    }
    if !bug.cves.is_empty() {
        let cves: Vec<String> =
            bug.cves.iter().map(ToString::to_string).collect();
        rows.push(("CVEs", plain(cves.join(", "))));
    }
    for request in &bug.needinfo {
        rows.push((
            "Needinfo",
            plain(format!(
                "{} (asked by {}, {})",
                one_line(&request.requestee),
                one_line(&request.requester),
                request.date.strftime("%Y-%m-%d"),
            )),
        ));
    }
    if !roles.is_empty() {
        let roles: Vec<&str> = roles.iter().map(|r| role_name(*r)).collect();
        rows.push(("Roles", plain(roles.join(", "))));
    }
    if let Some(ann) = annotations {
        if !ann.tags.is_empty() {
            let spans: Vec<Span<'static>> = ann
                .tags
                .iter()
                .map(|t| {
                    Span::styled(
                        format!("#{} ", t.name()),
                        Style::new().fg(PRIMARY).bold(),
                    )
                })
                .collect();
            rows.push(("Tags", Value::Spans(spans)));
        }
        if !ann.package_links.is_empty() {
            let pkgs: Vec<String> = ann
                .package_links
                .iter()
                .map(|l| l.package.as_str().to_owned())
                .collect();
            rows.push(("Packages", plain(pkgs.join(", "))));
        }
        if !detailed && !ann.notes.is_empty() {
            let note_texts: Vec<String> =
                ann.notes.iter().map(|n| one_line(n.text())).collect();
            rows.push(("Note", plain(note_texts.join(" · "))));
        }
    }

    let suggested = b2p_app::domain::suggest_package(&bug.summary);
    let already_linked = annotations.is_some_and(|a| {
        if let Some(ref s) = suggested {
            a.package_links.iter().any(|l| &l.package == s)
        } else {
            false
        }
    });
    if let Some(pkg) = suggested
        && !already_linked
    {
        rows.push(("Suggested", plain(format!("{pkg} (press L to accept)"))));
    }

    let value_width = width.saturating_sub(LABEL_WIDTH + 1).max(1);
    let label_style = Style::new().fg(Color::DarkGray);
    let mut lines = Vec::new();
    for (label, value) in rows {
        let label_span = |text: &str| {
            Span::styled(format!("{text:<LABEL_WIDTH$} "), label_style)
        };
        match value {
            Value::Spans(spans) => {
                // Whole spans only: a chip is never cut in two. The first
                // line starts one column early, in the gap after the label.
                let mut current = vec![Span::styled(
                    format!("{label:<LABEL_WIDTH$}"),
                    label_style,
                )];
                let mut used = 0;
                let mut has_content = false;
                for span in spans {
                    let w = text_width(&span.content);
                    if has_content && used + w > value_width + 1 {
                        lines.push(Line::from(std::mem::replace(
                            &mut current,
                            vec![Span::raw(" ".repeat(LABEL_WIDTH + 1))],
                        )));
                        used = 0;
                    }
                    used += w;
                    has_content = true;
                    current.push(span);
                }
                lines.push(Line::from(current));
            }
            Value::Text(text, style) => {
                for (i, part) in
                    wrap(&text, value_width).into_iter().enumerate()
                {
                    let label = if i == 0 { label } else { "" };
                    lines.push(Line::from(vec![
                        label_span(label),
                        Span::styled(part, style),
                    ]));
                }
            }
        }
    }
    lines
}

/// A tracker-specific field name as a label: capitalised, safe to draw and
/// short enough for the label column.
fn extra_label(name: &str) -> String {
    let name = one_line(name);
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
    first
        .into_iter()
        .chain(chars.map(String::from))
        .take(LABEL_WIDTH)
        .collect()
}

/// The activity entries of a Bug, oldest first.
pub(super) fn activity_lines(bug: &Bug, width: usize) -> Vec<Line<'static>> {
    if bug.activity.is_empty() {
        return vec![Line::from("No change recorded").dim()];
    }
    let mut lines = Vec::new();
    let shown = |value: &str| {
        if value.is_empty() {
            "(none)".to_owned()
        } else {
            one_line(value)
        }
    };

    let pipe_style = Style::new().fg(Color::DarkGray);
    let mut last_header = None;

    for entry in &bug.activity {
        let same_group = last_header.is_some_and(|(w, who)| {
            w == &entry.when && who == entry.who.as_str()
        });

        if !same_group {
            let when_str = entry.when.strftime("%Y-%m-%d %H:%M").to_string();
            let who_str = one_line(&entry.who);
            lines.push(Line::from(vec![
                Span::styled(when_str, Style::new().fg(INFO)),
                Span::styled(" · ", Style::new().fg(Color::DarkGray)),
                Span::styled(who_str, Style::new().fg(PRIMARY).bold()),
            ]));
            last_header = Some((&entry.when, &entry.who));
        }

        let change = format!(
            "{}: {} → {}",
            one_line(&entry.field),
            shown(&entry.old),
            shown(&entry.new)
        );
        for row in wrap(&change, width.saturating_sub(4).max(1)) {
            lines.push(Line::from(vec![
                Span::styled("  | ", pipe_style),
                Span::raw(row),
            ]));
        }
    }
    lines
}

/// The Activity of a Bug, oldest first: when and who, then each change.
fn activity(bug: &Bug, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(format!("Activity ({})", bug.activity.len()))
            .fg(PRIMARY)
            .bold(),
    ];
    if bug.activity.is_empty() {
        lines.push(Line::from("No change recorded").dim());
        return lines;
    }
    lines.push(Line::default());
    lines.extend(activity_lines(bug, width));
    lines
}

/// Format the author and date of a comment header with colors.
fn format_comment_header(
    first: Vec<Span<'static>>,
    lead_width: usize,
    author: String,
    date: String,
    width: usize,
) -> Vec<Line<'static>> {
    let full_width = lead_width + text_width(&author) + 3 + text_width(&date);
    if full_width <= width {
        let mut line = first;
        line.push(Span::styled(author, Style::new().fg(PRIMARY).bold()));
        line.push(Span::styled(" · ", Style::new().fg(Color::DarkGray)));
        line.push(Span::styled(date, Style::new().fg(INFO)));
        return vec![Line::from(line)];
    }

    let room = width.saturating_sub(lead_width).max(1);
    let who = format!("{author} · {date}");
    let pad = " ".repeat(lead_width);
    let mut lines = Vec::new();
    let mut passed_sep = false;

    for (i, piece) in wrap(&who, room).into_iter().enumerate() {
        let mut spans = if i == 0 {
            first.clone()
        } else {
            vec![Span::raw(pad.clone())]
        };

        if let Some((left, right)) = piece.split_once(" · ") {
            if !left.is_empty() {
                spans.push(Span::styled(
                    left.to_owned(),
                    Style::new().fg(PRIMARY).bold(),
                ));
            }
            spans.push(Span::styled(" · ", Style::new().fg(Color::DarkGray)));
            if !right.is_empty() {
                spans.push(Span::styled(
                    right.to_owned(),
                    Style::new().fg(INFO),
                ));
            }
            passed_sep = true;
        } else if piece == "·" {
            spans.push(Span::styled("·", Style::new().fg(Color::DarkGray)));
            passed_sep = true;
        } else if !passed_sep {
            spans.push(Span::styled(piece, Style::new().fg(PRIMARY).bold()));
        } else {
            spans.push(Span::styled(piece, Style::new().fg(INFO)));
        }
        lines.push(Line::from(spans));
    }
    lines
}

/// The Comments grouped as Threads, Replies indented under their target.
///
/// The `[private]` marker comes right after the Comment number, so that no
/// amount of wrapping or clipping can hide it.
pub(super) fn comment_threads(
    bug: &Bug,
    width: usize,
) -> (Vec<Line<'static>>, Segments) {
    let mut parts: Segments = Vec::new();
    let mut lines: Vec<Line<'static>> = Vec::new();
    if bug.comments.is_empty() {
        return (lines, parts);
    }
    for (i, thread) in build_threads(&bug.comments).into_iter().enumerate() {
        if i > 0 {
            lines.push(Line::default());
        }
        for entry in thread.entries() {
            let c = entry.comment;
            let start = lines.len();
            let indent = " ".repeat(2 * entry.depth.min(MAX_INDENT_LEVEL));
            let arrow = if entry.depth > 0 { "↳ " } else { "" };

            let lead = format!("{indent}{arrow}#{} ", c.number);
            let mut lead_width = text_width(&lead);
            let mut first = vec![Span::styled(lead, Style::new().bold())];
            if c.private {
                first.push(Span::styled(
                    PRIVATE_MARKER,
                    Style::new().fg(Color::Yellow).bold(),
                ));
                lead_width += text_width(PRIVATE_MARKER);
            }

            let author = one_line(&c.author);
            let date = c.date.strftime("%Y-%m-%d %H:%M").to_string();
            lines.extend(format_comment_header(
                first, lead_width, author, date, width,
            ));

            let body_indent = format!("{indent}  ");
            let body_width =
                width.saturating_sub(body_indent.chars().count()).max(1);
            for paragraph in sanitize(&c.text).split('\n') {
                let trimmed = paragraph.trim();
                let is_reply = trimmed.to_lowercase().starts_with("(in reply")
                    || trimmed.starts_with('>');
                let style = if is_reply {
                    Style::new().fg(Color::DarkGray)
                } else {
                    Style::new()
                };
                for row in wrap(paragraph, body_width) {
                    lines.push(Line::from(vec![
                        Span::raw(body_indent.clone()),
                        Span::styled(row, style),
                    ]));
                }
            }
            parts.push((start, lines.len(), format!("Comment #{}", c.number)));
        }
    }
    (lines, parts)
}

fn comments(bug: &Bug, width: usize) -> (Vec<Line<'static>>, Segments) {
    let mut lines = vec![
        Line::from(format!("Comments ({})", bug.comments.len()))
            .fg(PRIMARY)
            .bold(),
    ];
    let (tlines, parts) = comment_threads(bug, width);
    if !tlines.is_empty() {
        lines.push(Line::default());
        let shift = lines.len();
        lines.extend(tlines);
        let shifted = parts
            .into_iter()
            .map(|(s, e, l)| (s + shift, e + shift, l))
            .collect();
        (lines, shifted)
    } else {
        (lines, parts)
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::domain::{Bug, BugId, Comment, Openness, Status};
    use jiff::Timestamp;
    use jiff::civil::Date;

    use super::*;

    fn bug_with(comments: Vec<Comment>) -> Bug {
        let mut bug = Bug::new(
            BugId::Bugzilla(1),
            "s",
            Status::new("NEW", Openness::Open),
        );
        bug.comments = comments;
        bug
    }

    fn comment(n: u32, private: bool, reply: Option<u32>) -> Comment {
        Comment {
            number: n,
            author: "a-very-long-author-name@some-long-domain.example.org"
                .into(),
            date: jiff::Timestamp::UNIX_EPOCH,
            text: "text".into(),
            private,
            replies_to: reply,
        }
    }

    fn plain(lines: &[Line<'_>]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_private_marker_survives_any_width() {
        let bug =
            bug_with(vec![comment(0, false, None), comment(1, true, Some(0))]);
        for width in [12, 20, 30, 52, 80] {
            let rows = plain(&comments(&bug, width).0);
            let marked: Vec<&String> =
                rows.iter().filter(|r| r.contains("[private]")).collect();
            assert_eq!(marked.len(), 1, "width {width}: {rows:?}");
            assert!(marked[0].contains("#1"), "width {width}");
            // From a realistic width on, no row is wider than the panel.
            if width >= 24 {
                assert!(rows.iter().all(|r| text_width(r) <= width), "{width}");
            }
        }
    }

    #[test]
    fn a_public_comment_is_never_marked() {
        let bug = bug_with(vec![comment(0, false, None)]);
        assert!(
            !plain(&comments(&bug, 60).0)
                .join("\n")
                .contains("[private]")
        );
    }

    #[test]
    fn replies_are_indented_by_depth_and_capped() {
        let mut list = vec![comment(0, false, None)];
        for n in 1..=9 {
            list.push(comment(n, false, Some(n - 1)));
        }
        let rows = plain(&comments(&bug_with(list), 200).0);
        let header = |n: u32| {
            rows.iter()
                .find(|r| r.contains(&format!("#{n} ")))
                .unwrap()
                .clone()
        };
        let lead = |r: &str| r.chars().take_while(|c| *c == ' ').count();
        assert_eq!(lead(&header(0)), 0);
        assert_eq!(lead(&header(1)), 2);
        assert_eq!(lead(&header(2)), 4);
        // Deeper than the cap stay on the last level.
        assert_eq!(lead(&header(6)), 2 * MAX_INDENT_LEVEL);
        assert_eq!(lead(&header(9)), 2 * MAX_INDENT_LEVEL);
    }

    #[test]
    fn the_status_wraps_between_its_pieces_and_is_never_clipped() {
        let bug = bug_with(Vec::new());
        let hit = SearchHit {
            bug: bug.clone(),
            roles: Vec::new(),
        };
        for width in [14, 20, 24, 40] {
            let rows = plain(&fields(&hit.roles, &bug, width, false, None));
            let start = rows.iter().position(|r| r.contains("Status")).unwrap();
            let status: Vec<&String> =
                rows.iter().skip(start).take(2).collect();
            let joined = status.iter().map(|r| r.trim()).collect::<Vec<_>>();
            let text = joined.join(" ");
            assert!(text.contains("NEW"), "width {width}: {rows:?}");
            assert!(text.contains("(open)"), "width {width}: {rows:?}");
        }
    }

    #[test]
    fn url_is_shown_in_preview_and_details() {
        let bug = bug_with(Vec::new());
        for detailed in [false, true] {
            let rows = plain(&fields(&[], &bug, 80, detailed, None));
            let has_url = rows
                .iter()
                .any(|r| r.contains("URL") && r.contains(&bug.id.url()));
            assert!(has_url, "detailed {detailed}: {rows:?}");
        }
    }

    #[test]
    fn deadline_is_shown_in_preview_and_details_when_present() {
        let mut bug = bug_with(Vec::new());
        bug.deadline = Some(Date::constant(2024, 6, 30));

        for detailed in [false, true] {
            let rows = plain(&fields(&[], &bug, 80, detailed, None));
            let has_deadline = rows
                .iter()
                .any(|r| r.contains("Deadline") && r.contains("2024-06-30"));
            assert!(has_deadline, "detailed {detailed}: {rows:?}");
        }
    }

    #[test]
    fn deadline_is_omitted_when_absent() {
        let bug = bug_with(Vec::new());
        for detailed in [false, true] {
            let rows = plain(&fields(&[], &bug, 80, detailed, None));
            assert!(!rows.iter().any(|r| r.contains("Deadline")));
        }
    }

    #[test]
    fn stale_bug_shows_stale_marker() {
        let mut bug = bug_with(Vec::new());
        bug.stale = true;
        for detailed in [false, true] {
            let rows = plain(&fields(&[], &bug, 80, detailed, None));
            assert!(
                rows.iter().any(|r| r.contains("[stale]")),
                "detailed {detailed}: {rows:?}"
            );
        }
    }

    #[test]
    fn annotations_are_rendered_in_preview_and_details() {
        use b2p_app::domain::{BugAnnotations, Package, PackageLink, Tag};
        let bug = bug_with(Vec::new());
        let ann = BugAnnotations {
            tags: vec![Tag::new(bug.id.clone(), "cve").unwrap()],
            notes: Vec::new(),
            package_links: vec![PackageLink {
                bug_id: bug.id.clone(),
                package: "curl".parse::<Package>().unwrap(),
                created: Timestamp::UNIX_EPOCH,
            }],
        };

        for detailed in [false, true] {
            let rows = plain(&fields(&[], &bug, 80, detailed, Some(&ann)));
            assert!(
                rows.iter()
                    .any(|r| r.contains("Tags") && r.contains("#cve"))
            );
            assert!(
                rows.iter()
                    .any(|r| r.contains("Packages") && r.contains("curl"))
            );
        }
    }

    #[test]
    fn activity_renders_with_cyan_dates_primary_authors_and_pipes() {
        use b2p_app::domain::ActivityEntry;
        let mut bug = bug_with(Vec::new());
        let ts = Timestamp::UNIX_EPOCH;
        bug.activity = vec![
            ActivityEntry {
                who: "alice@example.com".into(),
                when: ts,
                field: "status".into(),
                old: "NEW".into(),
                new: "IN_PROGRESS".into(),
            },
            ActivityEntry {
                who: "alice@example.com".into(),
                when: ts,
                field: "priority".into(),
                old: "P3".into(),
                new: "P2".into(),
            },
        ];
        let lines = activity(&bug, 80);
        let header = &lines[2];
        assert_eq!(header.spans[0].style.fg, Some(INFO));
        assert_eq!(header.spans[2].style.fg, Some(PRIMARY));

        let change1 = lines[3].to_string();
        let change2 = lines[4].to_string();
        assert!(change1.starts_with("  | status: NEW → IN_PROGRESS"));
        assert!(change2.starts_with("  | priority: P3 → P2"));
    }

    #[test]
    fn comments_render_replies_in_gray_and_author_in_primary() {
        let mut c = comment(1, false, Some(0));
        c.author = "alice@example.com".into();
        c.text = concat!(
            "(In reply to bob from comment #0)\n",
            "> quote\n",
            "actual response",
        )
        .into();
        let bug = bug_with(vec![c]);
        let lines = comments(&bug, 80).0;

        let header = &lines[2];
        let author_span = header
            .spans
            .iter()
            .find(|s| s.content == "alice@example.com")
            .unwrap();
        assert_eq!(author_span.style.fg, Some(PRIMARY));
        let date_span = header
            .spans
            .iter()
            .find(|s| s.content == "1970-01-01 00:00")
            .unwrap();
        assert_eq!(date_span.style.fg, Some(INFO));

        let reply_hdr = &lines[3];
        assert!(
            reply_hdr
                .to_string()
                .contains("(In reply to bob from comment #0)")
        );
        assert_eq!(reply_hdr.spans[1].style.fg, Some(Color::DarkGray));

        let quote_line = &lines[4];
        assert!(quote_line.to_string().contains("> quote"));
        assert_eq!(quote_line.spans[1].style.fg, Some(Color::DarkGray));

        let resp_line = &lines[5];
        assert!(resp_line.to_string().contains("actual response"));
        assert_eq!(resp_line.spans[1].style.fg, None);
    }
}

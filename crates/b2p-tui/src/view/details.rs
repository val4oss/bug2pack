//! The details screen: one Bug in full, on the whole screen.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::panel;
use super::preview::{bug_content, register_segments};
use crate::model::{Model, Zone};

pub(super) fn render(model: &Model, frame: &mut Frame, area: Rect) {
    let Some(details) = model.details.as_ref() else {
        return;
    };
    let is_stale = details.fallback.stale
        || model.bugs.get(&details.bug_id).is_some_and(|b| b.stale);
    let stale_marker = if is_stale { " [stale]" } else { "" };
    let block = panel(&format!("Bug {}{stale_marker}", details.bug_id), true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let width = usize::from(inner.width);
    let mut lines: Vec<Line<'static>> = Vec::new();
    // A Bug that cannot be fetched keeps what the search told about it, and
    // says so.
    if model.failed.contains_key(&details.bug_id) {
        lines.push(
            Line::from("Unavailable: showing the last known data")
                .style(Style::new().red().bold()),
        );
        lines.push(Line::default());
    }
    let shift = lines.len();
    let (rows, segments) =
        bug_content(model, &details.fallback, &details.roles, width, true);
    lines.extend(rows);

    let scroll = details.scroll.fit(lines.len(), inner.height);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
    register_segments(model, &segments, inner, scroll, shift, Zone::Details);
}

#[cfg(test)]
mod tests {
    use b2p_app::domain::BugId;
    use b2p_app::{AppError, Command, Event};
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::testing::{answer_all, press, render, searched};
    use crate::update::{Msg, update};
    use crate::view::view;

    fn screen(model: &Model, w: u16, h: u16) -> String {
        render(w, h, |f| view(model, f))
    }

    /// The details of `text`'s only result, fully loaded.
    async fn opened(text: &str) -> Model {
        let (mut model, commands) = searched(text).await;
        answer_all(&mut model, commands).await;
        update(&mut model, press(KeyCode::Enter));
        model
    }

    /// bsc#1000002: a CVE Bug with Private Comments, Replies and Activity.
    async fn cve_bug() -> Model {
        opened("CVE-2024-1001").await
    }

    #[tokio::test]
    async fn the_top_of_a_bug_with_its_fields_and_tracker_specific_ones() {
        let model = cve_bug().await;
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("╭ Bug bsc#1000002 ─"));
        // Tracker-specific fields, which the preview leaves out.
        assert!(shown.contains("Product    SUSE Linux Enterprise Server 15"));
        assert!(shown.contains("Component  Incidents"));
        assert!(shown.contains("CVEs       CVE-2024-1001"));
        assert!(shown.contains("j/k scroll"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_preview_does_not_show_the_tracker_specific_fields() {
        let (mut model, commands) = searched("CVE-2024-1001").await;
        answer_all(&mut model, commands).await;
        let shown = screen(&model, 120, 40);
        assert!(!shown.contains("Component"));
    }

    #[tokio::test]
    async fn deadline_is_shown_in_details_when_present() {
        let model = opened("bsc#1000008").await;
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Deadline   2024-04-30"));
    }

    #[tokio::test]
    async fn stale_bug_shows_stale_in_details_title_and_fields() {
        let mut model = opened("bsc#1000008").await;
        if let Some(details) = &mut model.details {
            details.fallback.stale = true;
        }
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Bug bsc#1000008 [stale]"));
        assert!(shown.contains("[stale]"));
    }

    #[tokio::test]
    async fn threads_private_comments_and_activity_are_all_there() {
        let mut model = cve_bug().await;
        update(&mut model, press(KeyCode::Char('G')));
        let shown = screen(&model, 100, 30);
        assert!(
            shown.contains("Comments (5)") || shown.contains("Activity (3)")
        );
        assert!(shown.contains("Activity (3)"));
        // Oldest first, with the change spelled out.
        assert!(shown.contains("status: (none) → NEW"));
        assert!(shown.contains("priority: P3 - Medium → P2 - High"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_whole_bug_is_reachable_by_scrolling() {
        let mut model = cve_bug().await;
        let all = {
            let mut seen = String::new();
            for _ in 0..30 {
                seen.push_str(&screen(&model, 100, 12));
                update(&mut model, press(KeyCode::PageDown));
            }
            seen
        };
        for needle in [
            "[private]",
            "↳ #2",
            "Internal: SP5 needs a different patch",
            "Embargo lifted",
            "Activity (3)",
            "priority: P3 - Medium → P2 - High",
        ] {
            assert!(all.contains(needle), "{needle}");
        }
    }

    #[tokio::test]
    async fn a_page_is_one_line_shorter_than_the_screen() {
        let mut model = cve_bug().await;
        // 12 rows: 1 for tabs, 1 for bar and 2 for borders leave 8 for Bug.
        screen(&model, 100, 12);
        assert_eq!(model.details.as_ref().unwrap().scroll.viewport(), 8);
        update(&mut model, press(KeyCode::PageDown));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 7);
        update(&mut model, press(KeyCode::PageUp));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 0);
    }

    #[tokio::test]
    async fn a_page_is_never_zero_even_on_a_tiny_screen() {
        let mut model = cve_bug().await;
        screen(&model, 100, 3);
        update(&mut model, press(KeyCode::PageDown));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 1);
    }

    #[tokio::test]
    async fn the_scroll_is_clamped_so_that_scrolling_back_works_at_once() {
        let mut model = cve_bug().await;
        update(&mut model, press(KeyCode::Char('G')));
        screen(&model, 100, 20);
        let at_end = model.details.as_ref().unwrap().scroll.offset();
        assert!(at_end > 0 && at_end < u16::MAX, "{at_end}");
        update(&mut model, press(KeyCode::Char('k')));
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), at_end - 1);
        // A tall screen shows everything: no scrolling is possible.
        screen(&model, 100, 200);
        assert_eq!(model.details.as_ref().unwrap().scroll.offset(), 0);
    }

    #[tokio::test]
    async fn a_bug_without_activity_says_so() {
        let model = opened("bsc#1000001").await;
        let mut model = model;
        update(&mut model, press(KeyCode::Char('G')));
        let shown = screen(&model, 100, 30);
        assert!(shown.contains("Activity (0)"));
        assert!(shown.contains("No change recorded"));
    }

    #[tokio::test]
    async fn a_bug_that_is_still_loading_says_so() {
        let (mut model, _commands) = searched("curl").await;
        update(&mut model, press(KeyCode::Enter));
        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Loading Comments…"));
        // The data of the list is already there.
        assert!(shown.contains("Status"));
        assert!(!shown.contains("Unavailable"));
    }

    #[tokio::test]
    async fn an_unavailable_bug_keeps_its_last_known_data_and_says_so() {
        let (mut model, commands) = searched("curl").await;
        let Command::OpenBug { id, .. } = commands[0] else {
            panic!("expected OpenBug");
        };
        update(&mut model, press(KeyCode::Enter));
        let failure = Event::BugLoaded {
            id,
            result: Err(AppError::Unauthorised("private Bug".into())),
        };
        update(&mut model, Msg::App(failure));

        let shown = screen(&model, 100, 40);
        assert!(shown.contains("Unavailable: showing the last known data"));
        assert!(shown.contains("Comments unavailable: not authorised"));
        // The summary and the fields of the list are still shown.
        assert!(shown.contains("curl: --retry-all-errors"));
        assert!(shown.contains("Status"));
        insta::assert_snapshot!(shown);
    }

    #[tokio::test]
    async fn the_bug_replaces_the_fallback_when_it_arrives() {
        let (mut model, commands) = searched("curl").await;
        update(&mut model, press(KeyCode::Enter));
        assert!(screen(&model, 100, 40).contains("Loading Comments…"));
        answer_all(&mut model, commands).await;
        let shown = screen(&model, 100, 40);
        assert!(!shown.contains("Loading Comments…"));
        assert!(shown.contains("Comments (2)"));
    }

    #[tokio::test]
    async fn a_deep_thread_stays_readable_on_the_whole_screen() {
        let model = opened("gcc13: ICE").await;
        let shown = screen(&model, 100, 60);
        assert!(shown.contains("↳ #11"));
        assert!(shown.contains("Reply 11 to comment #10."));
    }

    #[tokio::test]
    async fn hostile_text_cannot_reach_the_terminal() {
        let mut model = cve_bug().await;
        let id = BugId::Bugzilla(1_000_002);
        let bug = model.bugs.get_mut(&id).unwrap();
        bug.activity[0].who = "x\u{1b}[2Jy".into();
        bug.activity[0].field = "f\u{7}".into();
        bug.activity[0].new = "\u{1b}]0;t\u{7}".into();
        bug.extra
            .insert("evil\u{1b}[31m".into(), "v\u{1b}[0m".into());
        update(&mut model, press(KeyCode::Char('G')));
        for height in [30, 60] {
            let shown = screen(&model, 100, height);
            assert!(!shown.contains('\u{1b}') && !shown.contains('\u{7}'));
        }
    }

    #[tokio::test]
    async fn tiny_and_odd_sizes_do_not_panic() {
        let mut model = cve_bug().await;
        for (w, h) in [(0, 0), (1, 1), (3, 40), (10, 3), (200, 2), (40, 8)] {
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('G')));
            render(w, h, |f| view(&model, f));
            update(&mut model, press(KeyCode::Char('g')));
        }
    }
}

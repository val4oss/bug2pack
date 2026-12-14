//! Acceptance tests of Slice 1: the "Done when" list of `docs/PLAN.md`, played
//! as a Maintainer would, on the fake data.
//!
//! - searching a Bug ID opens it; an email lists Bugs with Roles; keywords
//!   list the matching Bugs; Filter, sort and Split by work;
//! - each view, its empty states and its error states have a snapshot.
//!
//! The "no panic on any key in any view" part is in `update.rs`, with the
//! random key sequences.

use b2p_app::AppError;
use b2p_app::domain::{
    Role, RoleFilter, SavedSearch, SearchQuery, StatusFilter,
};
use b2p_fake::FakeBugTracker;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::Settings;
use crate::model::{Model, Screen, SearchFocus};
use crate::testing::{
    check_invariants, drive, drive_with, press, render, test_app_with, typing,
};
use crate::update::{Msg, update};
use crate::view::view;

fn screen(model: &Model, w: u16, h: u16) -> String {
    render(w, h, |f| view(model, f))
}

fn enter() -> Msg {
    press(KeyCode::Enter)
}

fn ctrl_enter() -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL))
}

fn esc() -> Msg {
    press(KeyCode::Esc)
}

fn ctrl_char(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

fn alt_char(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT))
}

/// The text of the bottom row of a screen.
fn bar(model: &Model) -> String {
    let shown = screen(model, 100, 24);
    let last = shown.lines().last().unwrap_or_default();
    last.trim_matches('"').trim_end().to_owned()
}

/// A model after searching for `text`.
async fn searched(text: &str) -> Model {
    let mut model = Model::new();
    drive(&mut model, typing(text).into_iter().chain([enter()])).await;
    check_invariants(&model);
    model
}

fn result_summaries(model: &Model) -> Vec<String> {
    let results = model.results.as_ref().expect("a results screen");
    results.rows().map(|hit| hit.bug.summary.clone()).collect()
}

fn result_ids(model: &Model) -> Vec<String> {
    let results = model.results.as_ref().expect("a results screen");
    results.rows().map(|hit| hit.bug.id.to_string()).collect()
}

// --- the Done when list ----------------------------------------------------

#[tokio::test]
async fn searching_a_bug_id_opens_it() {
    for input in ["bsc#1000001", "boo#1000001", "bnc#1000001", "1000001"] {
        let model = searched(input).await;
        assert_eq!(model.screen(), Screen::Details, "{input}");
        let shown = screen(&model, 100, 30);
        assert!(shown.contains("Bug bsc#1000001"), "{input}");
        assert!(shown.contains("curl: crash on HTTP/2 upgrade"), "{input}");
    }
}

#[tokio::test]
async fn deadline_is_shown_in_details_and_preview() {
    let model = searched("bsc#1000008").await;
    assert_eq!(model.screen(), Screen::Details);
    let details_screen = screen(&model, 100, 30);
    assert!(details_screen.contains("Deadline   2024-04-30"));

    let mut model = searched("alice@example.com").await;
    assert_eq!(model.screen(), Screen::Results);
    while model
        .results
        .as_ref()
        .and_then(|r| r.selected_hit())
        .map(|h| h.bug.id.to_string())
        != Some("bsc#1000008".into())
    {
        drive(&mut model, [press(KeyCode::Char('j'))]).await;
    }
    let preview_screen = screen(&model, 120, 30);
    assert!(preview_screen.contains("Deadline   2024-04-30"));
}

#[tokio::test]
async fn refresh_key_triggers_fresh_fetch() {
    let mut model = searched("curl").await;
    assert_eq!(model.screen(), Screen::Results);
    let commands = update(&mut model, press(KeyCode::Char('r')));
    assert!(
        commands.iter().any(|c| match c {
            b2p_app::Command::Search { bypass_cache, .. } => *bypass_cache,
            _ => false,
        }),
        "r key on results should trigger search_fresh"
    );

    let mut model = searched("bsc#1000001").await;
    assert_eq!(model.screen(), Screen::Details);
    // On the details `r` replies; F5 re-fetches.
    let commands = update(&mut model, press(KeyCode::F(5)));
    assert!(
        commands.iter().any(|c| match c {
            b2p_app::Command::OpenBug { bypass_cache, .. } => *bypass_cache,
            _ => false,
        }),
        "F5 on details should trigger open_bug_fresh"
    );
}

#[tokio::test]
async fn saved_searches_run_and_filter_roles() {
    let settings = Settings {
        mock: true,
        anonymous: false,
        saved_searches: vec![
            SavedSearch::new(
                "Assigned to me",
                SearchQuery::Role {
                    role: Role::Assignee,
                    email: "alice@example.com".into(),
                    status: None,
                },
            ),
            SavedSearch::new(
                "Needinfo on me",
                SearchQuery::Role {
                    role: Role::Needinfo,
                    email: "alice@example.com".into(),
                    status: None,
                },
            ),
        ],
        search_default_role: None,
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Saved);
    assert_eq!(model.search.saved_selected, 0);

    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(results.rows().all(|h| h.roles.contains(&Role::Assignee)));
}

#[tokio::test]
async fn saved_searches_filter_by_role_and_status() {
    let settings = Settings {
        mock: true,
        anonymous: false,
        saved_searches: vec![SavedSearch::new(
            "Open Assignee",
            SearchQuery::Role {
                role: Role::Assignee,
                email: "alice@example.com".into(),
                status: Some(StatusFilter::Open),
            },
        )],
        search_default_role: None,
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Saved);

    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(!results.rows().collect::<Vec<_>>().is_empty());
    assert!(
        results.rows().all(
            |h| h.roles.contains(&Role::Assignee) && h.bug.status.is_open()
        )
    );

    // Refresh should preserve the status filter
    drive(&mut model, [press(KeyCode::Char('r'))]).await;
    let results = model.results.as_ref().expect("results after refresh");
    assert!(
        results.rows().all(
            |h| h.roles.contains(&Role::Assignee) && h.bug.status.is_open()
        )
    );
}

#[tokio::test]
async fn recent_searches_run_from_panel() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);

    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(model.search.recent, vec!["curl"]);

    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Recent);

    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);
    assert!(screen(&model, 120, 30).contains("Bugs (4)"));
}

#[tokio::test]
async fn recent_searches_distinguish_by_role_and_status() {
    let mut model = Model::new();

    // 1. Search alice with default filters (All, All).
    drive(
        &mut model,
        typing("alice@example.com").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);

    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(model.search.recent, vec!["alice@example.com"]);

    // 2. Search alice with Role: Assignee, Status: Open.
    drive(
        &mut model,
        [
            press(KeyCode::Down),  // to Status
            press(KeyCode::Right), // select Open
            press(KeyCode::Down),  // to Role
            press(KeyCode::Right), // select Assignee
            enter(),
        ],
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);

    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);

    // Verify TWO distinct entries are stored in recent searches.
    assert_eq!(
        model.search.recent,
        vec!["alice@example.com (open, assignee)", "alice@example.com"]
    );

    // 3. Replay the first recent search (open, assignee) from the panel.
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Recent);
    assert_eq!(model.search.recent_selected, 0);

    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(
        results.rows().all(
            |h| h.roles.contains(&Role::Assignee) && h.bug.status.is_open()
        )
    );

    // 4. Return and replay the second recent search (All, All).
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);
    drive(
        &mut model,
        [press(KeyCode::Tab), press(KeyCode::Down), enter()],
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert_eq!(results.rows().count(), 15);
}

#[tokio::test]
async fn tab_and_backtab_navigate_between_panels() {
    let settings = Settings {
        mock: true,
        anonymous: false,
        saved_searches: vec![SavedSearch::new(
            "Assigned to me",
            SearchQuery::Role {
                role: Role::Assignee,
                email: "alice@example.com".into(),
                status: None,
            },
        )],
        search_default_role: None,
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    model.search.recent = vec!["curl".into()];

    assert_eq!(model.search.focus, SearchFocus::Input);

    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Saved);

    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Recent);

    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Input);

    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Recent);

    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Saved);

    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(model.search.focus, SearchFocus::Input);
}

#[tokio::test]
async fn an_email_lists_bugs_with_the_matched_roles() {
    let model = searched("alice@example.com").await;
    assert_eq!(model.screen(), Screen::Results);
    let shown = screen(&model, 120, 30);
    assert!(shown.contains("Bugs (15)"));
    assert!(shown.contains("Role"), "the Role column is missing");
    assert!(shown.contains("assignee") && shown.contains("reporter"));
    // One Bug where the person has every Role.
    assert!(shown.contains("assignee+3"));
    // Every listed Bug has at least one Role.
    let results = model.results.as_ref().unwrap();
    assert!(results.rows().all(|hit| !hit.roles.is_empty()));
}

#[tokio::test]
async fn keywords_list_the_matching_bugs() {
    let model = searched("curl").await;
    assert_eq!(model.screen(), Screen::Results);
    assert!(screen(&model, 120, 30).contains("Bugs (4)"));
    let summaries = result_summaries(&model);
    assert_eq!(summaries.len(), 4);
    assert!(summaries.iter().all(|s| s.to_lowercase().contains("curl")));
    // No Role column: nobody was searched for.
    assert!(!model.results.as_ref().unwrap().show_roles);
}

#[tokio::test]
async fn email_search_filters_by_selected_role() {
    let mut model = Model::new();
    drive(
        &mut model,
        typing("alice@example.com")
            .into_iter()
            .chain([press(KeyCode::Down)]) // to Status
            .chain([press(KeyCode::Down)]) // to Role
            .chain([press(KeyCode::Right)]) // select Assignee
            .chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(results.rows().all(|h| h.roles.contains(&Role::Assignee)));
}

#[tokio::test]
async fn search_filters_by_status_open_and_closed() {
    let mut model = Model::new();
    // Search curl with status Open.
    drive(
        &mut model,
        typing("curl")
            .into_iter()
            .chain([press(KeyCode::Down)])
            .chain([press(KeyCode::Right)])
            .chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(results.rows().all(|h| h.bug.status.is_open()));

    // Go back and search with status Closed.
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);
    drive(
        &mut model,
        [press(KeyCode::Down), press(KeyCode::Right), enter()],
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(results.rows().all(|h| !h.bug.status.is_open()));
}

#[tokio::test]
async fn role_and_status_navigation_and_hotkeys() {
    let mut model = Model::new();
    drive(&mut model, typing("user@example.com")).await;
    assert_eq!(model.search.focus, SearchFocus::Input);

    drive(&mut model, [press(KeyCode::Down)]).await;
    assert_eq!(model.search.focus, SearchFocus::Status);

    drive(&mut model, [press(KeyCode::Down)]).await;
    assert_eq!(model.search.focus, SearchFocus::Role);

    drive(&mut model, [press(KeyCode::Up)]).await;
    assert_eq!(model.search.focus, SearchFocus::Status);

    drive(&mut model, [press(KeyCode::Up)]).await;
    assert_eq!(model.search.focus, SearchFocus::Input);

    assert_eq!(model.search.role_filter, RoleFilter::All);
    drive(&mut model, [ctrl_char('r')]).await;
    assert_eq!(model.search.role_filter, RoleFilter::Role(Role::Assignee));

    assert_eq!(model.search.status_filter, StatusFilter::All);
    drive(&mut model, [ctrl_char('s')]).await;
    assert_eq!(model.search.status_filter, StatusFilter::Open);
}

#[tokio::test]
async fn search_default_role_config_sets_default_role() {
    let settings = Settings {
        mock: true,
        anonymous: false,
        saved_searches: Vec::new(),
        search_default_role: Some(Role::Assignee),
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    assert_eq!(model.search.role_filter, RoleFilter::Role(Role::Assignee));

    drive(
        &mut model,
        typing("alice@example.com").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Results);
    let results = model.results.as_ref().expect("results");
    assert!(results.rows().all(|h| h.roles.contains(&Role::Assignee)));
}

#[tokio::test]
async fn filter_narrows_the_listed_bugs_and_esc_brings_them_back() {
    let mut model = searched("alice@example.com").await;
    drive(&mut model, [press(KeyCode::Char('/'))]).await;
    drive(&mut model, typing("curl")).await;
    check_invariants(&model);
    let narrowed = result_summaries(&model);
    assert_eq!(narrowed.len(), 4);
    assert!(narrowed.iter().all(|s| s.to_lowercase().contains("curl")));
    assert!(screen(&model, 120, 30).contains("Bugs (4 of 15)"));

    drive(&mut model, [enter(), esc()]).await;
    assert!(screen(&model, 120, 30).contains("Bugs (15)"));
    check_invariants(&model);
}

#[tokio::test]
async fn sort_orders_the_list_and_shows_the_arrow() {
    let mut model = searched("alice@example.com").await;
    let by_date = result_ids(&model);
    assert!(screen(&model, 130, 30).contains("Updated ▼"));

    // The next column is the Bug ID; the list is then in ID order.
    drive(&mut model, [press(KeyCode::Char('s'))]).await;
    let by_id = result_ids(&model);
    let mut expected = by_id.clone();
    expected.sort();
    expected.reverse();
    assert_eq!(by_id, expected, "descending by ID");
    assert_ne!(by_id, by_date);
    assert!(screen(&model, 130, 30).contains("Bug ▼"));

    // S reverses it.
    let shift_s = ratatui::crossterm::event::KeyEvent::new(
        KeyCode::Char('S'),
        ratatui::crossterm::event::KeyModifiers::SHIFT,
    );
    drive(&mut model, [Msg::Key(shift_s)]).await;
    let ascending = result_ids(&model);
    assert_eq!(ascending, expected.into_iter().rev().collect::<Vec<_>>());
    assert!(screen(&model, 130, 30).contains("Bug ▲"));
    check_invariants(&model);
}

#[tokio::test]
async fn split_by_groups_the_list_and_capital_b_ungroups_it() {
    let mut model = searched("alice@example.com").await;
    drive(&mut model, [press(KeyCode::Char('b'))]).await;
    let shown = screen(&model, 120, 36);
    assert!(shown.contains("Bugs (15) · by Status"));
    for group in ["IN_PROGRESS (4)", "NEEDINFO (2)", "NEW (4)", "RESOLVED (4)"]
    {
        assert!(shown.contains(&format!("── {group}")), "{group}");
    }
    check_invariants(&model);

    drive(&mut model, [press(KeyCode::Char('B'))]).await;
    let shown = screen(&model, 120, 36);
    // The panel borders are drawn with `──`; a heading is `── NAME (n)`.
    assert!(!shown.contains("· by"));
    assert!(!shown.contains("── NEW") && !shown.contains("── RESOLVED"));
    check_invariants(&model);
}

// --- a whole session -------------------------------------------------------

#[tokio::test]
async fn a_whole_session_from_search_to_quit() {
    let mut model = Model::new();
    let steps: Vec<(&str, Vec<Msg>)> = vec![
        ("search an email", {
            let mut keys = typing("alice@example.com");
            keys.push(enter());
            keys
        }),
        ("filter", {
            let mut keys = vec![press(KeyCode::Char('/'))];
            keys.extend(typing("zyp"));
            keys.push(enter());
            keys
        }),
        ("split", vec![press(KeyCode::Char('b'))]),
        ("sort", vec![press(KeyCode::Char('s'))]),
        ("switch panel", vec![press(KeyCode::Tab)]),
        ("scroll the preview", vec![press(KeyCode::Char('j'))]),
        ("hide the preview", vec![press(KeyCode::Char('p'))]),
        ("open the Bug", vec![enter()]),
        ("page down", vec![press(KeyCode::PageDown)]),
        ("help", vec![press(KeyCode::F(1))]),
        ("close the help", vec![esc()]),
        ("back to the list", vec![esc()]),
        ("remove the filter", vec![esc()]),
        ("back to the search", vec![esc()]),
    ];
    for (name, msgs) in steps {
        drive(&mut model, msgs).await;
        check_invariants(&model);
        // Every step leaves a screen that can be drawn at any size.
        for (w, h) in [(120, 36), (80, 24), (40, 12)] {
            screen(&model, w, h);
        }
        assert!(!model.should_quit, "quit too early at: {name}");
    }
    assert_eq!(model.screen(), Screen::Search);
    // The search text is still there to edit.
    assert_eq!(model.search.input.text(), "alice@example.com");
    drive(&mut model, [esc()]).await;
    assert!(model.should_quit);
}

// --- error states ----------------------------------------------------------

#[tokio::test]
async fn a_bug_that_does_not_exist_is_an_error_in_the_bar() {
    let model = searched("bsc#1000098").await;
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(bar_text(&model), "Error: bsc#1000098 not found");
    insta::assert_snapshot!(screen(&model, 80, 24));
}

#[tokio::test]
async fn an_unknown_email_is_an_error_in_the_bar() {
    let mut model = searched("ghost@nowhere.example").await;
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(bar_text(&model), "Error: ghost@nowhere.example not found");
    assert_eq!(model.search.input.text(), "ghost@nowhere.example");
    assert!(model.search.recent.is_empty());
    let shown = screen(&model, 80, 24);
    assert!(shown.contains("Email address not known"));

    // After the duration, the inline error expires and reverts to what was
    // before.
    model.search.inline_error = Some((
        "Email address not known".to_owned(),
        tokio::time::Instant::now() - std::time::Duration::from_millis(1),
    ));
    update(&mut model, Msg::Tick);
    let reverted = screen(&model, 80, 24);
    assert!(reverted.contains("Email: Bugs where this person is involved"));
    assert!(!reverted.contains("Email address not known"));
}

#[tokio::test]
async fn an_unknown_email_with_role_filter_is_an_error_in_the_bar() {
    let mut model = Model::new();
    drive(
        &mut model,
        typing("ghost@nowhere.example").into_iter().chain([
            press(KeyCode::Down),
            press(KeyCode::Down),
            press(KeyCode::Right),
            enter(),
        ]),
    )
    .await;
    check_invariants(&model);
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(bar_text(&model), "Error: ghost@nowhere.example not found");
    assert!(model.search.recent.is_empty());
}

/// The left of the bar, without the right side (`F1 help`, ...).
fn bar_text(model: &Model) -> String {
    let row = bar(model);
    row.strip_suffix("F1 help")
        .unwrap_or(&row)
        .trim_end()
        .to_owned()
}

#[tokio::test]
async fn a_private_bug_is_not_authorised() {
    let model = searched("bsc#1000099").await;
    assert_eq!(
        bar_text(&model),
        "Error: not authorised: bsc#1000099 is private"
    );
}

#[tokio::test]
async fn a_tracker_that_is_not_configured_is_named() {
    for (input, prefix) in [("jsc#PED-1", "jsc"), ("gh#owner/repo#3", "gh")] {
        let model = searched(input).await;
        assert_eq!(
            bar_text(&model),
            format!("Error: no Bug Tracker configured for `{prefix}`"),
            "{input}"
        );
    }
}

#[tokio::test]
async fn a_tracker_that_is_down_is_an_error_not_an_empty_list() {
    let tracker = FakeBugTracker::bundled();
    tracker.faults().fail_with(AppError::Unreachable {
        service: "fake bugzilla".into(),
        reason: "injected".into(),
    });
    let app = test_app_with(tracker);
    let mut model = Model::new();
    drive_with(
        &app,
        &mut model,
        typing("curl").into_iter().chain([enter()]),
    )
    .await;
    check_invariants(&model);
    assert_eq!(model.screen(), Screen::Search);
    assert_eq!(
        bar_text(&model),
        "Error: fake bugzilla is unreachable: injected"
    );
    // The text is kept, to try again.
    assert_eq!(model.search.input.text(), "curl");
    insta::assert_snapshot!(screen(&model, 80, 24));
}

#[tokio::test]
async fn a_blank_search_only_explains() {
    let mut model = Model::new();
    drive(&mut model, [enter()]).await;
    assert_eq!(
        bar_text(&model),
        "Type a Bug ID, an email or keywords first"
    );
}

#[tokio::test]
async fn a_bug_whose_comments_cannot_be_fetched_says_why_in_the_preview() {
    let tracker = FakeBugTracker::bundled();
    let faults = tracker.faults().clone();
    let app = test_app_with(tracker);
    let mut model = Model::new();

    // The search works; then the tracker goes down before the Comments.
    let mut follow_up = Vec::new();
    for msg in typing("curl").into_iter().chain([enter()]) {
        for command in update(&mut model, msg) {
            let event = app.handle(command).await;
            follow_up.extend(update(&mut model, Msg::App(event)));
        }
    }
    assert!(!follow_up.is_empty(), "the first Bug should be fetched");
    faults.fail_with(AppError::Unreachable {
        service: "fake bugzilla".into(),
        reason: "injected".into(),
    });
    for command in follow_up {
        let event = app.handle(command).await;
        update(&mut model, Msg::App(event));
    }

    check_invariants(&model);
    assert!(!model.is_loading());
    let shown = screen(&model, 120, 30);
    // The preview is narrow, so the sentence wraps over several lines.
    assert!(shown.contains("Comments unavailable:"));
    assert!(shown.contains("unreachable"));
    assert!(!shown.contains("loading"));
    insta::assert_snapshot!(shown);
}

// --- empty states ----------------------------------------------------------

#[tokio::test]
async fn a_search_with_no_hit_says_so_and_stays_on_the_search_screen() {
    let model = searched("zzzunmatched").await;
    assert_eq!(model.screen(), Screen::Search);
    assert!(model.results.is_none());
    assert_eq!(bar_text(&model), "0 Bugs found");
    insta::assert_snapshot!(screen(&model, 80, 24));
}

#[tokio::test]
async fn a_bug_without_comments_or_activity_is_shown_whole() {
    let mut model = searched("bsc#1000001").await;
    let id = model.details.as_ref().unwrap().bug_id.clone();
    let bug = model.bugs.get_mut(&id).expect("the Bug was fetched");
    bug.comments.clear();
    bug.activity.clear();
    bug.cc.clear();
    bug.cves.clear();
    bug.extra.clear();
    let shown = screen(&model, 100, 40);
    assert!(shown.contains("Comments (0)") && shown.contains("Activity (0)"));
    check_invariants(&model);
}

// --- wide characters -------------------------------------------------------

#[tokio::test]
async fn wide_and_mixed_scripts_are_laid_out_by_their_width() {
    // bsc#1000014: Cyrillic, Japanese, emoji, Arabic and Chinese.
    let mut model = searched("日本語").await;
    assert_eq!(model.screen(), Screen::Results);
    let shown = screen(&model, 100, 24);
    assert!(shown.contains("日本語ファイル名"));
    insta::assert_snapshot!("wide_results", shown);

    drive(&mut model, [enter()]).await;
    let shown = screen(&model, 100, 30);
    assert!(shown.contains("Zażółć gęślą jaźń"));
    insta::assert_snapshot!("wide_details", shown);
    check_invariants(&model);
}

// --- hostile data ----------------------------------------------------------

/// Nothing a Bug Tracker sends may reach the terminal as a control character
/// or as a character that changes the text direction. This puts one of each
/// in every field the screens show, then looks at every cell of every screen.
#[tokio::test]
async fn nothing_hostile_reaches_a_terminal_cell_on_any_screen() {
    use b2p_app::domain::{
        ActivityEntry, Bug, BugId, Comment, NeedinfoRequest, Openness, Status,
    };
    use jiff::Timestamp;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    use crate::input::is_bidi_control;
    use crate::testing::buffer_after;

    const EVIL: &str = "evil\u{1b}[2J\u{7}\u{202e}rev\u{2066}x\u{2028}y\u{0}";
    let mut bug = Bug::new(
        BugId::Bugzilla(7),
        format!("summary {EVIL}"),
        Status::new(format!("ST{EVIL}"), Openness::Open),
    );
    bug.resolution = Some(EVIL.into());
    bug.priority = Some(format!("P2 - {EVIL}"));
    bug.severity = Some(EVIL.into());
    bug.assignee = Some(EVIL.into());
    bug.reporter = Some(EVIL.into());
    bug.cc = vec![EVIL.into()];
    bug.needinfo = vec![NeedinfoRequest {
        requestee: EVIL.into(),
        requester: EVIL.into(),
        date: Timestamp::UNIX_EPOCH,
    }];
    bug.comments = vec![
        Comment {
            number: 0,
            author: EVIL.into(),
            date: Timestamp::UNIX_EPOCH,
            text: format!("text {EVIL} {EVIL}"),
            private: true,
            replies_to: None,
        },
        Comment {
            number: 1,
            author: EVIL.into(),
            date: Timestamp::UNIX_EPOCH,
            text: EVIL.into(),
            private: false,
            replies_to: Some(0),
        },
    ];
    bug.activity = vec![ActivityEntry {
        who: EVIL.into(),
        when: Timestamp::UNIX_EPOCH,
        field: EVIL.into(),
        old: EVIL.into(),
        new: EVIL.into(),
    }];
    bug.extra.insert(EVIL.into(), EVIL.into());

    let app = test_app_with(FakeBugTracker::new("hostile", vec![bug], vec![]));
    let mut model = Model::new();

    // Every cell of the screen must be free of control and direction chars.
    let check = |model: &Model, what: &str| {
        for (w, h) in [(120, 40), (80, 24), (30, 10)] {
            let buffer = buffer_after(w, h, |f| view(model, f));
            for cell in buffer.content() {
                let bad = cell
                    .symbol()
                    .chars()
                    .any(|c| c.is_control() || is_bidi_control(c));
                assert!(!bad, "{what} at {w}x{h}: {:?}", cell.symbol());
            }
        }
    };

    drive_with(
        &app,
        &mut model,
        typing("summary").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Results, "the Bug should be found");
    check(&model, "results");

    // Split by every field: the group headings show the values.
    for _ in 0..6 {
        drive_with(&app, &mut model, [press(KeyCode::Char('b'))]).await;
        check(&model, "split");
        check_invariants(&model);
    }
    // The filter box and the text of the filter.
    drive_with(&app, &mut model, [press(KeyCode::Char('/'))]).await;
    drive_with(&app, &mut model, typing("evil")).await;
    check(&model, "filter");
    drive_with(&app, &mut model, [enter()]).await;

    // The details, scrolled through, and the help.
    drive_with(&app, &mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);
    for key in [KeyCode::Char('g'), KeyCode::PageDown, KeyCode::Char('G')] {
        drive_with(&app, &mut model, [press(key)]).await;
        check(&model, "details");
    }
    drive_with(&app, &mut model, [press(KeyCode::F(1))]).await;
    check(&model, "help");
    drive_with(&app, &mut model, [esc()]).await;

    // An error message built from server text, in the bar.
    model.notice = Some(crate::model::Notice::error(EVIL));
    check(&model, "error");
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    drive_with(&app, &mut model, [Msg::Key(ctrl_c)]).await;
    assert!(model.should_quit);
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Msg {
    Msg::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// Draw, so that the regions exist, then press at `from`, drag to `to`, and
/// release; draw again and return what was copied.
fn select(
    model: &mut Model,
    size: (u16, u16),
    from: (u16, u16),
    to: (u16, u16),
) -> Option<(String, String)> {
    screen(model, size.0, size.1);
    let left = MouseButton::Left;
    update(model, mouse(MouseEventKind::Down(left), from.0, from.1));
    update(model, mouse(MouseEventKind::Drag(left), to.0, to.1));
    update(model, mouse(MouseEventKind::Up(left), to.0, to.1));
    screen(model, size.0, size.1);
    model.take_copied()
}

#[tokio::test]
async fn a_selection_in_recent_searches_stays_in_that_box() {
    let mut model = Model::new();
    let query = SearchQuery::Keywords("alice".into());
    model.search.saved = vec![SavedSearch::new("Mine", query)];
    model.search.recent = vec!["curl".into(), "crash".into()];
    let text = screen(&model, 100, 40);
    let row = |needle: &str| {
        let y = text.lines().position(|l| l.contains(needle)).unwrap();
        u16::try_from(y).unwrap()
    };
    let (first, second) = (row("1. curl"), row("2. crash"));

    // From the recent box, dragged far left over the saved box and down
    // past the end of the screen.
    let copied = select(&mut model, (100, 40), (52, first), (0, 39));

    let (label, text) = copied.unwrap();
    assert_eq!(label, "Recent Searches");
    assert!(text.contains("curl") && text.contains("crash"));
    assert!(!text.contains("Mine") && !text.contains("Saved"));
    assert!(!text.contains('│') && !text.contains('╭'));
    assert!(second > first);
}

#[tokio::test]
async fn each_part_of_a_bug_is_selected_on_its_own() {
    let mut model = searched("bsc#1000001").await;
    assert_eq!(model.screen(), Screen::Details);

    let whole = screen(&model, 100, 60);
    let line = |needle: &str| {
        let y = whole.lines().position(|l| l.contains(needle)).unwrap();
        u16::try_from(y).unwrap()
    };
    let fields = select(&mut model, (100, 60), (2, 3), (99, 4)).unwrap();
    assert_eq!(fields.0, "Bug fields");
    assert!(!fields.1.contains("Comments ("));
    assert!(!fields.1.contains('│') && !fields.1.contains('╭'));

    let y1 = line("#1 ");
    let y2 = line("#2 ");
    let comments =
        select(&mut model, (100, 60), (2, y1), (99, y2 + 1)).unwrap();
    assert_eq!(comments.0, "Comments");
    assert!(comments.1.contains("#1 "));
    assert!(comments.1.contains("#2 "));
    assert!(!comments.1.contains("Activity ("));
    assert!(!comments.1.contains('│') && !comments.1.contains('╭'));
}

#[tokio::test]
async fn a_click_without_a_drag_selects_and_copies_nothing() {
    let mut model = Model::new();
    model.search.recent = vec!["curl".into()];
    assert!(select(&mut model, (100, 40), (52, 20), (52, 20)).is_none());
    assert!(model.selection.is_none());
}

#[tokio::test]
async fn a_key_press_clears_the_selection() {
    let mut model = Model::new();
    model.search.recent = vec!["curl".into()];
    select(&mut model, (100, 40), (52, 21), (60, 22));
    assert!(model.selection.is_some());
    update(&mut model, press(KeyCode::Char('x')));
    assert!(model.selection.is_none());
}

#[tokio::test]
async fn leftover_filters_do_not_hide_the_bugs_of_other_searches() {
    let mut model = Model::new();
    model.search.role_filter = RoleFilter::Role(Role::Reporter);
    model.search.status_filter = StatusFilter::Closed;

    // Keywords have no Role, and a Saved Search brings its own query.
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert!(model.results.as_ref().is_some_and(|r| !r.is_empty()));
    drive(&mut model, [esc()]).await;

    model.search.saved = vec![SavedSearch::new(
        "Alice",
        SearchQuery::Email("alice@example.com".into()),
    )];
    model.search.focus = SearchFocus::Saved;
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);
    assert!(model.results.as_ref().is_some_and(|r| !r.is_empty()));
    // A Saved Search is not a Recent Search.
    assert!(
        !model.search.recent.contains(&"curl (closed)".to_owned())
            || model.search.recent.len() == 1
    );
}

#[tokio::test]
async fn tags_can_be_added_and_removed_with_t_key() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);
    let bug_id = model.selected_bug_id().expect("selected bug");

    // Open tag dialog with 't'
    drive(&mut model, [press(KeyCode::Char('t'))]).await;
    assert!(model.tag_dialog.is_some());

    // Type "urgent" and press Enter
    drive(&mut model, typing("urgent").into_iter().chain([enter()])).await;
    assert!(model.tag_dialog.is_none());
    assert!(
        model
            .annotations
            .get(&bug_id)
            .is_some_and(|a| a.tags.iter().any(|t| t.name() == "urgent"))
    );

    // Toggle tag off with 't' and typing "urgent" again
    drive(&mut model, [press(KeyCode::Char('t'))]).await;
    drive(&mut model, typing("urgent").into_iter().chain([enter()])).await;
    assert!(
        model
            .annotations
            .get(&bug_id)
            .map(|a| a.tags.iter().all(|t| t.name() != "urgent"))
            .unwrap_or(true)
    );
}

#[tokio::test]
async fn package_links_can_be_added_and_removed_with_l_key() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);
    let bug_id = model.selected_bug_id().expect("selected bug");

    // Open package link dialog with 'l'
    drive(&mut model, [press(KeyCode::Char('l'))]).await;
    assert!(model.package_dialog.is_some());

    // Type "curl" and press Enter
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert!(model.package_dialog.is_none());
    assert!(model.annotations.get(&bug_id).is_some_and(|a| {
        a.package_links.iter().any(|p| p.package.as_str() == "curl")
    }));

    // Toggle package link off
    drive(&mut model, [press(KeyCode::Char('l'))]).await;
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert!(
        model
            .annotations
            .get(&bug_id)
            .map(|a| {
                a.package_links.iter().all(|p| p.package.as_str() != "curl")
            })
            .unwrap_or(true)
    );
}

#[tokio::test]
async fn notes_can_be_added_and_saved_with_n_key() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);
    let bug_id = model.selected_bug_id().expect("selected bug");

    // Open note dialog with 'n'
    drive(&mut model, [press(KeyCode::Char('n'))]).await;
    assert!(model.note_dialog.is_some());

    // Enter inserts newline; Ctrl+Enter saves multi-line note
    drive(
        &mut model,
        typing("check this bug carefully")
            .into_iter()
            .chain([enter()])
            .chain(typing("second line of note"))
            .chain([ctrl_enter()]),
    )
    .await;
    assert!(model.note_dialog.is_none());
    assert!(model.annotations.get(&bug_id).is_some_and(|a| {
        a.notes.iter().any(|n| {
            n.text() == "check this bug carefully\nsecond line of note"
        })
    }));

    // Open bug in Details screen to view notes box
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);
    let shown = screen(&model, 100, 30);
    assert!(shown.contains("created at"));
    assert!(!shown.contains("updated at"));

    // Edit the note: updated at should now appear
    drive(&mut model, [press(KeyCode::Char('n'))]).await;
    drive(
        &mut model,
        typing("\nthird line").into_iter().chain([ctrl_enter()]),
    )
    .await;
    assert!(model.note_dialog.is_none());
    let edited = screen(&model, 100, 30);
    assert!(edited.contains("created at"));
    assert!(edited.contains("updated at"));
}

#[tokio::test]
async fn groups_screen_navigation_and_details_open() {
    use b2p_app::domain::Group;

    let settings = Settings {
        mock: true,
        anonymous: false,
        saved_searches: vec![SavedSearch::new(
            "All curl bugs",
            SearchQuery::Keywords("curl".into()),
        )],
        search_default_role: None,
        groups: vec![Group {
            name: "Open Bugs".into(),
            rule: "open".parse().unwrap(),
            from: None,
        }],
        config_errors: Vec::new(),
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);

    // Search to get results, then switch to Groups with '3'
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);

    drive(&mut model, [press(KeyCode::Char('3'))]).await;
    assert_eq!(model.screen(), Screen::Groups);
    assert_eq!(model.groups.groups.len(), 1);
    assert_eq!(model.groups.groups[0].group.name, "Open Bugs");

    // Move to Bugs panel with Tab
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.groups.focus, crate::model::GroupsFocus::Bugs);

    // Open selected bug in Details with Enter
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);

    // Go back with Esc
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Groups);
}

#[tokio::test]
async fn an_unavailable_bug_keeps_its_annotations_and_shows_unavailable() {
    use b2p_app::domain::{BugAnnotations, BugId, Tag};

    let mut model = Model::new();
    let bug_id = BugId::Bugzilla(999_999);
    let tag = Tag::new(bug_id.clone(), "urgent").unwrap();
    model.annotations.insert(
        bug_id.clone(),
        BugAnnotations {
            tags: vec![tag],
            notes: Vec::new(),
            package_links: Vec::new(),
        },
    );

    model
        .failed
        .insert(bug_id.clone(), "Tracker unreachable".into());
    let fallback = b2p_app::domain::Bug::new(
        bug_id.clone(),
        "(unavailable bug)",
        b2p_app::domain::Status::new("NEW", b2p_app::domain::Openness::Open),
    );
    model.details = Some(crate::model::DetailsState::new(fallback, Vec::new()));
    model.push(Screen::Details);

    let rendered = screen(&model, 100, 30);
    assert!(rendered.contains("Unavailable: showing the last known data"));
    assert!(rendered.contains("#urgent"));
}

#[tokio::test]
async fn annotations_persist_after_returning_to_search_and_reloading() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);
    let bug_id = model.selected_bug_id().expect("selected bug");

    // Add tag
    drive(&mut model, [press(KeyCode::Char('t'))]).await;
    drive(&mut model, typing("important").into_iter().chain([enter()])).await;

    // Add note
    drive(&mut model, [press(KeyCode::Char('n'))]).await;
    drive(
        &mut model,
        typing("my note").into_iter().chain([ctrl_enter()]),
    )
    .await;

    // Add package link
    drive(&mut model, [press(KeyCode::Char('l'))]).await;
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;

    // Go back to search box with Esc
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Search);

    // Search again (reload list)
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Results);

    // Verify tag, note, and package link are preserved
    let ann = model.annotations.get(&bug_id).expect("annotations exist");
    assert!(ann.tags.iter().any(|t| t.name() == "important"));
    assert!(ann.notes.iter().any(|n| n.text() == "my note"));
    assert!(
        ann.package_links
            .iter()
            .any(|p| p.package.as_str() == "curl")
    );

    let preview = screen(&model, 100, 30);
    assert!(preview.contains("#important"));
    assert!(preview.contains("curl"));
    assert!(preview.contains("my note"));
}

#[tokio::test]
async fn top_tab_bar_shows_available_tabs_and_switches_with_numbers() {
    let mut model = Model::new();
    let rendered = screen(&model, 100, 24);
    assert!(rendered.contains("1 Search"));
    assert!(rendered.contains("2 Bugs"));
    assert!(rendered.contains("3 Groups"));

    // Search for curl -> goes to Results (Tab 2)
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);

    // Switch to Tab 3 (Groups) with key '3'
    drive(&mut model, [press(KeyCode::Char('3'))]).await;
    assert_eq!(model.screen(), Screen::Groups);

    // Switch to Tab 1 (Search) with key '1'
    drive(&mut model, [press(KeyCode::Char('1'))]).await;
    assert_eq!(model.screen(), Screen::Search);

    // Switch back to Tab 2 (Bugs/Results) from Search input with Alt-2
    drive(&mut model, [alt_char('2')]).await;
    assert_eq!(model.screen(), Screen::Results);
}

#[tokio::test]
async fn group_management_add_edit_delete_and_validation() {
    let mut model = Model::new();
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    drive(&mut model, [press(KeyCode::Char('3'))]).await;
    assert_eq!(model.screen(), Screen::Groups);

    // Press 'a' to open Add Group dialog
    drive(&mut model, [press(KeyCode::Char('a'))]).await;
    assert!(model.group_dialog.is_some());

    // Test moving with arrow keys inside text field
    drive(&mut model, typing("Secur").into_iter()).await;
    drive(&mut model, [press(KeyCode::Left), press(KeyCode::Left)]).await;
    drive(&mut model, typing("XX").into_iter()).await;
    assert_eq!(model.group_dialog.as_ref().unwrap().name.text(), "SecXXur");
    drive(&mut model, [ctrl_char('u')]).await;

    // Enter invalid rule: test syntax error with column position
    drive(
        &mut model,
        typing("Security").into_iter().chain([press(KeyCode::Tab)]),
    )
    .await;
    drive(
        &mut model,
        typing("summary ~= (").into_iter().chain([enter()]),
    )
    .await;
    // Dialog stays open with error
    assert!(model.group_dialog.is_some());
    assert!(model.group_dialog.as_ref().unwrap().error.is_some());
    let rendered = screen(&model, 100, 30);
    assert!(rendered.contains("Error:"));

    // Fix rule with valid syntax: summary ~ "^VUL"
    drive(&mut model, [ctrl_char('u')]).await;
    drive(
        &mut model,
        typing(r#"summary ~ "^VUL""#).into_iter().chain([enter()]),
    )
    .await;
    // Dialog closes and group is added!
    assert!(model.group_dialog.is_none());
    assert_eq!(model.groups.groups.len(), 1);
    assert_eq!(model.groups.groups[0].group.name, "Security");

    // Press 'e' to edit selected group
    drive(&mut model, [press(KeyCode::Char('e'))]).await;
    assert!(model.group_dialog.is_some());
    assert_eq!(model.group_dialog.as_ref().unwrap().name.text(), "Security");
    // Change name to "CVE" and submit
    drive(&mut model, [ctrl_char('u')]).await;
    drive(
        &mut model,
        typing("CVE").into_iter().chain([enter(), enter()]),
    )
    .await;
    assert!(model.group_dialog.is_none());
    assert_eq!(model.groups.groups[0].group.name, "CVE");

    // Press 'd' to delete selected group
    drive(&mut model, [press(KeyCode::Char('d'))]).await;
    assert!(model.groups.groups.is_empty());
}

#[tokio::test]
async fn rule_syntax_wildcards_connectors_and_from_dropdown() {
    let mut model = Model::new();
    model.search.saved.push(b2p_app::domain::SavedSearch {
        name: "My Bugs".into(),
        query: b2p_app::domain::SearchQuery::Keywords("curl".into()),
    });
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    drive(&mut model, [press(KeyCode::Char('3'))]).await;
    assert_eq!(model.screen(), Screen::Groups);

    // Open Add Group dialog
    drive(&mut model, [press(KeyCode::Char('a'))]).await;
    assert!(model.group_dialog.is_some());

    // Type group name and press Enter to move to Rule
    drive(&mut model, typing("Curl Bugs").into_iter().chain([enter()])).await;
    assert_eq!(
        model.group_dialog.as_ref().unwrap().field,
        crate::model::GroupDialogField::Rule
    );

    // Type rule with ~= and wildcard * and & connector
    drive(
        &mut model,
        typing(r#"summary ~= "curl*" & open"#).into_iter(),
    )
    .await;

    // Press Tab to move to From field
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(
        model.group_dialog.as_ref().unwrap().field,
        crate::model::GroupDialogField::From
    );

    // Press Space to open From dropdown
    drive(&mut model, [press(KeyCode::Char(' '))]).await;
    assert!(model.group_dialog.as_ref().unwrap().from_open);

    // Press Down to move to "My Bugs" and Space to toggle
    drive(
        &mut model,
        [press(KeyCode::Down), press(KeyCode::Char(' '))],
    )
    .await;
    assert_eq!(
        model.group_dialog.as_ref().unwrap().from_selected,
        vec!["My Bugs".to_string()]
    );

    // Press Enter to close dropdown
    drive(&mut model, [enter()]).await;
    assert!(!model.group_dialog.as_ref().unwrap().from_open);

    // Press Enter directly while focusing on From to validate and submit!
    drive(&mut model, [enter()]).await;
    assert!(model.group_dialog.is_none());
    assert_eq!(model.groups.groups.len(), 1);
    assert_eq!(model.groups.groups[0].group.name, "Curl Bugs");
    assert_eq!(
        model.groups.groups[0].group.from,
        Some(vec!["My Bugs".to_string()])
    );
}

#[tokio::test]
async fn packages_screen_navigation_and_details_open() {
    let settings = Settings {
        codestreams: vec![b2p_app::domain::Codestream::new(
            "obs",
            "openSUSE:Factory",
        )],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);

    // Search for curl to get results
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);

    // Add a package link to bsc#1000001
    let bug_id = model.selected_bug_id().unwrap();
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id.clone())
        .or_default()
        .package_links
        .push(link);

    // Open bug details with Enter
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);

    // In Details, Enter on a Bug with a Package Link opens Packages screen!
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);
    assert_eq!(model.packages.active_package, Some("curl".parse().unwrap()));

    // Esc returns to Details screen
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Details);

    // Pressing '4' directly switches to Packages screen
    drive(&mut model, [press(KeyCode::Char('4'))]).await;
    assert_eq!(model.screen(), Screen::Packages);
}

#[tokio::test]
async fn l_key_accepts_suggested_package_link() {
    let mut model = Model::new();

    // Search for bsc#1000002 which has VUL-0: CVE-2024-1001: curl: ...
    drive(
        &mut model,
        typing("bsc#1000002").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    let bug_id = model.selected_bug_id().unwrap();
    assert!(
        model
            .annotations
            .get(&bug_id)
            .map(|a| a.package_links.is_empty())
            .unwrap_or(true)
    );

    // Press 'L' to accept the suggested package link 'curl'
    drive(&mut model, [press(KeyCode::Char('L'))]).await;

    // Verify package link was added
    let ann = model.annotations.get(&bug_id).expect("annotations");
    assert_eq!(ann.package_links.len(), 1);
    assert_eq!(ann.package_links[0].package.as_str(), "curl");
}

#[tokio::test]
async fn packages_screen_tab_switches_focus_between_list_and_details() {
    let mut model = Model::new();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id)
        .or_default()
        .package_links
        .push(link);

    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    drive(&mut model, [press(KeyCode::Char('4'))]).await;
    assert_eq!(model.screen(), Screen::Packages);
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::List);

    // Tab switches focus to Overview box
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);

    // Tab again switches back to List (no codestreams in default Model::new)
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::List);

    // Shift-Tab switches focus backwards to Overview
    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);

    // Esc moves focus back to List
    drive(&mut model, [esc()]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::List);
    assert_eq!(model.screen(), Screen::Packages);
}

#[tokio::test]
async fn details_screen_shows_package_preview_when_wide_and_toggles_with_p() {
    let mut model = Model::new();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id)
        .or_default()
        .package_links
        .push(link);

    // Open bug details
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    // On narrow terminal (< 110), preview is hidden
    let narrow = screen(&model, 100, 30);
    assert!(!narrow.contains("Package Overview · curl"));

    // On wide terminal (>= 110), preview is shown
    let wide = screen(&model, 120, 30);
    assert!(wide.contains("Package Overview · curl"));
    assert!(wide.contains("Devel project (OBS):"));
    assert!(wide.contains("Codestreams & Versions:"));

    // Press 'p' to toggle preview off
    drive(&mut model, [press(KeyCode::Char('p'))]).await;
    let wide_hidden = screen(&model, 120, 30);
    assert!(!wide_hidden.contains("Package Overview · curl"));

    // Press 'p' again to toggle preview back on
    drive(&mut model, [press(KeyCode::Char('p'))]).await;
    let wide_visible = screen(&model, 120, 30);
    assert!(wide_visible.contains("Package Overview · curl"));
}

#[tokio::test]
async fn package_preview_stacks_multiple_linked_packages() {
    let mut model = Model::new();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let link1 = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    let link2 = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "openssl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    let entry = model.annotations.entry(bug_id).or_default();
    entry.package_links.push(link1);
    entry.package_links.push(link2);

    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    // On wide terminal, both packages are shown in stacked cards
    let wide = screen(&model, 130, 35);
    assert!(wide.contains("Package Overview · curl"));
    assert!(wide.contains("Package Overview · openssl"));
}

#[tokio::test]
async fn packages_screen_overview_and_project_boxes() {
    let settings = Settings {
        codestreams: vec![
            b2p_app::domain::Codestream::new("obs", "openSUSE:Factory"),
            b2p_app::domain::Codestream::new("ibs", "SUSE:SLE-15-SP6:Update"),
        ],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);

    // Search for curl to populate results
    drive(&mut model, typing("curl").into_iter().chain([enter()])).await;
    assert_eq!(model.screen(), Screen::Results);

    // Add a package link to bsc#1000001
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id)
        .or_default()
        .package_links
        .push(link);

    // Open Details, then press 4 to switch to Packages screen and Enter to load
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);

    let shown = screen(&model, 120, 45);
    // Overview box checks
    assert!(shown.contains("Package Overview · curl"));
    assert!(shown.contains("Devel project (OBS):"));
    assert!(shown.contains("Codestreams & Versions:"));
    assert!(shown.contains("obs:openSUSE:Factory"));
    assert!(shown.contains("ibs:SUSE:SLE-15-SP6:Update"));
    assert!(shown.contains("Linked Bugs in bug2pack:"));
    assert!(shown.contains("bsc#1000001"));

    // Project box checks
    assert!(shown.contains("openSUSE:Factory (OBS)"));
    assert!(shown.contains("Version:"));
    assert!(shown.contains("Open requests:"));
    assert!(shown.contains("Build status:"));
    assert!(shown.contains("Changelog:"));
    assert!(shown.contains("Referenced in Changelog:"));
    assert!(shown.contains("CVEs:"));
    assert!(shown.contains("Bugzilla:"));

    // Box-by-box focus navigation with Tab
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);
    model.packages.focus = crate::model::PackagesFocus::List;

    // Tab to Overview
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);

    // Tab to Project 0 (openSUSE:Factory)
    drive(&mut model, [press(KeyCode::Tab)]).await;
    let factory_cs =
        b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(factory_cs.clone())
    );

    // Tap Enter on Project 0 to expand references
    drive(&mut model, [enter()]).await;
    assert!(model.packages.expanded_projects.contains(&factory_cs));

    // Tap Enter again to collapse
    drive(&mut model, [enter()]).await;
    assert!(!model.packages.expanded_projects.contains(&factory_cs));

    // Tab to Project 1 (SUSE:SLE-15-SP6:Update)
    drive(&mut model, [press(KeyCode::Tab)]).await;
    let update_cs =
        b2p_app::domain::Codestream::new("ibs", "SUSE:SLE-15-SP6:Update");
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(update_cs)
    );

    // Tab wraps back to List
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::List);
}

#[tokio::test]
async fn packages_screen_not_found_package_vs_project_error() {
    let cs_factory =
        b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    let cs_invalid = b2p_app::domain::Codestream::new("obs", "invalid_project");
    let settings = Settings {
        codestreams: vec![cs_factory.clone(), cs_invalid.clone()],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    let pkg: b2p_app::domain::Package = "curl".parse().unwrap();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id)
        .or_default()
        .package_links
        .push(link);

    // Switch to packages screen
    model.packages.active_package = Some(pkg.clone());
    model.push(Screen::Packages);
    assert_eq!(model.screen(), Screen::Packages);

    // Simulate Event::PackageInfoLoaded for cs_factory as package not found
    let event_not_found = b2p_app::Event::PackageInfoLoaded {
        id: b2p_app::RequestId(991),
        package: pkg.clone(),
        codestream: cs_factory.clone(),
        result: Err(AppError::NotFound(
            "Package not found: openSUSE:Factory/curl".into(),
        )),
    };
    let _ = update(&mut model, Msg::App(event_not_found));

    // Simulate Event::PackageInfoLoaded for cs_invalid as project not found
    let event_proj_err = b2p_app::Event::PackageInfoLoaded {
        id: b2p_app::RequestId(992),
        package: pkg.clone(),
        codestream: cs_invalid.clone(),
        result: Err(AppError::NotFound(
            "Project not found: invalid_project".into(),
        )),
    };
    let _ = update(&mut model, Msg::App(event_proj_err));

    assert!(
        model
            .packages
            .not_found
            .contains(&(pkg.clone(), cs_factory.clone()))
    );
    assert!(
        !model
            .packages
            .errors
            .contains_key(&(pkg.clone(), cs_factory.clone()))
    );
    assert_eq!(
        model
            .packages
            .errors
            .get(&(pkg.clone(), cs_invalid.clone()))
            .map(|s| s.as_str()),
        Some("project `invalid_project` not found")
    );

    let rendered = screen(&model, 120, 40);
    // cs_factory shows clean "not found"
    assert!(rendered.contains("obs:openSUSE:Factory"));
    assert!(rendered.contains("not found"));
    assert!(!rendered.contains("✗ Package not found"));
    assert!(rendered.contains("not found in this codestream"));

    // cs_invalid shows project error with ✗
    assert!(rendered.contains("✗ project `invalid_project` not found"));

    // Rapid navigation skips re-requesting not_found package
    let cmds = crate::update::request_info_for_package(&mut model, &pkg, false);
    assert!(!cmds.iter().any(|c| matches!(
        c,
        b2p_app::Command::LoadPackageInfo { codestream, .. }
        if codestream == &cs_factory
    )));

    // Refresh re-checks and clears not_found
    let cmds_fresh =
        crate::update::request_info_for_package(&mut model, &pkg, true);
    assert!(cmds_fresh.iter().any(|c| matches!(
        c,
        b2p_app::Command::LoadPackageInfo { codestream, .. }
        if codestream == &cs_factory
    )));
    assert!(
        !model
            .packages
            .not_found
            .contains(&(pkg.clone(), cs_factory.clone()))
    );
}

#[tokio::test]
async fn two_phase_lazy_package_fetching_details_then_packages() {
    let cs = b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    let settings = Settings {
        codestreams: vec![cs.clone()],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    let pkg: b2p_app::domain::Package = "curl".parse().unwrap();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let key = (pkg.clone(), cs.clone());

    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id.clone())
        .or_default()
        .package_links
        .push(link);

    // Open bug details
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    // In Bug Details: versions are loaded, but details are NOT loaded!
    assert!(model.packages.package_info.contains_key(&key));
    let ver_info = &model.packages.package_info[&key];
    assert!(!ver_info.version.is_empty());
    assert!(!model.packages.details_loaded.contains(&key));

    // Overview box renders versions
    let shown_details = screen(&model, 120, 30);
    assert!(shown_details.contains("Package Overview · curl"));
    assert!(shown_details.contains("Codestreams & Versions:"));

    // 2. Switch to Packages view (Tab 4)
    // request_info_for_package sends LoadPackageDetails (not LoadPackageInfo)
    let cmds = crate::update::request_info_for_package(&mut model, &pkg, false);
    assert!(cmds.iter().any(|c| matches!(
        c,
        b2p_app::Command::LoadPackageDetails { codestream, .. }
        if codestream == &cs
    )));
    assert!(!cmds.iter().any(|c| matches!(
        c,
        b2p_app::Command::LoadPackageInfo { codestream, .. }
        if codestream == &cs
    )));

    // Drive into packages screen and press Enter to load the package
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);

    // Now full details are loaded!
    assert!(model.packages.details_loaded.contains(&key));
    let full_info = &model.packages.package_info[&key];
    assert!(!full_info.changelog.is_empty());
    assert!(!full_info.build_status.is_empty());

    let shown_pkg = screen(&model, 120, 40);
    assert!(shown_pkg.contains("openSUSE:Factory (OBS)"));
    assert!(shown_pkg.contains("Build status:"));
    assert!(shown_pkg.contains("Changelog:"));
}

#[tokio::test]
async fn package_details_boxes_are_selectable_with_mouse() {
    let cs = b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    let settings = Settings {
        codestreams: vec![cs],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    let pkg: b2p_app::domain::Package = "curl".parse().unwrap();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();

    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id.clone())
        .or_default()
        .package_links
        .push(link);

    // Open bug details, then switch to Tab 4 (Packages) and press Enter to load
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);

    let whole = screen(&model, 120, 50);
    let line = |needle: &str| {
        let y = whole.lines().position(|l| l.contains(needle)).unwrap();
        u16::try_from(y).unwrap()
    };

    // 1. Select text inside the Package Overview box
    let y_ver = line("Codestreams & Versions:");
    let overview_sel = select(&mut model, (120, 50), (29, y_ver), (80, y_ver));
    assert!(overview_sel.is_some());
    let (label, text) = overview_sel.unwrap();
    assert_eq!(label, "Package overview");
    assert!(text.contains("Codestreams & Versions:"));

    // 2. Select text inside the Project box left column (details)
    let y_proj = line("Version: ");
    let proj_sel = select(&mut model, (120, 50), (29, y_proj), (60, y_proj));
    assert!(proj_sel.is_some());
    let (label2, text2) = proj_sel.unwrap();
    assert_eq!(label2, "openSUSE:Factory project details");
    assert!(text2.contains("Version:"));
    assert!(!text2.contains('│'));
    assert!(!text2.contains("Referenced in Changelog"));

    // 3. Select text inside the Project box right column (references)
    let y_ref = line("Referenced in Changelog:");
    let right_x = 29 + ((120 - 28 - 2) * 55 / 100) + 3;
    let ref_sel = select(
        &mut model,
        (120, 50),
        (right_x, y_ref),
        (right_x + 30, y_ref),
    );
    assert!(ref_sel.is_some());
    let (label3, text3) = ref_sel.unwrap();
    assert_eq!(label3, "openSUSE:Factory project references");
    assert!(text3.contains("Referenced in Changelog:"));
    assert!(!text3.contains('│'));
    assert!(!text3.contains("Version:"));

    // 4. Mouse wheel scrolling over Zone::Packages
    let initial_scroll = model.packages.scroll.offset();
    update(&mut model, mouse(MouseEventKind::ScrollDown, 40, y_proj));
    assert_eq!(model.packages.scroll.offset(), initial_scroll + 3);
    update(&mut model, mouse(MouseEventKind::ScrollUp, 40, y_proj));
    assert_eq!(model.packages.scroll.offset(), initial_scroll);
}

#[tokio::test]
async fn tab_and_backtab_navigate_boxes_in_packages_view() {
    let cs1 = b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    let cs2 = b2p_app::domain::Codestream::new("ibs", "SUSE:SLE-15-SP6:Update");
    let settings = Settings {
        codestreams: vec![cs1.clone(), cs2.clone()],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    let pkg: b2p_app::domain::Package = "curl".parse().unwrap();
    let bug_id: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();

    let link = b2p_app::domain::PackageLink::new(
        bug_id.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug_id.clone())
        .or_default()
        .package_links
        .push(link);

    // Open bug details and switch to Packages view, then press Enter to load
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);

    // Initial focus after Enter is Overview; switch focus back to List to
    // test Tab navigation.
    model.packages.focus = crate::model::PackagesFocus::List;

    // Tab -> Overview
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);

    // Tab -> Project(cs1)
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(cs1.clone())
    );

    // Tab -> Project(cs2)
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(cs2.clone())
    );

    // Tab -> wraps back to List
    drive(&mut model, [press(KeyCode::Tab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::List);

    // BackTab (Shift-Tab) -> Project(cs2)
    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(cs2.clone())
    );

    // BackTab -> Project(cs1)
    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(
        model.packages.focus,
        crate::model::PackagesFocus::Project(cs1.clone())
    );

    // BackTab -> Overview
    drive(&mut model, [press(KeyCode::BackTab)]).await;
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);
}

#[tokio::test]
async fn package_overview_fetches_and_renders_summaries_of_all_linked_bugs() {
    let cs = b2p_app::domain::Codestream::new("obs", "openSUSE:Factory");
    let settings = Settings {
        codestreams: vec![cs],
        ..Default::default()
    };
    let mut model = Model::with_settings(settings);
    let pkg: b2p_app::domain::Package = "curl".parse().unwrap();
    let bug1: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let bug2: b2p_app::domain::BugId = "bsc#1000002".parse().unwrap();

    // Link both bugs to curl
    let link1 = b2p_app::domain::PackageLink::new(
        bug1.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    let link2 = b2p_app::domain::PackageLink::new(
        bug2.clone(),
        pkg.clone(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug1.clone())
        .or_default()
        .package_links
        .push(link1);
    model
        .annotations
        .entry(bug2.clone())
        .or_default()
        .package_links
        .push(link2);

    // Open bug1 into Bug Details
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);

    // Switch to Tab 4 (Packages view) and press Enter to load package
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);

    // Verify bug2 was fetched and both bug summaries appear in Overview
    let shown = screen(&model, 120, 50);
    assert!(shown.contains("Linked Bugs in bug2pack:"));
    assert!(shown.contains("bsc#1000001:"));
    assert!(shown.contains("bsc#1000002:"));
    assert!(model.bugs.contains_key(&bug2));
    let bug2_summary = &model.bugs[&bug2].summary;
    assert!(shown.contains(bug2_summary));
}

#[tokio::test]
async fn packages_list_arrow_navigation_does_not_fetch_until_enter() {
    let mut model = Model::new();
    let bug1: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let bug2: b2p_app::domain::BugId = "bsc#1000002".parse().unwrap();
    let link1 = b2p_app::domain::PackageLink::new(
        bug1.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    let link2 = b2p_app::domain::PackageLink::new(
        bug2.clone(),
        "git".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug1)
        .or_default()
        .package_links
        .push(link1);
    model
        .annotations
        .entry(bug2)
        .or_default()
        .package_links
        .push(link2);

    // Switch to Packages tab (Tab 4)
    model.push(Screen::Packages);
    assert_eq!(model.screen(), Screen::Packages);
    // Nothing loaded initially
    assert!(model.packages.active_package.is_none());
    assert_eq!(model.packages.selected, 0);

    // Navigate with Down arrow: moves selection to 'git' without fetching
    drive(&mut model, [press(KeyCode::Down)]).await;
    assert_eq!(model.packages.selected, 1);
    assert!(model.packages.active_package.is_none());

    // Navigate with Up arrow: moves selection back to 'curl'
    drive(&mut model, [press(KeyCode::Up)]).await;
    assert_eq!(model.packages.selected, 0);
    assert!(model.packages.active_package.is_none());

    // Pressing Enter fetches and sets active package to curl and focuses
    // Overview.
    drive(&mut model, [enter()]).await;
    assert_eq!(model.packages.active_package, Some("curl".parse().unwrap()));
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);
}

#[tokio::test]
async fn package_overview_linked_bugs_navigation_and_details_popup() {
    let mut model = Model::new();
    let bug1: b2p_app::domain::BugId = "bsc#1000001".parse().unwrap();
    let bug2: b2p_app::domain::BugId = "bsc#1000002".parse().unwrap();
    let link1 = b2p_app::domain::PackageLink::new(
        bug1.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    let link2 = b2p_app::domain::PackageLink::new(
        bug2.clone(),
        "curl".parse().unwrap(),
        jiff::Timestamp::now(),
    );
    model
        .annotations
        .entry(bug1)
        .or_default()
        .package_links
        .push(link1);
    model
        .annotations
        .entry(bug2)
        .or_default()
        .package_links
        .push(link2);

    // Open bug details to populate cache, then switch to Tab 4 and load curl
    drive(
        &mut model,
        typing("bsc#1000001").into_iter().chain([enter()]),
    )
    .await;
    drive(&mut model, [press(KeyCode::Char('4')), enter()]).await;
    assert_eq!(model.screen(), Screen::Packages);
    assert_eq!(model.packages.focus, crate::model::PackagesFocus::Overview);
    assert_eq!(model.packages.selected_bug, 0);

    // Navigate bugs in Overview with Down arrow
    drive(&mut model, [press(KeyCode::Down)]).await;
    assert_eq!(model.packages.selected_bug, 1);

    // Press Enter on the selected bug to open the floating details popup
    drive(&mut model, [enter()]).await;
    assert_eq!(model.screen(), Screen::Details);
    let details = model.details.as_ref().expect("details state");
    assert!(details.as_popup);
    assert!(!details.show_package_preview);
    assert!(!details.is_preview_visible());

    // Screen should render the bug details in popup overlay over Packages
    let popup_view = screen(&model, 120, 50);
    assert!(popup_view.contains("Bug bsc#1000002"));
    // Package preview pane is not rendered
    assert!(!popup_view.contains("Package preview"));

    // Press Esc to close the popup and return to Packages screen
    drive(&mut model, [esc()]).await;
    assert_eq!(model.screen(), Screen::Packages);
    assert!(model.details.is_none());
    assert_eq!(model.packages.active_package, Some("curl".parse().unwrap()));
    assert_eq!(model.packages.selected_bug, 1);
}

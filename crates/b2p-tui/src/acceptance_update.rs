//! Acceptance tests of Slice 6: the Maintainer changes a Bug from the TUI,
//! played on the fake Bug Tracker. Nothing here writes to a real tracker.

use std::sync::Arc;

use b2p_app::domain::BugId;
use b2p_app::{App, DraftStore};
use b2p_fake::{FakeBugTracker, InMemoryDraftStore};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::edit::Stage;
use crate::model::{Model, Screen};
use crate::testing::{drive_with, press, render, test_app_with, typing};
use crate::update::Msg;
use crate::view::view;

const BUG: &str = "bsc#1000001";

fn screen(model: &Model) -> String {
    render(100, 34, |f| view(model, f))
}

fn ctrl(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

fn ctrl_enter() -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL))
}

fn key(c: char) -> Msg {
    press(KeyCode::Char(c))
}

fn id() -> BugId {
    BUG.parse().unwrap()
}

/// The app over `tracker` (a clone that shares its Bugs and its log of
/// writes), with an in-memory draft store.
fn app_with(tracker: &FakeBugTracker) -> (App, Arc<InMemoryDraftStore>) {
    let drafts = Arc::new(InMemoryDraftStore::new());
    let app = test_app_with(tracker.clone())
        .with_draft_store(Arc::clone(&drafts) as Arc<dyn DraftStore>);
    (app, drafts)
}

/// A model on the details of the Bug, ready to press `u`.
async fn on_details(app: &App) -> Model {
    let mut model = Model::new();
    drive_with(
        app,
        &mut model,
        typing(BUG).into_iter().chain([press(KeyCode::Enter)]),
    )
    .await;
    assert_eq!(model.screen(), Screen::Details);
    model
}

fn rights(n: usize) -> Vec<Msg> {
    (0..n).map(|_| press(KeyCode::Right)).collect()
}

fn tabs(n: usize) -> Vec<Msg> {
    (0..n).map(|_| press(KeyCode::Tab)).collect()
}

#[tokio::test]
async fn a_priority_change_shows_a_summary_then_is_written_once_confirmed() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;

    drive_with(&app, &mut model, [key('u')]).await;
    insta::assert_snapshot!("the_update_form", screen(&model));

    // Status, Assignee, QA contact, then Priority.
    drive_with(&app, &mut model, tabs(3)).await;
    drive_with(&app, &mut model, rights(2)).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    assert!(
        tracker.writes().is_empty(),
        "written before the confirmation"
    );
    insta::assert_snapshot!("the_update_summary", screen(&model));

    drive_with(&app, &mut model, [key('y')]).await;
    assert_eq!(tracker.writes().len(), 1);
    assert_eq!(tracker.writes()[0].priority.as_deref(), Some("P1 - Urgent"));
    assert!(model.update_dialog.is_none());
    assert_eq!(
        model.bugs.get(&id()).and_then(|b| b.priority.as_deref()),
        Some("P1 - Urgent")
    );
}

#[tokio::test]
async fn resolving_needs_a_resolution_and_sends_nothing_without_one() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, rights(4)).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    assert!(screen(&model).contains("Resolution is required"));
    assert!(tracker.writes().is_empty());

    // Choose one: the next field after Status is the Resolution.
    drive_with(
        &app,
        &mut model,
        [press(KeyCode::Tab), press(KeyCode::Right)],
    )
    .await;
    drive_with(&app, &mut model, [ctrl('s'), key('y')]).await;
    let writes = tracker.writes();
    assert_eq!(writes[0].status.as_deref(), Some("RESOLVED"));
    assert_eq!(writes[0].resolution.as_deref(), Some("FIXED"));
}

#[tokio::test]
async fn an_unknown_email_blocks_the_write_until_it_is_forced() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, tabs(1)).await;
    drive_with(&app, &mut model, typing("ghost@nowhere.example")).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    insta::assert_snapshot!("an_unknown_email", screen(&model));

    // Enter and y do nothing: the tracker does not know this person.
    drive_with(&app, &mut model, [press(KeyCode::Enter), key('y')]).await;
    assert!(tracker.writes().is_empty());

    // Forcing takes f or F, then y or Y.
    drive_with(&app, &mut model, [key('f')]).await;
    insta::assert_snapshot!("forcing_an_unknown_email", screen(&model));
    drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;
    assert!(tracker.writes().is_empty());
    drive_with(&app, &mut model, [key('y')]).await;
    assert_eq!(tracker.writes().len(), 1);
    assert_eq!(
        tracker.writes()[0].assignee.as_deref(),
        Some("ghost@nowhere.example")
    );
}

#[tokio::test]
async fn a_known_email_goes_through_with_a_plain_confirmation() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, tabs(1)).await;
    drive_with(&app, &mut model, typing("bob@example.com")).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    assert!(screen(&model).contains("✓ bob@example.com"));
    drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;
    assert_eq!(tracker.writes().len(), 1);
}

#[tokio::test]
async fn a_bug_changed_meanwhile_is_a_collision_the_maintainer_decides() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, tabs(3)).await;
    drive_with(&app, &mut model, [press(KeyCode::Right)]).await;

    // Someone else comments while the form is open.
    tracker.edit(&id(), |bug| {
        bug.updated = Some(jiff::Timestamp::now());
        bug.comments.push(b2p_app::domain::Comment {
            number: 77,
            author: "dave@example.com".into(),
            date: jiff::Timestamp::now(),
            text: "I just fixed it".into(),
            private: false,
            replies_to: None,
        });
    });
    drive_with(&app, &mut model, [ctrl('s'), key('y')]).await;
    assert!(matches!(
        model.update_dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Collision(_))
    ));
    insta::assert_snapshot!("a_collision", screen(&model));
    assert!(tracker.writes().is_empty());

    // Rework: back on the form, resting on the current Bug; the write
    // now goes through.
    drive_with(&app, &mut model, [key('r'), ctrl('s'), key('y')]).await;
    assert_eq!(tracker.writes().len(), 1);
}

#[tokio::test]
async fn a_collision_can_be_forced_with_lowercase_keys() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, tabs(3)).await;
    drive_with(&app, &mut model, [press(KeyCode::Right)]).await;

    // Someone else comments while the form is open.
    tracker.edit(&id(), |bug| {
        bug.updated = Some(jiff::Timestamp::now());
        bug.comments.push(b2p_app::domain::Comment {
            number: 77,
            author: "dave@example.com".into(),
            date: jiff::Timestamp::now(),
            text: "I just fixed it".into(),
            private: false,
            replies_to: None,
        });
    });
    drive_with(&app, &mut model, [ctrl('s'), key('y')]).await;
    assert!(matches!(
        model.update_dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Collision(_))
    ));
    assert!(tracker.writes().is_empty());

    // Force using lowercase 'f' then lowercase 'y'.
    drive_with(&app, &mut model, [key('f')]).await;
    assert!(matches!(
        model.update_dialog.as_ref().map(|d| &d.stage),
        Some(Stage::ForceConfirm { .. })
    ));
    drive_with(&app, &mut model, [key('y')]).await;
    assert_eq!(tracker.writes().len(), 1);
}

#[tokio::test]
async fn a_reply_has_only_one_cursor_and_no_hardware_cursor() {
    use crate::testing::{buffer_after, cursor_after};

    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    // Reply to the first comment.
    drive_with(&app, &mut model, [key('r'), press(KeyCode::Enter)]).await;
    drive_with(&app, &mut model, typing("Thanks for the fix!")).await;

    let at = cursor_after(100, 34, |f| view(&model, f));
    assert_eq!(at, ratatui::layout::Position::new(0, 0));

    let buffer = buffer_after(100, 34, |f| view(&model, f));
    let drawn: Vec<_> = buffer
        .content
        .iter()
        .enumerate()
        .filter(|(_, c)| c.bg == crate::view::PRIMARY || c.symbol() == "█")
        .map(|(i, _)| {
            let w = usize::from(buffer.area.width);
            (i % w, i / w)
        })
        .collect();
    assert_eq!(drawn.len(), 1, "only one cursor: {drawn:?}");
}

#[tokio::test]
async fn nothing_is_written_in_anonymous_mode() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    model.anonymous = true;
    drive_with(&app, &mut model, [key('u')]).await;
    assert!(model.update_dialog.is_none());
    assert!(model.notice.is_some());
    assert!(tracker.writes().is_empty());
}

#[tokio::test]
async fn a_draft_survives_closing_the_dialog() {
    let tracker = FakeBugTracker::bundled();
    let (app, drafts) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    drive_with(&app, &mut model, tabs(7)).await;
    drive_with(&app, &mut model, typing("first line")).await;
    drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;
    drive_with(&app, &mut model, typing("second line")).await;
    drive_with(&app, &mut model, [press(KeyCode::Esc)]).await;
    assert!(model.update_dialog.is_none());
    assert!(drafts.load(&id()).await.unwrap().is_some());

    // Reopened, the text is back; a write removes the draft.
    drive_with(&app, &mut model, [key('u')]).await;
    insta::assert_snapshot!("a_restored_draft", screen(&model));
    drive_with(&app, &mut model, [ctrl('s'), key('y')]).await;
    let writes = tracker.writes();
    assert_eq!(
        writes[0].comment.as_ref().map(|c| c.text.as_str()),
        Some("first line\nsecond line")
    );
    assert!(drafts.load(&id()).await.unwrap().is_none());
}

#[tokio::test]
async fn a_reply_to_a_private_comment_is_written_private() {
    let tracker = FakeBugTracker::bundled();
    tracker.edit(&id(), |bug| {
        bug.comments.push(b2p_app::domain::Comment {
            number: 50,
            author: "carol@example.org".into(),
            date: "2024-03-05T09:00:00Z".parse().unwrap(),
            text: "internal".into(),
            private: true,
            replies_to: None,
        });
    });
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('r')]).await;
    insta::assert_snapshot!("choosing_the_comment_to_reply_to", screen(&model));
    // The picker starts on the last Comment, the private one.
    drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;
    insta::assert_snapshot!("a_reply_form", screen(&model));
    drive_with(&app, &mut model, typing("thanks")).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    assert!(tracker.writes().is_empty());
    insta::assert_snapshot!("a_private_reply_summary", screen(&model));
    drive_with(&app, &mut model, [key('y')]).await;
    let comment = tracker.writes()[0].comment.clone().unwrap();
    assert!(comment.private);
    assert_eq!(comment.replies_to, Some(50));
}

#[tokio::test]
async fn retrying_a_reply_multiple_times_never_duplicates_reply_marker() {
    let tracker = FakeBugTracker::bundled();
    tracker.edit(&id(), |bug| {
        bug.comments.push(b2p_app::domain::Comment {
            number: 50,
            author: "carol@example.org".into(),
            date: jiff::Timestamp::now(),
            text: "internal".into(),
            private: true,
            replies_to: None,
        });
    });
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;

    // Start a reply.
    drive_with(&app, &mut model, [key('r'), press(KeyCode::Enter)]).await;
    drive_with(&app, &mut model, typing("thanks")).await;

    // First retry: close with Esc (saving draft) and reopen.
    drive_with(&app, &mut model, [press(KeyCode::Esc)]).await;
    drive_with(&app, &mut model, [key('r'), press(KeyCode::Enter)]).await;

    // Second retry: close with Esc and reopen again.
    drive_with(&app, &mut model, [press(KeyCode::Esc)]).await;
    drive_with(&app, &mut model, [key('r'), press(KeyCode::Enter)]).await;

    // Submit and confirm.
    drive_with(&app, &mut model, [ctrl('s'), key('y')]).await;
    let comment = tracker.writes()[0].comment.clone().unwrap();
    assert_eq!(comment.text.matches("(In reply").count(), 1);
    assert_eq!(
        comment.text,
        "(In reply to carol@example.org from comment #50)\nthanks"
    );
}

#[tokio::test]
async fn c_adds_a_comment_after_a_summary_and_p_makes_it_private() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('c')]).await;
    insta::assert_snapshot!("a_comment_form", screen(&model));
    // p is a letter in the text, so it shows in the Comment.
    drive_with(&app, &mut model, typing("please")).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    assert!(tracker.writes().is_empty());
    assert!(screen(&model).contains("public comment"));
    // On the summary, p switches the privacy.
    drive_with(&app, &mut model, [key('p')]).await;
    assert!(screen(&model).contains("private comment"));
    drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;

    let writes = tracker.writes();
    assert_eq!(writes.len(), 1);
    let comment = writes[0].comment.clone().unwrap();
    assert_eq!(comment.text, "please");
    assert!(comment.private);
    assert!(model.update_dialog.is_none());
}

#[tokio::test]
async fn the_footer_names_the_update_keys() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let model = on_details(&app).await;
    let shown = screen(&model);
    let last = shown.lines().last().unwrap();
    for hint in ["u update", "c comment", "r reply"] {
        assert!(last.contains(hint), "{hint}: {last}");
    }
}

#[tokio::test]
async fn removing_a_name_from_the_cc_field_removes_the_person() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('u')]).await;
    // Status, Assignee, QA contact, Priority, Severity, then CC.
    drive_with(&app, &mut model, tabs(5)).await;
    assert!(screen(&model).contains("carol@example.org"));
    drive_with(&app, &mut model, [ctrl('u')]).await;
    drive_with(&app, &mut model, [ctrl('s')]).await;
    insta::assert_snapshot!("removing_someone_from_the_cc", screen(&model));
    drive_with(&app, &mut model, [key('y')]).await;
    assert_eq!(tracker.writes()[0].cc_remove, ["carol@example.org"]);
    assert!(tracker.writes()[0].cc_add.is_empty());
}

#[tokio::test]
async fn a_long_comment_is_wrapped_and_has_a_single_cursor() {
    use crate::testing::{buffer_after, cursor_after};

    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('c')]).await;
    let long = "word ".repeat(40);
    for _ in 0..3 {
        drive_with(&app, &mut model, typing(&long)).await;
        drive_with(&app, &mut model, [press(KeyCode::Enter)]).await;
    }
    drive_with(&app, &mut model, typing("end")).await;

    // Go up through the rows one by one; exactly one visual cursor is drawn,
    // and no hardware cursor is positioned (avoiding a duplicate white cursor).
    for _ in 0..8 {
        drive_with(&app, &mut model, [press(KeyCode::Up)]).await;
        let at = cursor_after(100, 34, |f| view(&model, f));
        assert_eq!(
            at,
            ratatui::layout::Position::new(0, 0),
            "hardware cursor should be unset"
        );
        let buffer = buffer_after(100, 34, |f| view(&model, f));
        let drawn: Vec<_> = buffer
            .content
            .iter()
            .enumerate()
            .filter(|(_, c)| c.bg == crate::view::PRIMARY || c.symbol() == "█")
            .map(|(i, _)| {
                let w = usize::from(buffer.area.width);
                (i % w, i / w)
            })
            .collect();
        assert_eq!(drawn.len(), 1, "cursors drawn: {drawn:?}");
    }
}

#[tokio::test]
async fn ctrl_enter_submits_comment_for_review() {
    let tracker = FakeBugTracker::bundled();
    let (app, _) = app_with(&tracker);
    let mut model = on_details(&app).await;
    drive_with(&app, &mut model, [key('c')]).await;
    drive_with(&app, &mut model, typing("tested with ctrl-enter")).await;
    drive_with(&app, &mut model, [ctrl_enter()]).await;
    assert!(tracker.writes().is_empty());
    assert!(screen(&model).contains("tested with ctrl-enter"));
    drive_with(&app, &mut model, [key('y')]).await;
    assert_eq!(tracker.writes().len(), 1);
}

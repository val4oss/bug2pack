//! The update use case, run against the fake Bug Tracker.

use std::sync::Arc;

use b2p_app::{
    AppError, Approval, BugTracker, EmailStatus, TrackerRegistry, UpdateBug,
    UpdateOutcome,
};
use b2p_domain::{Bug, BugId, BugUpdate, NewComment, Tracker};

use crate::FakeBugTracker;

const BUG: &str = "bsc#1000001";
const KNOWN: &str = "bob@example.com";
const STRANGER: &str = "nobody@nowhere.example";

fn id() -> BugId {
    BUG.parse().unwrap()
}

fn setup(tracker: FakeBugTracker) -> (Arc<FakeBugTracker>, UpdateBug) {
    let tracker = Arc::new(tracker);
    let registry = TrackerRegistry::new().with(
        Tracker::Bugzilla,
        Arc::clone(&tracker) as Arc<dyn BugTracker>,
    );
    (tracker, UpdateBug::new(Arc::new(registry)))
}

async fn current(tracker: &FakeBugTracker) -> Bug {
    tracker.get_bug(&id()).await.unwrap()
}

fn priority_update() -> BugUpdate {
    let mut u = BugUpdate::new(id());
    u.priority = Some("P1 - Urgent".into());
    u
}

#[tokio::test]
async fn a_confirmed_update_is_written_and_the_bug_reloaded() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut update = priority_update();
    update.cc_add = vec![KNOWN.into()];
    update.comment = Some(NewComment::new("raising it"));

    let outcome = use_case
        .submit(&update, &base, Approval::confirmed())
        .await
        .unwrap();

    let UpdateOutcome::Done(bug) = outcome else {
        panic!("not written: {outcome:?}");
    };
    assert_eq!(bug.priority.as_deref(), Some("P1 - Urgent"));
    assert_eq!(bug.comments.len(), base.comments.len() + 1);
    assert_eq!(tracker.writes(), vec![update]);
}

#[tokio::test]
async fn resolved_without_a_resolution_sends_nothing() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut update = BugUpdate::new(id());
    update.status = Some("RESOLVED".into());

    for approval in [Approval::confirmed(), Approval::forced()] {
        let err = use_case.submit(&update, &base, approval).await.unwrap_err();
        assert!(matches!(err, AppError::InvalidInput(_)), "{err}");
    }
    assert!(tracker.writes().is_empty());
}

#[tokio::test]
async fn an_unknown_email_is_refused_and_nothing_is_written() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut update = priority_update();
    update.assignee = Some(STRANGER.into());
    update.cc_add = vec![KNOWN.into()];

    let outcome = use_case
        .submit(&update, &base, Approval::confirmed())
        .await
        .unwrap();

    let UpdateOutcome::BadEmails(checks) = outcome else {
        panic!("written: {outcome:?}");
    };
    assert!(checks.contains(&(STRANGER.into(), EmailStatus::Unknown)));
    assert!(checks.contains(&(KNOWN.into(), EmailStatus::Known)));
    assert!(tracker.writes().is_empty());
}

#[tokio::test]
async fn a_known_email_passes_whatever_its_case() {
    let (tracker, use_case) = setup(
        FakeBugTracker::bundled().with_users(&["New.Person@Example.com"]),
    );
    let base = current(&tracker).await;
    let mut update = BugUpdate::new(id());
    update.assignee = Some("new.person@example.com".into());
    let outcome = use_case
        .submit(&update, &base, Approval::confirmed())
        .await
        .unwrap();
    assert!(matches!(outcome, UpdateOutcome::Done(_)));
}

#[tokio::test]
async fn a_tracker_that_cannot_answer_is_not_a_silent_pass() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut update = BugUpdate::new(id());
    update.assignee = Some(KNOWN.into());
    tracker.faults().fail_with(AppError::Unreachable {
        service: "fake".into(),
        reason: "down".into(),
    });

    let checks = use_case.check_emails(&update).await.unwrap();
    assert!(matches!(checks[0].1, EmailStatus::Unverified(_)));
    let err = use_case.submit(&update, &base, Approval::confirmed()).await;
    assert!(matches!(err, Ok(UpdateOutcome::BadEmails(_))), "{err:?}");
    assert!(tracker.writes().is_empty());
}

#[tokio::test]
async fn a_forced_approval_writes_an_unknown_email() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut update = BugUpdate::new(id());
    update.assignee = Some(STRANGER.into());

    let outcome = use_case
        .submit(&update, &base, Approval::forced())
        .await
        .unwrap();

    assert!(matches!(outcome, UpdateOutcome::Done(_)));
    assert_eq!(tracker.writes(), vec![update]);
}

#[tokio::test]
async fn a_bug_changed_meanwhile_is_a_collision_until_forced() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    tracker.edit(&id(), |bug| {
        bug.updated = Some(jiff::Timestamp::now());
        bug.comments.push(b2p_domain::Comment {
            number: 99,
            author: KNOWN.into(),
            date: jiff::Timestamp::now(),
            text: "me too".into(),
            private: false,
            replies_to: None,
        });
    });
    let update = priority_update();

    let outcome = use_case
        .submit(&update, &base, Approval::confirmed())
        .await
        .unwrap();
    let UpdateOutcome::Collision(collision) = outcome else {
        panic!("written: {outcome:?}");
    };
    assert_eq!(collision.new_comments.len(), 1);
    assert_eq!(collision.new_comments[0].number, 99);
    assert!(tracker.writes().is_empty());

    let outcome = use_case
        .submit(&update, &base, Approval::forced())
        .await
        .unwrap();
    assert!(matches!(outcome, UpdateOutcome::Done(_)));
    assert_eq!(tracker.writes().len(), 1);
}

#[tokio::test]
async fn without_credentials_nothing_is_written() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled().read_only());
    let base = current(&tracker).await;
    let err = use_case
        .submit(&priority_update(), &base, Approval::forced())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::ReadOnly(_)), "{err}");
    assert!(tracker.writes().is_empty());
}

#[tokio::test]
async fn a_reply_to_a_private_comment_stays_private_when_written() {
    let (tracker, use_case) = setup(FakeBugTracker::bundled());
    let base = current(&tracker).await;
    let mut private = base.comments[0].clone();
    private.private = true;
    let mut update = BugUpdate::new(id());
    update.comment = Some(NewComment::reply(&private, "noted"));

    use_case
        .submit(&update, &base, Approval::confirmed())
        .await
        .unwrap();

    let after = current(&tracker).await;
    let last = after.comments.last().unwrap();
    assert!(last.private);
    assert_eq!(last.replies_to, Some(private.number));
}

//! Writes to SUSE Bugzilla, against `wiremock`: the exact request bodies,
//! and that nothing is sent unless the Maintainer confirmed a valid,
//! checked update.

mod support;

use std::sync::Arc;

use b2p_app::{
    AppError, Approval, BugTracker, EmailStatus, TrackerRegistry, UpdateBug,
    UpdateOutcome,
};
use b2p_bugzilla::BugzillaAdapter;
use b2p_domain::{Bug, BugId, BugUpdate, NewComment, Tracker};
use serde_json::json;
use support::{API_KEY, assert_key_sent, mock_server, mount_query, rest_url};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const BUG: u64 = 1_000_001;
const TWO_ASKED: u64 = 1_000_002;

fn adapter(server: &MockServer) -> BugzillaAdapter {
    BugzillaAdapter::new(rest_url(server), Some(API_KEY.into()))
}

/// Expect exactly one `PUT /rest/bug/{num}` with `body`.
async fn expect_put(server: &MockServer, num: u64, body: serde_json::Value) {
    Mock::given(method("PUT"))
        .and(path(format!("/rest/bug/{num}")))
        .and(body_json(body))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "bugs": [] })),
        )
        .expect(1)
        .mount(server)
        .await;
}

/// Expect exactly one `POST /rest/bug/{num}/comment` with `body`.
async fn expect_post(server: &MockServer, num: u64, body: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path(format!("/rest/bug/{num}/comment")))
        .and(body_json(body))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "id": 42 })),
        )
        .expect(1)
        .mount(server)
        .await;
}

/// Fail the test if any write reaches the server.
async fn forbid_writes(server: &MockServer) {
    for verb in ["PUT", "POST", "DELETE"] {
        Mock::given(method(verb))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(server)
            .await;
    }
}

async fn mount_bug(server: &MockServer) {
    mount_query(server, "bug", "id", "1000001", "bug_example.json").await;
    support::mount_recorded(server, "bug/1000001/comment", "bug_comments.json")
        .await;
    support::mount_recorded(server, "bug/1000001/history", "bug_history.json")
        .await;
}

async fn mount_user(server: &MockServer, email: &str, known: bool) {
    let body = if known {
        json!({ "users": [{ "id": 7, "name": email }] })
    } else {
        json!({
            "error": true,
            "code": 51,
            "message": format!("The name {email} does not match any user.")
        })
    };
    Mock::given(method("GET"))
        .and(path("/rest/user"))
        .and(wiremock::matchers::query_param("names", email))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn use_case(server: &MockServer) -> UpdateBug {
    let tracker: Arc<dyn BugTracker> = Arc::new(adapter(server));
    let registry = TrackerRegistry::new().with(Tracker::Bugzilla, tracker);
    UpdateBug::new(Arc::new(registry))
}

async fn base(server: &MockServer) -> Bug {
    adapter(server)
        .get_bug(&BugId::Bugzilla(BUG))
        .await
        .unwrap_or_else(|e| panic!("the Bug is not served: {e}"))
}

// --- Request bodies --------------------------------------------------------

#[tokio::test]
async fn fields_cc_needinfo_and_comment_go_in_one_exact_put() {
    let server = mock_server().await;
    expect_put(
        &server,
        BUG,
        json!({
            "status": "RESOLVED",
            "resolution": "FIXED",
            "priority": "P2 - High",
            "severity": "Major",
            "assigned_to": "dave@example.com",
            "qa_contact": "qa2@example.com",
            "cc": {
                "add": ["bob@example.com"],
                "remove": ["carol@example.org"]
            },
            "flags": [{
                "name": "needinfo",
                "status": "?",
                "requestee": "erin@example.org",
                "new": true
            }],
            "comment": { "body": "resolved with fix", "is_private": true }
        }),
    )
    .await;

    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.status = Some("RESOLVED".into());
    update.resolution = Some("FIXED".into());
    update.priority = Some("P2 - High".into());
    update.severity = Some("Major".into());
    update.assignee = Some("dave@example.com".into());
    update.qa_contact = Some("qa2@example.com".into());
    update.cc_add = vec!["bob@example.com".into()];
    update.cc_remove = vec!["carol@example.org".into()];
    update.needinfo_set = vec!["erin@example.org".into()];
    update.comment = Some(NewComment {
        private: true,
        ..NewComment::new("resolved with fix")
    });

    adapter(&server).update_bug(&update).await.expect("written");
    server.verify().await;
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn a_comment_alone_is_an_exact_post() {
    let server = mock_server().await;
    expect_post(&server, BUG, json!({ "comment": "Looks good" })).await;

    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.comment = Some(NewComment::new("Looks good"));

    adapter(&server).update_bug(&update).await.expect("written");
    server.verify().await;
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn a_new_needinfo_request_never_replaces_an_existing_one() {
    let server = mock_server().await;
    expect_put(
        &server,
        TWO_ASKED,
        json!({
            "flags": [{
                "name": "needinfo",
                "status": "?",
                "requestee": "dave@example.com",
                "new": true
            }]
        }),
    )
    .await;

    let mut update = BugUpdate::new(BugId::Bugzilla(TWO_ASKED));
    update.needinfo_set = vec!["dave@example.com".into()];

    adapter(&server).update_bug(&update).await.expect("written");
    server.verify().await;
}

#[tokio::test]
async fn clearing_a_needinfo_request_names_its_flag() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "1000002", "bug_needinfo.json").await;
    expect_put(
        &server,
        TWO_ASKED,
        json!({
            "flags": [
                {
                    "name": "needinfo",
                    "status": "?",
                    "requestee": "dave@example.com",
                    "new": true
                },
                { "id": 502, "status": "X" }
            ]
        }),
    )
    .await;

    let mut update = BugUpdate::new(BugId::Bugzilla(TWO_ASKED));
    update.needinfo_set = vec!["dave@example.com".into()];
    update.needinfo_clear = vec!["Carol@Example.org".into()];

    adapter(&server).update_bug(&update).await.expect("written");
    server.verify().await;
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn clearing_a_request_nobody_made_writes_nothing() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "1000002", "bug_needinfo.json").await;
    forbid_writes(&server).await;

    let mut update = BugUpdate::new(BugId::Bugzilla(TWO_ASKED));
    update.needinfo_clear = vec!["dave@example.com".into()];

    let err = adapter(&server).update_bug(&update).await.unwrap_err();
    assert!(matches!(err, AppError::NotFound(_)), "{err}");
    server.verify().await;
}

#[tokio::test]
async fn the_qa_contact_is_read_into_extra() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "1000002", "bug_needinfo.json").await;
    support::mount_recorded(
        &server,
        "bug/1000002/comment",
        "bug_comments.json",
    )
    .await;
    support::mount_recorded(&server, "bug/1000002/history", "bug_history.json")
        .await;
    let bug = adapter(&server)
        .get_bug(&BugId::Bugzilla(TWO_ASKED))
        .await
        .expect("served");
    assert_eq!(
        bug.extra.get(b2p_domain::QA_CONTACT).map(String::as_str),
        Some("qa@example.com")
    );
    assert_eq!(bug.needinfo.len(), 2);
}

// --- Nothing is sent without a confirmed, checked update ------------------

#[tokio::test]
async fn without_an_api_key_no_request_is_sent() {
    let server = mock_server().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let anonymous = BugzillaAdapter::new(rest_url(&server), None);
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.comment = Some(NewComment::new("hello"));

    let err = anonymous.update_bug(&update).await.unwrap_err();
    assert!(matches!(err, AppError::ReadOnly(_)), "{err}");
    server.verify().await;
}

#[tokio::test]
async fn resolved_without_a_resolution_sends_no_request_at_all() {
    let server = mock_server().await;
    let base = Bug::new(
        BugId::Bugzilla(BUG),
        "s",
        b2p_domain::Status::new("NEW", b2p_domain::Openness::Open),
    );
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.status = Some("RESOLVED".into());

    for approval in [Approval::confirmed(), Approval::forced()] {
        let err = use_case(&server)
            .submit(&update, &base, approval)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::InvalidInput(_)), "{err}");
    }
    let received = server.received_requests().await.unwrap_or_default();
    assert!(received.is_empty(), "{} requests sent", received.len());
}

#[tokio::test]
async fn an_unknown_email_sends_no_write() {
    let server = mock_server().await;
    mount_bug(&server).await;
    mount_user(&server, "ghost@example.com", false).await;
    forbid_writes(&server).await;
    let base = base(&server).await;
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.assignee = Some("ghost@example.com".into());

    let outcome = use_case(&server)
        .submit(&update, &base, Approval::confirmed())
        .await
        .expect("checked");

    let UpdateOutcome::BadEmails(checks) = outcome else {
        panic!("written: {outcome:?}");
    };
    assert_eq!(
        checks,
        [("ghost@example.com".to_owned(), EmailStatus::Unknown)]
    );
    server.verify().await;
}

#[tokio::test]
async fn a_bug_changed_meanwhile_sends_no_write() {
    let server = mock_server().await;
    mount_bug(&server).await;
    forbid_writes(&server).await;
    let mut base = base(&server).await;
    base.updated = Some("2024-03-03T09:00:00Z".parse().expect("timestamp"));
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.priority = Some("P1 - Urgent".into());

    let outcome = use_case(&server)
        .submit(&update, &base, Approval::confirmed())
        .await
        .expect("checked");

    assert!(
        matches!(outcome, UpdateOutcome::Collision(_)),
        "{outcome:?}"
    );
    server.verify().await;
}

#[tokio::test]
async fn a_confirmed_update_is_written_exactly_once() {
    let server = mock_server().await;
    mount_bug(&server).await;
    mount_user(&server, "dave@example.com", true).await;
    expect_put(
        &server,
        BUG,
        json!({
            "assigned_to": "dave@example.com",
            "priority": "P1 - Urgent"
        }),
    )
    .await;
    let base = base(&server).await;
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.assignee = Some("dave@example.com".into());
    update.priority = Some("P1 - Urgent".into());

    let outcome = use_case(&server)
        .submit(&update, &base, Approval::confirmed())
        .await
        .expect("written");

    assert!(matches!(outcome, UpdateOutcome::Done(_)), "{outcome:?}");
    server.verify().await;
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn a_reply_to_a_private_comment_is_posted_private() {
    let server = mock_server().await;
    mount_bug(&server).await;
    expect_post(
        &server,
        BUG,
        json!({
            "comment":
                "(In reply to alice@example.com from comment #2)\nDone.",
            "is_private": true
        }),
    )
    .await;
    let base = base(&server).await;
    let private = &base.comments[2];
    assert!(private.private);
    let mut update = BugUpdate::new(BugId::Bugzilla(BUG));
    update.comment = Some(NewComment::reply(private, "Done."));

    let outcome = use_case(&server)
        .submit(&update, &base, Approval::confirmed())
        .await
        .expect("written");

    assert!(matches!(outcome, UpdateOutcome::Done(_)), "{outcome:?}");
    server.verify().await;
}

//! Integration tests for the SUSE Bugzilla adapter against `wiremock`.

mod support;

use b2p_app::contract::{BugTrackerExpectations, check_bug_tracker};
use b2p_app::{AppError, BugTracker, TrackerQuery};
use b2p_bugzilla::BugzillaAdapter;
use b2p_domain::{BugId, BugUpdate, NewComment, Role};
use jiff::civil::Date;
use support::{
    API_KEY, assert_key_sent, mock_server, mount_anonymous, mount_error,
    mount_query, mount_recorded, rest_url,
};

#[tokio::test]
async fn get_bug_fetches_details_comments_and_history() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "1000001", "bug_example.json").await;
    mount_recorded(&server, "bug/1000001/comment", "bug_comments.json").await;
    mount_recorded(&server, "bug/1000001/history", "bug_history.json").await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let bug = adapter
        .get_bug(&BugId::Bugzilla(1_000_001))
        .await
        .expect("successful fetch");

    assert_eq!(bug.id, BugId::Bugzilla(1_000_001));
    assert_eq!(
        bug.summary,
        "curl: crash on HTTP/2 upgrade with an empty Host header"
    );
    assert_eq!(bug.comments.len(), 3);
    assert_eq!(bug.comments[0].number, 0);
    assert!(!bug.comments[0].private);
    assert_eq!(bug.comments[1].replies_to, Some(0));
    assert!(!bug.comments[1].private);
    assert_eq!(bug.comments[2].number, 2);
    assert!(bug.comments[2].private);
    assert_eq!(bug.activity.len(), 1);
    assert_eq!(bug.activity[0].field, "status");
    assert_eq!(bug.deadline, Some(Date::constant(2024, 4, 15)));

    assert_key_sent(&server).await;
}

#[tokio::test]
async fn missing_bug_returns_not_found() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "9999999", "error_not_found.json").await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let err = adapter
        .get_bug(&BugId::Bugzilla(9_999_999))
        .await
        .expect_err("should fail");

    assert!(
        matches!(err, AppError::NotFound(_)),
        "expected NotFound, got {err:?}"
    );
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn unauthorized_bug_returns_unauthorised() {
    let server = mock_server().await;
    mount_query(&server, "bug", "id", "1000099", "error_denied.json").await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let err = adapter
        .get_bug(&BugId::Bugzilla(1_000_099))
        .await
        .expect_err("should fail");

    assert!(
        matches!(err, AppError::Unauthorised(_)),
        "expected Unauthorised, got {err:?}"
    );
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn http_401_or_403_returns_unauthorised() {
    let server = mock_server().await;
    mount_error(&server, "bug", 401, "error_denied.json").await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let err = adapter
        .get_bug(&BugId::Bugzilla(1_000_099))
        .await
        .expect_err("401 should fail");

    assert!(
        matches!(err, AppError::Unauthorised(_)),
        "expected Unauthorised, got {err:?}"
    );

    let server_403 = mock_server().await;
    mount_error(&server_403, "bug", 403, "error_denied.json").await;
    let adapter_403 =
        BugzillaAdapter::new(rest_url(&server_403), Some(API_KEY.into()));
    let err_403 = adapter_403
        .get_bug(&BugId::Bugzilla(1_000_099))
        .await
        .expect_err("403 should fail");

    assert!(
        matches!(err_403, AppError::Unauthorised(_)),
        "expected Unauthorised, got {err_403:?}"
    );
}

#[tokio::test]
async fn anonymous_mode_sends_no_key() {
    let server = mock_server().await;
    mount_anonymous(&server, "bug", "bug_example.json").await;
    mount_anonymous(&server, "bug/1000001/comment", "bug_comments.json").await;
    mount_anonymous(&server, "bug/1000001/history", "bug_history.json").await;

    let adapter = BugzillaAdapter::new(rest_url(&server), None);
    assert!(adapter.is_anonymous());

    let bug = adapter
        .get_bug(&BugId::Bugzilla(1_000_001))
        .await
        .expect("anonymous access to public bug");
    assert_eq!(bug.id, BugId::Bugzilla(1_000_001));

    let reqs = server.received_requests().await.unwrap();
    for req in reqs {
        assert!(!req.headers.contains_key(support::KEY_HEADER));
        assert!(!req.url.query_pairs().any(|(k, _)| k == support::KEY_PARAM));
    }
}

#[tokio::test]
async fn search_by_keywords_queries_summary() {
    let server = mock_server().await;
    mount_query(&server, "bug", "summary", "curl", "bug_example.json").await;
    mount_query(&server, "bug", "summary", "unknown", "search_empty.json")
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Keywords("curl".into()))
        .await
        .expect("keyword search");

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bug.id, BugId::Bugzilla(1_000_001));
    assert!(hits[0].roles.is_empty());

    let empty = adapter
        .search(&TrackerQuery::Keywords("unknown".into()))
        .await
        .expect("empty search");
    assert!(empty.is_empty());

    assert_key_sent(&server).await;
}

#[tokio::test]
async fn search_by_email_merges_roles() {
    let server = mock_server().await;
    mount_query(
        &server,
        "bug",
        "assigned_to",
        "alice@example.com",
        "bug_example.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "creator",
        "alice@example.com",
        "search_empty.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "cc",
        "alice@example.com",
        "search_empty.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "v1",
        "alice@example.com",
        "search_empty.json",
    )
    .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Email("alice@example.com".into()))
        .await
        .expect("email search");

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bug.id, BugId::Bugzilla(1_000_001));
    assert_eq!(hits[0].roles, vec![Role::Assignee]);

    assert_key_sent(&server).await;
}

#[tokio::test]
async fn port_contract_suite_passes() {
    let server = mock_server().await;
    // Known bug
    mount_query(&server, "bug", "id", "1000001", "bug_example.json").await;
    mount_recorded(&server, "bug/1000001/comment", "bug_comments.json").await;
    mount_recorded(&server, "bug/1000001/history", "bug_history.json").await;

    // Missing bug
    mount_query(&server, "bug", "id", "9999999", "error_not_found.json").await;

    // Keyword search
    mount_query(&server, "bug", "summary", "curl", "bug_example.json").await;
    mount_query(&server, "bug", "summary", "nomatch", "search_empty.json")
        .await;

    // Email search
    mount_query(
        &server,
        "bug",
        "assigned_to",
        "alice@example.com",
        "bug_example.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "creator",
        "alice@example.com",
        "search_empty.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "cc",
        "alice@example.com",
        "search_empty.json",
    )
    .await;
    mount_query(
        &server,
        "bug",
        "v1",
        "alice@example.com",
        "search_empty.json",
    )
    .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let expectations = BugTrackerExpectations {
        known_bug: BugId::Bugzilla(1_000_001),
        known_summary:
            "curl: crash on HTTP/2 upgrade with an empty Host header".into(),
        keyword: "curl".into(),
        missing_bug: BugId::Bugzilla(9_999_999),
        unmatched_keyword: "nomatch".into(),
        email: "alice@example.com".into(),
    };

    check_bug_tracker(&adapter, &expectations).await;
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn empty_response_body_on_search_returns_empty_list() {
    let server = mock_server().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/bug"))
        .and(wiremock::matchers::query_param("summary", "nothing"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_bytes(vec![]),
        )
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Keywords("nothing".into()))
        .await
        .expect("empty body should deserialize to empty list");

    assert!(hits.is_empty());
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn http_204_no_content_on_search_returns_empty_list() {
    let server = mock_server().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/bug"))
        .and(wiremock::matchers::query_param("summary", "nocontent"))
        .respond_with(wiremock::ResponseTemplate::new(204))
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Keywords("nocontent".into()))
        .await
        .expect("204 should deserialize to empty list");

    assert!(hits.is_empty());
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn email_search_handles_empty_body_subqueries() {
    let server = mock_server().await;
    mount_query(
        &server,
        "bug",
        "assigned_to",
        "bob@example.com",
        "bug_example.json",
    )
    .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/bug"))
        .and(wiremock::matchers::query_param(
            "creator",
            "bob@example.com",
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_bytes(vec![]),
        )
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/bug"))
        .and(wiremock::matchers::query_param("cc", "bob@example.com"))
        .respond_with(wiremock::ResponseTemplate::new(204))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/bug"))
        .and(wiremock::matchers::query_param("v1", "bob@example.com"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_bytes(vec![]),
        )
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Email("bob@example.com".into()))
        .await
        .expect("email search should succeed despite empty subquery bodies");

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bug.id, BugId::Bugzilla(1_000_001));
    assert_eq!(hits[0].roles, vec![Role::Assignee]);
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn adapter_normalizes_trailing_slash_in_base_url() {
    let server = mock_server().await;
    mount_query(&server, "bug", "summary", "curl", "bug_example.json").await;

    let url_with_slash = format!("{}/", rest_url(&server));
    let adapter = BugzillaAdapter::new(url_with_slash, Some(API_KEY.into()));
    let hits = adapter
        .search(&TrackerQuery::Keywords("curl".into()))
        .await
        .expect("search with trailing slash base URL should succeed");

    assert_eq!(hits.len(), 1);
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn update_bug_posts_comment_when_only_comment_present() {
    let server = mock_server().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/rest/bug/1000001/comment"))
        .and(wiremock::matchers::header(
            support::KEY_HEADER,
            support::API_KEY,
        ))
        .and(wiremock::matchers::query_param(
            support::KEY_PARAM,
            support::API_KEY,
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "id": 42 })),
        )
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let mut update = BugUpdate::new(BugId::Bugzilla(1_000_001));
    update.comment = Some(NewComment::new("Looks good"));

    adapter.update_bug(&update).await.expect("update succeeds");
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn update_bug_puts_fields_and_comment() {
    let server = mock_server().await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/rest/bug/1000001"))
        .and(wiremock::matchers::header(
            support::KEY_HEADER,
            support::API_KEY,
        ))
        .and(wiremock::matchers::query_param(
            support::KEY_PARAM,
            support::API_KEY,
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "bugs": [] })),
        )
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    let mut update = BugUpdate::new(BugId::Bugzilla(1_000_001));
    update.status = Some("RESOLVED".into());
    update.resolution = Some("FIXED".into());
    update.cc_add = vec!["bob@example.com".into()];
    update.needinfo_set = vec!["carol@example.org".into()];
    update.comment = Some(NewComment::new("resolved with fix"));

    adapter.update_bug(&update).await.expect("update succeeds");
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn find_user_detects_known_and_unknown_users() {
    let server = mock_server().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/user"))
        .and(wiremock::matchers::query_param(
            "names",
            "alice@example.com",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "users": [{ "id": 1, "name": "alice@example.com" }]
            }),
        ))
        .mount(&server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/rest/user"))
        .and(wiremock::matchers::query_param(
            "names",
            "ghost@example.com",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "error": true,
                "code": 51,
                "message": "The name ghost does not match any known user."
            }),
        ))
        .mount(&server)
        .await;

    let adapter = BugzillaAdapter::new(rest_url(&server), Some(API_KEY.into()));
    assert!(adapter.find_user("alice@example.com").await.unwrap());
    assert!(!adapter.find_user("ghost@example.com").await.unwrap());
}

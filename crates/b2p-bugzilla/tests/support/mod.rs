//! Helpers for testing the Bugzilla adapter against a `wiremock` server.
//!
//! No test may reach a real Bugzilla: every request goes to a local mock
//! server that answers with an anonymised recorded response from
//! `tests/fixtures/`. See `docs/TESTING.md`.

#![allow(dead_code)]

use std::path::PathBuf;

use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The API key used in tests. Not a secret: it only exists to check that
/// the adapter sends it, and only in the right header.
pub const API_KEY: &str = "test-key-not-a-secret";

/// The header Bugzilla reads the API key from.
pub const KEY_HEADER: &str = "X-BUGZILLA-API-KEY";

/// The query parameter Bugzilla < 5.1.2 reads the API key from.
pub const KEY_PARAM: &str = "api_key";

/// Read a recorded response from `tests/fixtures/`.
pub fn fixture(name: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => panic!("cannot read fixture {}: {e}", file.display()),
    }
}

/// Start a mock server. It is shut down when dropped.
pub async fn mock_server() -> MockServer {
    MockServer::start().await
}

/// Base URL of the REST API on the mock server, like
/// `https://apibugzilla.suse.com/rest/` on the real one.
pub fn rest_url(server: &MockServer) -> String {
    format!("{}/rest", server.uri())
}

/// Answer `GET /rest/<endpoint>` with the recorded `fixture_name`, but only
/// when the request carries [`API_KEY`] in [`KEY_HEADER`]. Any other request
/// gets a 404, so a missing header makes the test fail loudly.
pub async fn mount_recorded(
    server: &MockServer,
    endpoint: &str,
    fixture_name: &str,
) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{endpoint}")))
        .and(header(KEY_HEADER, API_KEY))
        .and(query_param(KEY_PARAM, API_KEY))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(fixture(fixture_name), "application/json"),
        )
        .mount(server)
        .await;
}

/// Answer `GET /rest/<endpoint>?<param>=<value>` with `fixture_name`.
pub async fn mount_query(
    server: &MockServer,
    endpoint: &str,
    param: &str,
    value: &str,
    fixture_name: &str,
) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{endpoint}")))
        .and(query_param(param, value))
        .and(query_param(KEY_PARAM, API_KEY))
        .and(header(KEY_HEADER, API_KEY))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(fixture(fixture_name), "application/json"),
        )
        .mount(server)
        .await;
}

/// Answer `GET /rest/<endpoint>` without requiring the API key header.
pub async fn mount_anonymous(
    server: &MockServer,
    endpoint: &str,
    fixture_name: &str,
) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{endpoint}")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(fixture(fixture_name), "application/json"),
        )
        .mount(server)
        .await;
}

/// Answer with an error response (status and body).
pub async fn mount_error(
    server: &MockServer,
    endpoint: &str,
    status: u16,
    fixture_name: &str,
) {
    Mock::given(method("GET"))
        .and(path(format!("/rest/{endpoint}")))
        .and(header(KEY_HEADER, API_KEY))
        .and(query_param(KEY_PARAM, API_KEY))
        .respond_with(
            ResponseTemplate::new(status)
                .set_body_raw(fixture(fixture_name), "application/json"),
        )
        .mount(server)
        .await;
}

/// Assert that all requests received by the server carried the API key in both
/// the header and query parameter (for Bugzilla < 5.1.2 compatibility).
pub async fn assert_key_sent(server: &MockServer) {
    let received = server.received_requests().await.unwrap_or_default();
    assert!(!received.is_empty(), "the server received no request");
    for req in received {
        let has_header = req
            .headers
            .get(KEY_HEADER)
            .is_some_and(|v| v.as_bytes() == API_KEY.as_bytes());
        assert!(has_header, "missing {KEY_HEADER} header");
        let has_query = req
            .url
            .query_pairs()
            .any(|(k, v)| k == KEY_PARAM && v == API_KEY);
        assert!(
            has_query,
            "missing {KEY_PARAM} query parameter in {}",
            req.url
        );
        let has_accept = req
            .headers
            .get("accept")
            .is_some_and(|v| v.as_bytes() == b"application/json");
        assert!(has_accept, "missing Accept: application/json header");
    }
}

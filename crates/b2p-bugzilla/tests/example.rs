//! Example of an adapter test with `wiremock`.
//!
//! It shows the pattern with a plain HTTP client, since the adapter does
//! not exist yet; Slice 2 replaces the client with the real adapter.

mod support;

use support::{
    API_KEY, KEY_HEADER, assert_key_sent, mock_server, mount_recorded, rest_url,
};

#[tokio::test]
async fn recorded_bug_is_served_when_the_key_is_present() {
    let server = mock_server().await;
    mount_recorded(&server, "bug", "bug_example.json").await;

    let response = reqwest::Client::new()
        .get(format!(
            "{}/bug?id=1000001&api_key={API_KEY}",
            rest_url(&server)
        ))
        .header(KEY_HEADER, API_KEY)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 200);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["bugs"][0]["id"], 1_000_001);
    assert_eq!(body["bugs"][0]["status"], "NEW");
    assert_key_sent(&server).await;
}

#[tokio::test]
async fn a_request_without_the_key_is_refused() {
    let server = mock_server().await;
    mount_recorded(&server, "bug", "bug_example.json").await;

    let response = reqwest::Client::new()
        .get(format!("{}/bug", rest_url(&server)))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 404);
}

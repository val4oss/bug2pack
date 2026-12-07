//! HTTP client and [`b2p_app::BugTracker`] port implementation for
//! SUSE Bugzilla.

use std::fmt;

use async_trait::async_trait;
use b2p_app::{AppError, BugTracker, SearchHit, TrackerQuery};
use b2p_domain::{Bug, BugId, Role};

use crate::dto::{
    BugsResponse, CcUpdateDto, CommentUpdateDto, CommentsResponse,
    ErrorResponse, FlagUpdateDto, HistoryResponse, PostCommentRequest,
    UpdateBugRequest, UserResponse,
};
use crate::mapping::{map_bug, map_comments, map_history};

/// The default REST endpoint for SUSE Bugzilla.
pub const DEFAULT_BASE_URL: &str = "https://apibugzilla.suse.com/rest";

/// The default user-facing name for this tracker instance.
pub const DEFAULT_NAME: &str = "SUSE Bugzilla";

/// HTTP header Bugzilla expects the API key in.
pub const KEY_HEADER: &str = "X-BUGZILLA-API-KEY";

/// Query parameter Bugzilla < 5.1.2 expects the API key in.
pub const KEY_PARAM: &str = "api_key";

/// Name of the Bugzilla flag behind a Needinfo Request.
const NEEDINFO: &str = "needinfo";

/// Adapter connecting to the SUSE Bugzilla REST API.
pub struct BugzillaAdapter {
    name: String,
    base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

impl BugzillaAdapter {
    /// Create a new adapter. If `api_key` is `None`, requests are anonymous.
    #[must_use]
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        Self::with_name(DEFAULT_NAME, base_url, api_key)
    }

    /// Create an adapter with a custom tracker display name.
    #[must_use]
    pub fn with_name(
        name: impl Into<String>,
        base_url: impl Into<String>,
        api_key: Option<String>,
    ) -> Self {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        Self {
            name: name.into(),
            base_url,
            api_key,
            client: reqwest::Client::new(),
        }
    }

    /// Build an adapter for production SUSE Bugzilla.
    #[must_use]
    pub fn default_suse(api_key: Option<String>) -> Self {
        Self::new(DEFAULT_BASE_URL, api_key)
    }

    /// Base URL this adapter talks to.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// True when running without an API key.
    #[must_use]
    pub const fn is_anonymous(&self) -> bool {
        self.api_key.is_none()
    }

    fn request(
        &self,
        method: reqwest::Method,
        endpoint: &str,
    ) -> reqwest::RequestBuilder {
        let base = self.base_url.trim_end_matches('/');
        let path = endpoint.trim_start_matches('/');
        let url = format!("{base}/{path}");
        let mut req = self
            .client
            .request(method, url)
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(key) = &self.api_key {
            // Header is used by Bugzilla >= 5.1.2; query param by < 5.1.2.
            req = req.header(KEY_HEADER, key).query(&[(KEY_PARAM, key)]);
        }
        req
    }

    async fn send_and_parse<T: serde::de::DeserializeOwned + Default>(
        &self,
        req: reqwest::RequestBuilder,
    ) -> Result<T, AppError> {
        let resp = req.send().await.map_err(|e| AppError::Unreachable {
            service: self.name.clone(),
            reason: e.to_string(),
        })?;

        let status = resp.status();
        let body = resp.text().await.map_err(|e| AppError::Unreachable {
            service: self.name.clone(),
            reason: e.to_string(),
        })?;

        // Check for Bugzilla error payloads (even on HTTP 200).
        if let Ok(err) = serde_json::from_str::<ErrorResponse>(&body)
            && err.error
        {
            return Err(self.map_error_dto(err, status.as_u16()));
        }

        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(AppError::Unauthorised(format!(
                "{}: access denied",
                self.name
            )));
        }

        if status.as_u16() == 404 {
            return Err(AppError::NotFound(format!(
                "{}: resource not found",
                self.name
            )));
        }

        if !status.is_success() {
            return Err(AppError::Unreachable {
                service: self.name.clone(),
                reason: format!("HTTP {}", status),
            });
        }

        tracing::debug!(
            status = %status,
            bytes = body.len(),
            "BugzillaAdapter: received HTTP response"
        );

        if body.trim().is_empty() {
            tracing::warn!(
                status = %status,
                "BugzillaAdapter: received empty body from server"
            );
            return Ok(T::default());
        }

        serde_json::from_str::<T>(&body).map_err(|e| AppError::Unreachable {
            service: self.name.clone(),
            reason: format!("invalid response JSON (HTTP {status}): {e}"),
        })
    }

    fn map_error_dto(&self, err: ErrorResponse, status: u16) -> AppError {
        let msg = err.message.unwrap_or_else(|| "unknown error".into());
        // Bugzilla error codes:
        // 51: unknown user
        // 100/101: bug does not exist / invalid bug id
        // 102: access denied
        match err.code {
            Some(51 | 100 | 101) => AppError::NotFound(msg),
            Some(102) => AppError::Unauthorised(msg),
            _ if status == 401 || status == 403 => AppError::Unauthorised(msg),
            _ if status == 404 => AppError::NotFound(msg),
            _ => AppError::Unreachable {
                service: self.name.clone(),
                reason: msg,
            },
        }
    }

    async fn fetch_comments(
        &self,
        id: u64,
    ) -> Result<Vec<b2p_domain::Comment>, AppError> {
        let req =
            self.request(reqwest::Method::GET, &format!("bug/{id}/comment"));
        let resp: CommentsResponse = self.send_and_parse(req).await?;
        let comments = resp
            .bugs
            .into_values()
            .next()
            .map(|b| b.comments)
            .unwrap_or_default();
        Ok(map_comments(comments))
    }

    async fn fetch_history(
        &self,
        id: u64,
    ) -> Result<Vec<b2p_domain::ActivityEntry>, AppError> {
        let req =
            self.request(reqwest::Method::GET, &format!("bug/{id}/history"));
        let resp: HistoryResponse = self.send_and_parse(req).await?;
        let history = resp
            .bugs
            .into_iter()
            .next()
            .map(|b| b.history)
            .unwrap_or_default();
        Ok(map_history(history))
    }

    async fn search_field(
        &self,
        field: &str,
        value: &str,
        status: Option<&b2p_domain::StatusFilter>,
    ) -> Result<Vec<crate::dto::BugDto>, AppError> {
        tracing::debug!(
            field = field,
            value = value,
            status = ?status,
            "BugzillaAdapter: querying field"
        );
        let mut query_params: Vec<(&str, &str)> = vec![(field, value)];

        // Add status filter using shorthand params (field=value), which
        // coexist cleanly with the person field. Avoids Bugzilla's fN/oN/vN
        // triplet indexing issues where missing f1 causes f2+ to be dropped.
        if let Some(status_filter) = status {
            match status_filter {
                // Bugzilla REST docs: resolution is only set when a bug is
                // closed; open bugs have an empty resolution ("---").
                b2p_domain::StatusFilter::Open => {
                    query_params.push(("resolution", "---"));
                }
                // REST docs list "status" as the search parameter; these are
                // the closed statuses from mapping.rs.
                b2p_domain::StatusFilter::Closed => {
                    query_params.push(("status", "RESOLVED"));
                    query_params.push(("status", "VERIFIED"));
                    query_params.push(("status", "CLOSED"));
                }
                b2p_domain::StatusFilter::All => {}
            }
        }

        let req = self
            .request(reqwest::Method::GET, "bug")
            .query(&query_params);
        let resp: BugsResponse = self.send_and_parse(req).await?;
        tracing::debug!(
            field = field,
            value = value,
            count = resp.bugs.len(),
            "BugzillaAdapter: field query returned"
        );
        Ok(resp.bugs)
    }

    async fn search_flag_requestee(
        &self,
        email: &str,
        status: Option<&b2p_domain::StatusFilter>,
    ) -> Result<Vec<crate::dto::BugDto>, AppError> {
        tracing::debug!(
            email = email,
            status = ?status,
            "BugzillaAdapter: querying flag requestee"
        );
        let mut query_params: Vec<(&str, &str)> =
            vec![("requestees.login_name", email)];

        // Add status filter if present.
        if let Some(status_filter) = status {
            match status_filter {
                // Bugzilla REST docs: resolution is only set when a bug is
                // closed; open bugs have an empty resolution ("---").
                b2p_domain::StatusFilter::Open => {
                    query_params.push(("resolution", "---"));
                }
                // REST docs list "status" as the search parameter; these are
                // the closed statuses from mapping.rs.
                b2p_domain::StatusFilter::Closed => {
                    query_params.push(("status", "RESOLVED"));
                    query_params.push(("status", "VERIFIED"));
                    query_params.push(("status", "CLOSED"));
                }
                b2p_domain::StatusFilter::All => {}
            }
        }

        let req = self
            .request(reqwest::Method::GET, "bug")
            .query(&query_params);
        let resp: BugsResponse = self.send_and_parse(req).await?;
        tracing::debug!(
            email = email,
            count = resp.bugs.len(),
            "BugzillaAdapter: flag requestee returned"
        );
        Ok(resp.bugs)
    }

    /// The flag changes for the Needinfo Requests of `update`.
    ///
    /// Bugzilla changes the only flag of a name when no `id` is given, so
    /// each new request is sent with `new: true`, and each cleared one with
    /// the `id` of the flag asking that person, read from the Bug first. A
    /// person without a Needinfo Request stops the update before anything
    /// is written.
    async fn needinfo_flags(
        &self,
        num: u64,
        update: &b2p_domain::BugUpdate,
    ) -> Result<Vec<FlagUpdateDto>, AppError> {
        let mut flags: Vec<FlagUpdateDto> = update
            .needinfo_set
            .iter()
            .map(|email| FlagUpdateDto {
                name: Some(NEEDINFO.into()),
                status: "?".into(),
                requestee: Some(email.clone()),
                new: Some(true),
                ..Default::default()
            })
            .collect();
        if update.needinfo_clear.is_empty() {
            return Ok(flags);
        }
        let req = self
            .request(reqwest::Method::GET, "bug")
            .query(&[("id", num.to_string())]);
        let resp: BugsResponse = self.send_and_parse(req).await?;
        let current = resp
            .bugs
            .into_iter()
            .next()
            .ok_or_else(|| AppError::NotFound(format!("bsc#{num}")))?;
        for email in &update.needinfo_clear {
            let ids: Vec<u64> = current
                .flags
                .iter()
                .filter(|f| {
                    f.name.eq_ignore_ascii_case(NEEDINFO)
                        && f.status == "?"
                        && f.requestee
                            .as_deref()
                            .is_some_and(|r| r.eq_ignore_ascii_case(email))
                })
                .filter_map(|f| f.id)
                .collect();
            if ids.is_empty() {
                return Err(AppError::NotFound(format!(
                    "Needinfo Request for {email} on bsc#{num}"
                )));
            }
            flags.extend(ids.into_iter().map(|id| FlagUpdateDto {
                id: Some(id),
                status: "X".into(),
                ..Default::default()
            }));
        }
        Ok(flags)
    }
}

impl fmt::Debug for BugzillaAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BugzillaAdapter")
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[async_trait]
impl BugTracker for BugzillaAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    async fn search(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        tracing::debug!(query = ?query, "BugzillaAdapter: search starting");
        match query {
            TrackerQuery::Keywords(keywords) => {
                let bugs = self.search_field("summary", keywords, None).await?;
                let hits: Vec<SearchHit> = bugs
                    .into_iter()
                    .map(|b| SearchHit {
                        bug: map_bug(b),
                        roles: Vec::new(),
                    })
                    .collect();
                tracing::debug!(
                    keywords = keywords,
                    count = hits.len(),
                    "BugzillaAdapter: keywords search done"
                );
                Ok(hits)
            }
            TrackerQuery::Email(email) => {
                let req = self.request(reqwest::Method::GET, "bug").query(&[
                    ("j_top", "OR"),
                    ("f1", "assigned_to"),
                    ("o1", "equals"),
                    ("v1", email.as_str()),
                    ("f2", "reporter"),
                    ("o2", "equals"),
                    ("v2", email.as_str()),
                    ("f3", "cc"),
                    ("o3", "equals"),
                    ("v3", email.as_str()),
                    ("f4", "requestees.login_name"),
                    ("o4", "equals"),
                    ("v4", email.as_str()),
                ]);
                let resp: BugsResponse = self.send_and_parse(req).await?;
                let hits: Vec<SearchHit> = resp
                    .bugs
                    .into_iter()
                    .map(|dto| {
                        let bug = map_bug(dto);
                        let roles = roles_of(&bug, email);
                        SearchHit { bug, roles }
                    })
                    .collect();
                tracing::debug!(
                    email = email,
                    count = hits.len(),
                    "BugzillaAdapter: single-request email search done"
                );
                Ok(hits)
            }
            TrackerQuery::Role {
                role,
                email,
                status,
            } => {
                let (bugs, matched_role) = match role {
                    Role::Assignee => (
                        self.search_field(
                            "assigned_to",
                            email,
                            status.as_ref(),
                        )
                        .await?,
                        Role::Assignee,
                    ),
                    Role::Reporter => (
                        self.search_field("creator", email, status.as_ref())
                            .await?,
                        Role::Reporter,
                    ),
                    Role::Cc => (
                        self.search_field("cc", email, status.as_ref()).await?,
                        Role::Cc,
                    ),
                    Role::Needinfo => (
                        self.search_flag_requestee(email, status.as_ref())
                            .await?,
                        Role::Needinfo,
                    ),
                };
                let res: Vec<SearchHit> = bugs
                    .into_iter()
                    .map(|b| SearchHit {
                        bug: map_bug(b),
                        roles: vec![matched_role],
                    })
                    .collect();
                tracing::debug!(
                    role = ?role,
                    email = email,
                    hits = res.len(),
                    "BugzillaAdapter: single role search done"
                );
                Ok(res)
            }
        }
    }

    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError> {
        let BugId::Bugzilla(num) = id else {
            return Err(AppError::NotFound(id.to_string()));
        };
        tracing::debug!(id = %id, "BugzillaAdapter: get_bug starting");

        let req = self
            .request(reqwest::Method::GET, "bug")
            .query(&[("id", num.to_string())]);
        let resp: BugsResponse = self.send_and_parse(req).await?;

        let bug_dto = resp
            .bugs
            .into_iter()
            .next()
            .ok_or_else(|| AppError::NotFound(format!("bsc#{num}")))?;

        let (comments, activity) = tokio::try_join!(
            self.fetch_comments(*num),
            self.fetch_history(*num),
        )?;

        let mut bug = map_bug(bug_dto);
        bug.comments = comments;
        bug.activity = activity;
        tracing::debug!(
            id = %id,
            comments = bug.comments.len(),
            activity = bug.activity.len(),
            "BugzillaAdapter: get_bug done"
        );
        Ok(bug)
    }

    async fn update_bug(
        &self,
        update: &b2p_domain::BugUpdate,
    ) -> Result<(), AppError> {
        let BugId::Bugzilla(num) = update.bug else {
            return Err(AppError::NotFound(format!(
                "{} only handles Bugzilla bugs",
                self.name
            )));
        };
        tracing::debug!(
            id = %update.bug,
            "BugzillaAdapter: update_bug starting"
        );
        if self.is_anonymous() {
            return Err(AppError::ReadOnly(format!(
                "{}: no API key",
                self.name
            )));
        }

        let has_fields = update.status.is_some()
            || update.resolution.is_some()
            || update.priority.is_some()
            || update.severity.is_some()
            || update.assignee.is_some()
            || update.qa_contact.is_some()
            || !update.cc_add.is_empty()
            || !update.cc_remove.is_empty()
            || !update.needinfo_set.is_empty()
            || !update.needinfo_clear.is_empty();

        if !has_fields {
            if let Some(c) = &update.comment {
                let post_body = PostCommentRequest {
                    comment: c.text.clone(),
                    is_private: c.private.then_some(true),
                };
                let req = self
                    .request(
                        reqwest::Method::POST,
                        &format!("bug/{num}/comment"),
                    )
                    .json(&post_body);
                let _: serde_json::Value = self.send_and_parse(req).await?;
            }
            return Ok(());
        }

        let mut req_body = UpdateBugRequest {
            status: update.status.clone(),
            resolution: update.resolution.clone(),
            priority: update.priority.clone(),
            severity: update.severity.clone(),
            assigned_to: update.assignee.clone(),
            qa_contact: update.qa_contact.clone(),
            ..Default::default()
        };
        if !update.cc_add.is_empty() || !update.cc_remove.is_empty() {
            req_body.cc = Some(CcUpdateDto {
                add: update.cc_add.clone(),
                remove: update.cc_remove.clone(),
            });
        }
        req_body.flags = self.needinfo_flags(num, update).await?;
        if let Some(c) = &update.comment {
            req_body.comment = Some(CommentUpdateDto {
                body: c.text.clone(),
                is_private: c.private.then_some(true),
            });
        }

        let req = self
            .request(reqwest::Method::PUT, &format!("bug/{num}"))
            .json(&req_body);
        let _: serde_json::Value = self.send_and_parse(req).await?;
        Ok(())
    }

    async fn find_user(&self, email: &str) -> Result<bool, AppError> {
        let req = self
            .request(reqwest::Method::GET, "user")
            .query(&[("names", email)]);
        let resp: Result<UserResponse, AppError> =
            self.send_and_parse(req).await;
        match resp {
            Ok(user_resp) => {
                let found = user_resp.users.iter().any(|u| {
                    u.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(email))
                });
                Ok(found)
            }
            Err(AppError::NotFound(_)) => Ok(false),
            Err(e) => {
                if let AppError::Unreachable { reason, .. } = &e
                    && reason.to_ascii_lowercase().contains("does not match")
                {
                    Ok(false)
                } else {
                    Err(e)
                }
            }
        }
    }
}

/// The Roles `email` plays on a [`Bug`], ignoring case.
fn roles_of(bug: &Bug, email: &str) -> Vec<Role> {
    let is = |s: &str| s.eq_ignore_ascii_case(email);
    let mut roles = Vec::new();
    if bug.assignee.as_deref().is_some_and(is) {
        roles.push(Role::Assignee);
    }
    if bug.reporter.as_deref().is_some_and(is) {
        roles.push(Role::Reporter);
    }
    if bug.cc.iter().any(|c| is(c)) {
        roles.push(Role::Cc);
    }
    if bug.needinfo.iter().any(|n| is(&n.requestee)) {
        roles.push(Role::Needinfo);
    }
    roles
}

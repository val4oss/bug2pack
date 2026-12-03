//! HTTP client and [`b2p_app::BugTracker`] port implementation for
//! SUSE Bugzilla.

use std::collections::{BTreeMap, BTreeSet};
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

        if body.trim().is_empty() {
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
    ) -> Result<Vec<crate::dto::BugDto>, AppError> {
        let req = self
            .request(reqwest::Method::GET, "bug")
            .query(&[(field, value)]);
        let resp: BugsResponse = self.send_and_parse(req).await?;
        Ok(resp.bugs)
    }

    async fn search_flag_requestee(
        &self,
        email: &str,
    ) -> Result<Vec<crate::dto::BugDto>, AppError> {
        let req = self.request(reqwest::Method::GET, "bug").query(&[
            ("f1", "requestees.login_name"),
            ("o1", "equals"),
            ("v1", email),
        ]);
        let resp: BugsResponse = self.send_and_parse(req).await?;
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
        match query {
            TrackerQuery::Keywords(keywords) => {
                let bugs = self.search_field("summary", keywords).await?;
                Ok(bugs
                    .into_iter()
                    .map(|b| SearchHit {
                        bug: map_bug(b),
                        roles: Vec::new(),
                    })
                    .collect())
            }
            TrackerQuery::Email(email) => {
                let (assignee, reporter, cc, needinfo) = tokio::try_join!(
                    self.search_field("assigned_to", email),
                    self.search_field("creator", email),
                    self.search_field("cc", email),
                    self.search_flag_requestee(email),
                )?;

                let mut hits: BTreeMap<u64, (Bug, BTreeSet<Role>)> =
                    BTreeMap::new();

                for b in assignee {
                    let id = b.id;
                    let entry = hits
                        .entry(id)
                        .or_insert_with(|| (map_bug(b), BTreeSet::new()));
                    entry.1.insert(Role::Assignee);
                }
                for b in reporter {
                    let id = b.id;
                    let entry = hits
                        .entry(id)
                        .or_insert_with(|| (map_bug(b), BTreeSet::new()));
                    entry.1.insert(Role::Reporter);
                }
                for b in cc {
                    let id = b.id;
                    let entry = hits
                        .entry(id)
                        .or_insert_with(|| (map_bug(b), BTreeSet::new()));
                    entry.1.insert(Role::Cc);
                }
                for b in needinfo {
                    let id = b.id;
                    let entry = hits
                        .entry(id)
                        .or_insert_with(|| (map_bug(b), BTreeSet::new()));
                    entry.1.insert(Role::Needinfo);
                }

                Ok(hits
                    .into_values()
                    .map(|(bug, roles)| SearchHit {
                        bug,
                        roles: roles.into_iter().collect(),
                    })
                    .collect())
            }
        }
    }

    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError> {
        let BugId::Bugzilla(num) = id else {
            return Err(AppError::NotFound(id.to_string()));
        };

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

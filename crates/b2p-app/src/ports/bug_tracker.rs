use async_trait::async_trait;
use b2p_domain::{Bug, BugId, BugUpdate, Role, StatusFilter};
use serde::{Deserialize, Serialize};

use crate::AppError;

/// What a Bug Tracker can be asked to search for.
///
/// A Bug ID is not here on purpose: it is fetched with
/// [`BugTracker::get_bug`], so a tracker never has to handle it in search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerQuery {
    /// Bugs where this person is assignee, reporter, in CC or has a
    /// Needinfo Request.
    Email(String),
    /// Bugs where this person has a specific Role.
    Role {
        /// The role required.
        role: Role,
        /// The email address.
        email: String,
        /// Optional status filter to push down to the tracker.
        status: Option<StatusFilter>,
    },
    /// Full-text search on the summary.
    Keywords(String),
}

/// A Bug found by a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    /// The Bug, with list-level data (Comments and Activity may be empty).
    pub bug: Bug,
    /// The Roles that matched; empty for keyword searches.
    pub roles: Vec<Role>,
}

/// A Bug Tracker instance. One implementation per Bug ID prefix.
#[async_trait]
pub trait BugTracker: Send + Sync {
    /// Name of this instance, for the status bar and error messages.
    fn name(&self) -> &str;

    /// Search the tracker.
    ///
    /// # Errors
    ///
    /// [`AppError::Unreachable`] or [`AppError::Unauthorised`] when the
    /// tracker cannot answer.
    async fn search(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError>;

    /// Fetch one Bug with its Comments and Activity.
    ///
    /// # Errors
    ///
    /// [`AppError::NotFound`] when the Bug does not exist or is hidden,
    /// plus the errors of [`BugTracker::search`].
    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError>;

    /// Fetch one Bug, bypassing any cache.
    ///
    /// Default implementation delegates to [`BugTracker::get_bug`].
    async fn get_bug_fresh(&self, id: &BugId) -> Result<Bug, AppError> {
        self.get_bug(id).await
    }

    /// Search the tracker, bypassing any cache.
    ///
    /// Default implementation delegates to [`BugTracker::search`].
    async fn search_fresh(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        self.search(query).await
    }

    /// Write `update` to the tracker: fields, CC, Needinfo Requests and the
    /// Comment, in one request.
    ///
    /// The caller has already validated the update and obtained the
    /// Maintainer's confirmation; the adapter only sends it.
    ///
    /// # Errors
    ///
    /// [`AppError::ReadOnly`] without credentials,
    /// [`AppError::Unsupported`] when the tracker cannot be written to,
    /// plus the errors of [`BugTracker::search`].
    async fn update_bug(&self, update: &BugUpdate) -> Result<(), AppError> {
        let _ = update;
        Err(AppError::Unsupported(format!(
            "{} cannot update Bugs",
            self.name()
        )))
    }

    /// Whether `email` is a known user of the tracker.
    ///
    /// # Errors
    ///
    /// [`AppError::Unsupported`] when the tracker cannot tell, plus the
    /// errors of [`BugTracker::search`].
    async fn find_user(&self, email: &str) -> Result<bool, AppError> {
        let _ = email;
        Err(AppError::Unsupported(format!(
            "{} cannot look users up",
            self.name()
        )))
    }
}

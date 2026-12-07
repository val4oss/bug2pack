//! Read-only use cases of Slice 1: [`GetBug`] and [`SearchBugs`].

use std::sync::Arc;

use b2p_domain::{Bug, BugId, SearchQuery, Tracker};

use crate::{
    AnnotationStore, AppError, SearchHit, TrackerQuery, TrackerRegistry,
};

/// Fetch one Bug from the Bug Tracker its Bug ID names.
#[derive(Clone)]
pub struct GetBug {
    registry: Arc<TrackerRegistry>,
}

impl GetBug {
    /// Build the use case over a registry.
    #[must_use]
    pub const fn new(registry: Arc<TrackerRegistry>) -> Self {
        Self { registry }
    }

    /// Fetch the Bug.
    ///
    /// # Errors
    ///
    /// [`AppError::NoTracker`] when no Bug Tracker handles the prefix,
    /// otherwise whatever the Bug Tracker returns.
    pub async fn execute(&self, id: &BugId) -> Result<Bug, AppError> {
        self.registry.get(id.tracker())?.get_bug(id).await
    }

    /// Fetch the Bug, bypassing any cache.
    ///
    /// # Errors
    ///
    /// [`AppError::NoTracker`] when no Bug Tracker handles the prefix,
    /// otherwise whatever the Bug Tracker returns.
    pub async fn execute_fresh(&self, id: &BugId) -> Result<Bug, AppError> {
        self.registry.get(id.tracker())?.get_bug_fresh(id).await
    }
}

/// The result of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchOutcome {
    /// The input was a Bug ID: the Bug itself, ready to open.
    Bug(Box<Bug>),
    /// The input was an email or keywords: a list of Bugs.
    Hits(SearchHits),
}

/// Bugs found by an email or keyword search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHits {
    /// Bugs from every Bug Tracker that answered.
    pub hits: Vec<SearchHit>,
    /// Bug Trackers that failed; the others still answered.
    pub unavailable: Vec<(Tracker, AppError)>,
}

/// Search by Bug ID, email or keywords, as typed in the search box.
#[derive(Clone)]
pub struct SearchBugs {
    registry: Arc<TrackerRegistry>,
    get_bug: GetBug,
    default_tracker: Tracker,
    annotations: Option<Arc<dyn AnnotationStore>>,
}

impl SearchBugs {
    /// Build the use case. `default_tracker` gives a meaning to a bare
    /// number such as `123456`.
    #[must_use]
    pub fn new(
        registry: Arc<TrackerRegistry>,
        default_tracker: Tracker,
    ) -> Self {
        Self {
            get_bug: GetBug::new(Arc::clone(&registry)),
            registry,
            default_tracker,
            annotations: None,
        }
    }

    /// Attach an [`AnnotationStore`] to record typed searches.
    #[must_use]
    pub fn with_annotations(
        mut self,
        annotations: Arc<dyn AnnotationStore>,
    ) -> Self {
        self.annotations = Some(annotations);
        self
    }

    /// Classify `input` and run the matching search.
    ///
    /// # Errors
    ///
    /// - [`AppError::InvalidInput`] for a blank input;
    /// - [`AppError::NoTrackerConfigured`] when there is nothing to ask;
    /// - the first Bug Tracker error when every Bug Tracker fails (when only
    ///   some fail, they are listed in [`SearchHits::unavailable`]).
    pub async fn execute(
        &self,
        input: &str,
    ) -> Result<SearchOutcome, AppError> {
        self.execute_internal(input, false).await
    }

    /// Classify `input` and run the matching search, bypassing any cache.
    ///
    /// # Errors
    ///
    /// Same as [`SearchBugs::execute`].
    pub async fn execute_fresh(
        &self,
        input: &str,
    ) -> Result<SearchOutcome, AppError> {
        self.execute_internal(input, true).await
    }

    /// Run a structured [`SearchQuery`].
    ///
    /// # Errors
    ///
    /// Same as [`SearchBugs::execute`].
    pub async fn execute_query(
        &self,
        query: &SearchQuery,
    ) -> Result<SearchOutcome, AppError> {
        self.execute_query_internal(query, false).await
    }

    /// Run a structured [`SearchQuery`], bypassing any cache.
    ///
    /// # Errors
    ///
    /// Same as [`SearchBugs::execute`].
    pub async fn execute_query_fresh(
        &self,
        query: &SearchQuery,
    ) -> Result<SearchOutcome, AppError> {
        self.execute_query_internal(query, true).await
    }

    async fn execute_internal(
        &self,
        input: &str,
        fresh: bool,
    ) -> Result<SearchOutcome, AppError> {
        let query = SearchQuery::classify(input, self.default_tracker)
            .ok_or_else(|| {
                AppError::InvalidInput("the search is empty".into())
            })?;
        tracing::debug!(
            input = input,
            classified = ?query,
            fresh = fresh,
            "SearchBugs: starting search"
        );
        self.execute_query_internal(&query, fresh).await
    }

    async fn execute_query_internal(
        &self,
        query: &SearchQuery,
        fresh: bool,
    ) -> Result<SearchOutcome, AppError> {
        tracing::debug!(
            query = ?query,
            fresh = fresh,
            "SearchBugs: executing query"
        );
        match query {
            SearchQuery::BugId(id) => {
                let bug = if fresh {
                    self.get_bug.execute_fresh(id).await?
                } else {
                    self.get_bug.execute(id).await?
                };
                Ok(SearchOutcome::Bug(Box::new(bug)))
            }
            SearchQuery::Email(email) => {
                let tq = TrackerQuery::Email(email.clone());
                self.fan_out(&tq, fresh).await
            }
            SearchQuery::Role {
                role,
                email,
                status,
            } => {
                let tq = TrackerQuery::Role {
                    role: *role,
                    email: email.clone(),
                    status: *status,
                };
                let outcome = self.fan_out(&tq, fresh).await?;
                match outcome {
                    SearchOutcome::Hits(mut found) => {
                        let before = found.hits.len();
                        found.hits.retain(|hit| hit.roles.contains(role));
                        tracing::debug!(
                            role = ?role,
                            before = before,
                            after = found.hits.len(),
                            "SearchBugs: role filter applied"
                        );
                        Ok(SearchOutcome::Hits(found))
                    }
                    other => Ok(other),
                }
            }
            SearchQuery::Keywords(words) => {
                let tq = TrackerQuery::Keywords(words.clone());
                self.fan_out(&tq, fresh).await
            }
        }
    }

    /// Ask every Bug Tracker and merge the answers.
    async fn fan_out(
        &self,
        query: &TrackerQuery,
        fresh: bool,
    ) -> Result<SearchOutcome, AppError> {
        if self.registry.is_empty() {
            return Err(AppError::NoTrackerConfigured);
        }
        tracing::debug!(
            query = ?query,
            fresh = fresh,
            "SearchBugs: fanning out to trackers"
        );
        let mut hits = Vec::new();
        let mut unavailable = Vec::new();
        let mut answered = false;
        for (kind, tracker) in self.registry.iter() {
            let res = if fresh {
                tracker.search_fresh(query).await
            } else {
                tracker.search(query).await
            };
            match res {
                Ok(found) => {
                    answered = true;
                    tracing::debug!(
                        tracker = %kind,
                        hits = found.len(),
                        "SearchBugs: tracker answered"
                    );
                    hits.extend(found);
                }
                Err(e) => {
                    tracing::debug!(
                        tracker = %kind,
                        error = %e,
                        "SearchBugs: tracker failed"
                    );
                    unavailable.push((kind, e));
                }
            }
        }
        if !answered && let Some((_, first)) = unavailable.first() {
            return Err(first.clone());
        }
        tracing::debug!(
            total_hits = hits.len(),
            unavailable = unavailable.len(),
            "SearchBugs: fan_out completed"
        );
        Ok(SearchOutcome::Hits(SearchHits { hits, unavailable }))
    }
}

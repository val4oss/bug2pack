//! Use cases: [`GetBug`], [`SearchBugs`] and [`TrackPackage`].

use std::sync::Arc;

use b2p_domain::{
    Bug, BugId, Codestream, Package, SearchQuery, StatusFilter, Tracker,
};

use crate::{
    AnnotationStore, AppError, BuildServiceRegistry, SearchHit, TrackerQuery,
    TrackerRegistry,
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
    /// - [`AppError::NotFound`] when an email or Bug ID is not found;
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
                self.verify_user(email).await?;
                let tq = TrackerQuery::Email(email.clone());
                self.fan_out(&tq, fresh).await
            }
            SearchQuery::Role {
                role,
                email,
                status,
            } => {
                self.verify_user(email).await?;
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
                        if let Some(s) = status {
                            match s {
                                StatusFilter::All => {}
                                StatusFilter::Open => {
                                    found
                                        .hits
                                        .retain(|h| h.bug.status.is_open());
                                }
                                StatusFilter::Closed => {
                                    found
                                        .hits
                                        .retain(|h| !h.bug.status.is_open());
                                }
                            }
                        }
                        tracing::debug!(
                            role = ?role,
                            status = ?status,
                            before = before,
                            after = found.hits.len(),
                            "SearchBugs: role and status filter applied"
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

    /// Check whether `email` is known to at least one configured Bug Tracker
    /// that supports looking users up.
    ///
    /// # Errors
    ///
    /// - [`AppError::NoTrackerConfigured`] when no Bug Tracker is registered;
    /// - [`AppError::NotFound`] when the email is not known to any tracker;
    /// - the first tracker error (e.g. [`AppError::Unreachable`]) when all
    ///   trackers that support lookup fail.
    async fn verify_user(&self, email: &str) -> Result<(), AppError> {
        let email = email.trim();
        if self.registry.is_empty() {
            return Err(AppError::NoTrackerConfigured);
        }
        tracing::debug!(email = email, "SearchBugs: verifying user existence");
        let mut any_known = false;
        let mut any_checked = false;
        let mut unavailable = Vec::new();
        for (kind, tracker) in self.registry.iter() {
            match tracker.find_user(email).await {
                Ok(true) => {
                    any_known = true;
                    any_checked = true;
                    break;
                }
                Ok(false) => {
                    any_checked = true;
                }
                Err(AppError::Unsupported(_)) => {}
                Err(e) => {
                    unavailable.push((kind, e));
                }
            }
        }
        if any_known {
            return Ok(());
        }
        if any_checked {
            return Err(AppError::NotFound(email.to_string()));
        }
        if let Some((_, first)) = unavailable.first() {
            return Err(first.clone());
        }
        Ok(())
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

/// Add a Package to the Tracked Packages of the Maintainer.
///
/// A Tracked Package is a Package the Maintainer follows although no Bug
/// links it, so it is listed in the Packages view like the ones that do.
/// A typo would become a row that never loads, so the Package is only
/// tracked once a configured Codestream has it.
#[derive(Clone)]
pub struct TrackPackage {
    services: Arc<BuildServiceRegistry>,
    annotations: Arc<dyn AnnotationStore>,
}

impl TrackPackage {
    /// Build the use case over the Build Services and the annotations.
    #[must_use]
    pub fn new(
        services: Arc<BuildServiceRegistry>,
        annotations: Arc<dyn AnnotationStore>,
    ) -> Self {
        Self {
            services,
            annotations,
        }
    }

    /// Track `package`, after checking the configured Codestreams.
    ///
    /// Every Codestream is asked in order and the first that has the
    /// Package ends the search: that one is returned. A Codestream that
    /// cannot be read is skipped, so one unreachable instance does not stop
    /// the others; if none had the Package, the error of the first
    /// unreachable Codestream is returned when there was one, so the
    /// Maintainer learns why the check could not finish.
    ///
    /// # Errors
    ///
    /// [`AppError::InvalidInput`] when no Codestream is configured,
    /// [`AppError::NotFound`] when no Codestream has the Package, or the
    /// error of an unreachable Build Service.
    pub async fn execute(
        &self,
        package: &Package,
        codestreams: &[Codestream],
    ) -> Result<Codestream, AppError> {
        if codestreams.is_empty() {
            return Err(AppError::InvalidInput(
                "no Codestream is configured to check the Package against"
                    .into(),
            ));
        }

        let mut checked: Vec<String> = Vec::new();
        let mut unreachable: Option<AppError> = None;
        for codestream in codestreams {
            checked.push(format!(
                "{}:{}",
                codestream.instance, codestream.project
            ));
            let service = match self.services.get(&codestream.instance) {
                Ok(service) => service,
                Err(e) => {
                    unreachable.get_or_insert(e);
                    continue;
                }
            };
            match service.package_version(package, codestream).await {
                Ok(_) => {
                    self.annotations.add_tracked_package(package).await?;
                    return Ok(codestream.clone());
                }
                Err(AppError::NotFound(_)) => {}
                Err(e) => {
                    unreachable.get_or_insert(e);
                }
            }
        }

        if let Some(e) = unreachable {
            return Err(e);
        }
        Err(AppError::NotFound(format!(
            "{package} (checked {})",
            checked.join(", ")
        )))
    }
}

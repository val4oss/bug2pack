use async_trait::async_trait;
use b2p_app::{AppError, BugTracker, SearchHit, TrackerQuery};
use std::sync::{Arc, Mutex};

use b2p_domain::{
    Bug, BugId, BugUpdate, Comment, NeedinfoRequest, Openness, Role, Status,
    StatusFilter,
};
use jiff::Timestamp;

use crate::Faults;
use crate::fixtures::{self, BugFixtures, FixtureError};

/// A Bug Tracker holding its Bugs in memory.
#[derive(Debug, Clone)]
pub struct FakeBugTracker {
    name: String,
    bugs: Arc<Mutex<Vec<Bug>>>,
    unavailable: Vec<BugId>,
    faults: Faults,
    writes: Arc<Mutex<Vec<BugUpdate>>>,
    read_only: bool,
    extra_users: Vec<String>,
}

impl FakeBugTracker {
    /// A tracker serving `bugs`; Bugs in `unavailable` answer `Unauthorised`
    /// (like private Bugs) and are never listed.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        bugs: Vec<Bug>,
        unavailable: Vec<BugId>,
    ) -> Self {
        Self {
            name: name.into(),
            bugs: Arc::new(Mutex::new(bugs)),
            unavailable,
            faults: Faults::default(),
            writes: Arc::default(),
            read_only: false,
            extra_users: Vec::new(),
        }
    }

    /// Make every write fail like an anonymous session.
    #[must_use]
    pub const fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Declare more known users than the people found on the Bugs.
    #[must_use]
    pub fn with_users(mut self, users: &[&str]) -> Self {
        self.extra_users
            .extend(users.iter().map(|u| (*u).to_owned()));
        self
    }

    /// The updates written so far, oldest first.
    #[must_use]
    pub fn writes(&self) -> Vec<BugUpdate> {
        crate::lock(&self.writes).clone()
    }

    /// Change a Bug behind the application's back, like another person
    /// editing it.
    pub fn edit(&self, id: &BugId, change: impl FnOnce(&mut Bug)) {
        if let Some(bug) =
            crate::lock(&self.bugs).iter_mut().find(|b| &b.id == id)
        {
            change(bug);
        }
    }

    /// A tracker loaded from a JSON fixture (see `fixtures/bugs.json`).
    ///
    /// # Errors
    ///
    /// [`FixtureError`] when the JSON is not valid domain data.
    pub fn from_json(
        name: impl Into<String>,
        json: &str,
    ) -> Result<Self, FixtureError> {
        let f: BugFixtures = fixtures::parse(json)?;
        Ok(Self::new(name, f.bugs, f.unavailable))
    }

    /// A tracker with the bundled fixtures: 30 anonymised Bugs.
    #[must_use]
    #[allow(clippy::expect_used, reason = "embedded data, covered by a test")]
    pub fn bundled() -> Self {
        Self::from_json("fake bugzilla", fixtures::BUGS_JSON)
            .expect("bundled bugs.json is valid")
    }

    /// Handle to inject latency or failures.
    #[must_use]
    pub const fn faults(&self) -> &Faults {
        &self.faults
    }
}

/// The Roles `email` plays in `bug`, ignoring case.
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

/// What a list endpoint returns: the Bug without Comments and Activity.
fn list_level(bug: &Bug) -> Bug {
    Bug {
        comments: Vec::new(),
        activity: Vec::new(),
        ..bug.clone()
    }
}

#[async_trait]
impl BugTracker for FakeBugTracker {
    fn name(&self) -> &str {
        &self.name
    }

    async fn search(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        self.faults.gate().await?;
        let hits = match query {
            TrackerQuery::Email(email) => crate::lock(&self.bugs)
                .iter()
                .filter_map(|bug| {
                    let roles = roles_of(bug, email.trim());
                    (!roles.is_empty()).then(|| SearchHit {
                        bug: list_level(bug),
                        roles,
                    })
                })
                .collect(),
            TrackerQuery::Role {
                role,
                email,
                status,
            } => crate::lock(&self.bugs)
                .iter()
                .filter(|bug| match status {
                    Some(StatusFilter::Open) => bug.status.is_open(),
                    Some(StatusFilter::Closed) => !bug.status.is_open(),
                    _ => true,
                })
                .filter_map(|bug| {
                    let roles = roles_of(bug, email.trim());
                    roles.contains(role).then(|| SearchHit {
                        bug: list_level(bug),
                        roles,
                    })
                })
                .collect(),
            TrackerQuery::Keywords(words) => {
                let words: Vec<String> =
                    words.split_whitespace().map(str::to_lowercase).collect();
                crate::lock(&self.bugs)
                    .iter()
                    .filter(|bug| {
                        let summary = bug.summary.to_lowercase();
                        words.iter().all(|w| summary.contains(w.as_str()))
                    })
                    .map(|bug| SearchHit {
                        bug: list_level(bug),
                        roles: Vec::new(),
                    })
                    .collect()
            }
        };
        Ok(hits)
    }

    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError> {
        self.faults.gate().await?;
        if self.unavailable.contains(id) {
            return Err(AppError::Unauthorised(format!("{id} is private")));
        }
        crate::lock(&self.bugs)
            .iter()
            .find(|bug| &bug.id == id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(id.to_string()))
    }

    async fn update_bug(&self, update: &BugUpdate) -> Result<(), AppError> {
        self.faults.gate().await?;
        if self.read_only {
            return Err(AppError::ReadOnly(self.name.clone()));
        }
        let mut bugs = crate::lock(&self.bugs);
        let bug = bugs
            .iter_mut()
            .find(|b| b.id == update.bug)
            .ok_or_else(|| AppError::NotFound(update.bug.to_string()))?;
        apply(bug, update);
        crate::lock(&self.writes).push(update.clone());
        Ok(())
    }

    async fn find_user(&self, email: &str) -> Result<bool, AppError> {
        self.faults.gate().await?;
        let email = email.trim();
        let known = |s: &str| s.eq_ignore_ascii_case(email);
        Ok(self.extra_users.iter().any(|u| known(u))
            || crate::lock(&self.bugs).iter().any(|bug| {
                bug.assignee.as_deref().is_some_and(known)
                    || bug.reporter.as_deref().is_some_and(known)
                    || bug.cc.iter().any(|c| known(c))
                    || bug.needinfo.iter().any(|n| known(&n.requestee))
            }))
    }
}

/// Apply `update` to `bug` the way a Bugzilla would.
fn apply(bug: &mut Bug, update: &BugUpdate) {
    if let Some(native) = &update.status {
        let upper = native.to_ascii_uppercase();
        let openness = if matches!(upper.as_str(), "RESOLVED" | "VERIFIED") {
            Openness::Closed
        } else {
            Openness::Open
        };
        bug.status = Status::new(upper, openness);
        bug.resolution.clone_from(&update.resolution);
    }
    if update.assignee.is_some() {
        bug.assignee.clone_from(&update.assignee);
    }
    if update.priority.is_some() {
        bug.priority.clone_from(&update.priority);
    }
    if update.severity.is_some() {
        bug.severity.clone_from(&update.severity);
    }
    bug.cc.retain(|c| !update.cc_remove.contains(c));
    for add in &update.cc_add {
        if !bug.cc.contains(add) {
            bug.cc.push(add.clone());
        }
    }
    let now = Timestamp::now();
    bug.needinfo
        .retain(|n| !update.needinfo_clear.contains(&n.requestee));
    for who in &update.needinfo_set {
        bug.needinfo.push(NeedinfoRequest {
            requestee: who.clone(),
            requester: "you@example.com".into(),
            date: now,
        });
    }
    if let Some(c) = &update.comment {
        let number = bug.comments.iter().map(|c| c.number).max().unwrap_or(0);
        bug.comments.push(Comment {
            number: number + 1,
            author: "you@example.com".into(),
            date: now,
            text: c.text.clone(),
            private: c.private,
            replies_to: c.replies_to,
        });
    }
    bug.updated = Some(now);
}

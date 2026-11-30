use async_trait::async_trait;
use b2p_app::{AppError, BugTracker, SearchHit, TrackerQuery};
use b2p_domain::{Bug, BugId, Role};

use crate::Faults;
use crate::fixtures::{self, BugFixtures, FixtureError};

/// A Bug Tracker holding its Bugs in memory.
#[derive(Debug, Clone)]
pub struct FakeBugTracker {
    name: String,
    bugs: Vec<Bug>,
    unavailable: Vec<BugId>,
    faults: Faults,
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
            bugs,
            unavailable,
            faults: Faults::default(),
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
            TrackerQuery::Email(email) => self
                .bugs
                .iter()
                .filter_map(|bug| {
                    let roles = roles_of(bug, email.trim());
                    (!roles.is_empty()).then(|| SearchHit {
                        bug: list_level(bug),
                        roles,
                    })
                })
                .collect(),
            TrackerQuery::Keywords(words) => {
                let words: Vec<String> =
                    words.split_whitespace().map(str::to_lowercase).collect();
                self.bugs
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
        self.bugs
            .iter()
            .find(|bug| &bug.id == id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(id.to_string()))
    }
}

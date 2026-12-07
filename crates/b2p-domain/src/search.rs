//! [`SearchQuery`], [`SavedSearch`] and [`RecentSearch`].

use serde::{Deserialize, Serialize};

use crate::{BugId, Role, RoleFilter, StatusFilter, Tracker};

/// What the search box input means, detected automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchQuery {
    /// A Bug ID: opens that Bug directly.
    BugId(BugId),
    /// An email: Bugs where the person is assignee, reporter, in CC or has
    /// a Needinfo Request.
    Email(String),
    /// Bugs where the person has a specific Role (e.g. built-in searches).
    Role {
        /// The role required.
        role: Role,
        /// The email address.
        email: String,
        /// Optional status filter to push down to the tracker.
        status: Option<StatusFilter>,
    },
    /// Anything else: full-text search on the summary.
    Keywords(String),
}

impl SearchQuery {
    /// Classify the search box input; `None` when it is blank.
    ///
    /// Order: a valid Bug ID (a bare number uses `default`), then anything
    /// containing `@` as an email, then keywords.
    #[must_use]
    pub fn classify(input: &str, default: Tracker) -> Option<Self> {
        let input = input.trim();
        if input.is_empty() {
            return None;
        }
        if let Ok(id) = BugId::parse_with_default(input, default) {
            return Some(Self::BugId(id));
        }
        if input.contains('@') {
            return Some(Self::Email(input.into()));
        }
        Some(Self::Keywords(input.into()))
    }
}

/// A named query sent to a Bug Tracker; it decides which Bugs are fetched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearch {
    /// Name shown to the Maintainer; Groups refer to it.
    pub name: String,
    /// The query.
    pub query: SearchQuery,
}

impl SavedSearch {
    /// Create a new [`SavedSearch`].
    #[must_use]
    pub fn new(name: impl Into<String>, query: SearchQuery) -> Self {
        Self {
            name: name.into(),
            query,
        }
    }
}

/// A recent search query remembering the input text and active filters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentSearch {
    /// The search text (e.g. Bug ID, email, or keywords).
    pub text: String,
    /// The role filter when searching by email.
    pub role: RoleFilter,
    /// The status openness filter.
    pub status: StatusFilter,
}

impl RecentSearch {
    /// Create a new recent search.
    #[must_use]
    pub fn new(
        text: impl Into<String>,
        role: RoleFilter,
        status: StatusFilter,
    ) -> Self {
        Self {
            text: text.into(),
            role,
            status,
        }
    }

    /// Format this search into a query string for display and storage.
    ///
    /// If role is `All` and status is `All`, returns just `text`.
    /// Otherwise appends `(qualifiers)`.
    #[must_use]
    pub fn to_query_string(&self) -> String {
        let mut qualifiers = Vec::new();
        match self.status {
            StatusFilter::All => {}
            StatusFilter::Open => qualifiers.push("open"),
            StatusFilter::Closed => qualifiers.push("closed"),
        }
        match self.role {
            RoleFilter::All => {}
            RoleFilter::Role(role) => qualifiers.push(match role {
                Role::Assignee => "assignee",
                Role::Reporter => "reporter",
                Role::Cc => "cc",
                Role::Needinfo => "needinfo",
            }),
        }
        if qualifiers.is_empty() {
            self.text.clone()
        } else {
            format!("{} ({})", self.text, qualifiers.join(", "))
        }
    }

    /// Parse a query string, extracting any trailing `(...)` qualifiers.
    #[must_use]
    pub fn parse(s: &str) -> Self {
        let s = s.trim();
        if let Some(open_idx) =
            s.rfind('(').filter(|&i| i > 0 && s.ends_with(')'))
        {
            let text = s[..open_idx].trim();
            let inner = &s[open_idx + 1..s.len() - 1];
            let mut role = RoleFilter::All;
            let mut status = StatusFilter::All;
            let mut valid = true;
            let mut count = 0;

            for part in inner.split(',') {
                let p = part.trim().to_lowercase();
                match p.as_str() {
                    "open" | "status:open" => {
                        status = StatusFilter::Open;
                        count += 1;
                    }
                    "closed" | "close" | "status:closed" => {
                        status = StatusFilter::Closed;
                        count += 1;
                    }
                    "all" | "status:all" | "role:all" => {
                        count += 1;
                    }
                    "assignee" | "role:assignee" => {
                        role = RoleFilter::Role(Role::Assignee);
                        count += 1;
                    }
                    "reporter" | "role:reporter" => {
                        role = RoleFilter::Role(Role::Reporter);
                        count += 1;
                    }
                    "cc" | "role:cc" => {
                        role = RoleFilter::Role(Role::Cc);
                        count += 1;
                    }
                    "needinfo" | "role:needinfo" => {
                        role = RoleFilter::Role(Role::Needinfo);
                        count += 1;
                    }
                    _ => {
                        valid = false;
                        break;
                    }
                }
            }

            if valid && count > 0 && !text.is_empty() {
                return Self {
                    text: text.to_owned(),
                    role,
                    status,
                };
            }
        }

        Self {
            text: s.to_owned(),
            role: RoleFilter::All,
            status: StatusFilter::All,
        }
    }
}

impl std::fmt::Display for RecentSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_query_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify(s: &str) -> Option<SearchQuery> {
        SearchQuery::classify(s, Tracker::Bugzilla)
    }

    #[test]
    fn detects_bug_ids() {
        for s in ["bsc#1", "boo#1", "bnc#1", "1", "jsc#PED-1", "gh#a/b#2"] {
            assert!(matches!(classify(s), Some(SearchQuery::BugId(_))), "{s}");
        }
        assert_eq!(
            classify(" 42 "),
            Some(SearchQuery::BugId(BugId::Bugzilla(42)))
        );
    }

    #[test]
    fn detects_emails() {
        assert_eq!(
            classify("jane@example.com"),
            Some(SearchQuery::Email("jane@example.com".into()))
        );
    }

    #[test]
    fn everything_else_is_keywords() {
        assert_eq!(
            classify("curl crash"),
            Some(SearchQuery::Keywords("curl crash".into()))
        );
        assert_eq!(
            classify("bsc#abc"),
            Some(SearchQuery::Keywords("bsc#abc".into()))
        );
        assert_eq!(classify("0"), Some(SearchQuery::Keywords("0".into())));
    }

    #[test]
    fn blank_input_is_nothing() {
        assert_eq!(classify(""), None);
        assert_eq!(classify("   "), None);
    }

    #[test]
    fn recent_search_formats_and_parses() {
        let plain =
            RecentSearch::new("curl", RoleFilter::All, StatusFilter::All);
        assert_eq!(plain.to_query_string(), "curl");
        assert_eq!(RecentSearch::parse("curl"), plain);

        let email_with_filters = RecentSearch::new(
            "alice@example.com",
            RoleFilter::Role(Role::Assignee),
            StatusFilter::Open,
        );
        assert_eq!(
            email_with_filters.to_query_string(),
            "alice@example.com (open, assignee)"
        );
        assert_eq!(
            RecentSearch::parse("alice@example.com (open, assignee)"),
            email_with_filters
        );

        let with_role_only = RecentSearch::new(
            "alice@example.com",
            RoleFilter::Role(Role::Cc),
            StatusFilter::All,
        );
        assert_eq!(with_role_only.to_query_string(), "alice@example.com (cc)");
        assert_eq!(
            RecentSearch::parse("alice@example.com (cc)"),
            with_role_only
        );

        let with_status_only = RecentSearch::new(
            "curl crash",
            RoleFilter::All,
            StatusFilter::Closed,
        );
        assert_eq!(with_status_only.to_query_string(), "curl crash (closed)");
        assert_eq!(
            RecentSearch::parse("curl crash (closed)"),
            with_status_only
        );

        // Parentheses not matching any qualifier are kept as part of text.
        let non_filter = RecentSearch::parse("bug (not a filter)");
        assert_eq!(non_filter.text, "bug (not a filter)");
        assert_eq!(non_filter.role, RoleFilter::All);
        assert_eq!(non_filter.status, StatusFilter::All);
    }
}

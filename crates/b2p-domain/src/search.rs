//! [`SearchQuery`] and [`SavedSearch`].

use serde::{Deserialize, Serialize};

use crate::{BugId, Role, Tracker};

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
}

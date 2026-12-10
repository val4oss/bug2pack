//! [`Group`]: a named set of Bugs filled automatically by a Rule.

use crate::Rule;
use crate::rule::Candidate;

/// A named set of Bugs filled automatically by a [`Rule`].
///
/// Candidates come from Saved Searches and from Bugs carrying an
/// Annotation; choosing them is the application layer's job. A Bug may
/// belong to several Groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Name shown to the Maintainer.
    pub name: String,
    /// Membership condition.
    pub rule: Rule,
    /// Names of the Saved Searches feeding the Group; `None` means all.
    pub from: Option<Vec<String>>,
}

impl Group {
    /// Does the candidate belong to this Group according to its Rule?
    #[must_use]
    pub fn matches(&self, candidate: &Candidate<'_>) -> bool {
        self.rule.evaluate(candidate)
    }

    /// May Bugs found by the Saved Search `name` feed this Group?
    #[must_use]
    pub fn accepts_source(&self, name: &str) -> bool {
        self.from.as_ref().is_none_or(|from| {
            from.iter().any(|f| f.eq_ignore_ascii_case(name))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bug, BugId, Openness, Status};

    fn group(from: Option<Vec<&str>>) -> Group {
        Group {
            name: "CVE".into(),
            rule: r#"summary ~ "^VUL-0: CVE" and open"#.parse().unwrap(),
            from: from.map(|v| v.into_iter().map(String::from).collect()),
        }
    }

    #[test]
    fn membership_follows_the_rule() {
        let open = Bug::new(
            BugId::Bugzilla(1),
            "VUL-0: CVE-2024-1234: curl: overflow",
            Status::new("NEW", Openness::Open),
        );
        let mut closed = open.clone();
        closed.status = Status::new("RESOLVED", Openness::Closed);
        let g = group(None);
        let cand = |bug| Candidate {
            bug,
            tags: &[],
            packages: &[],
        };
        assert!(g.matches(&cand(&open)));
        assert!(!g.matches(&cand(&closed)));
    }

    #[test]
    fn from_restricts_the_sources() {
        assert!(group(None).accepts_source("anything"));
        let g = group(Some(vec!["Assigned to me"]));
        assert!(g.accepts_source("Assigned to me"));
        assert!(g.accepts_source("assigned to me"));
        assert!(!g.accepts_source("CC'd"));
    }
}

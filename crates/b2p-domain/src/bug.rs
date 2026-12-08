//! [`Bug`] and the records attached to it.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{BugId, Cve, Status};

/// A message posted on a Bug, optionally replying to an earlier Comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    /// Position of the Comment in the Bug (Bugzilla's `comment #N`).
    pub number: u32,
    /// Who wrote it.
    pub author: String,
    /// When it was posted.
    pub date: Timestamp,
    /// The text.
    pub text: String,
    /// Visible only to a restricted group on the Bug Tracker.
    pub private: bool,
    /// The [`number`](Self::number) of the Comment this one answers.
    pub replies_to: Option<u32>,
}

/// A request, recorded on a Bug, asking a specific person for information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedinfoRequest {
    /// The person asked.
    pub requestee: String,
    /// Who asked.
    pub requester: String,
    /// When it was asked.
    pub date: Timestamp,
}

/// One field change in the Activity of a Bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityEntry {
    /// Who made the change.
    pub who: String,
    /// When.
    pub when: Timestamp,
    /// The field that changed.
    pub field: String,
    /// Value before (empty when the field was unset).
    pub old: String,
    /// Value after (empty when the field was cleared).
    pub new: String,
}

/// A Bug: the common core shared by all Bug Trackers.
///
/// Fields a tracker does not have are `None` or empty. Tracker-specific
/// fields go in [`extra`](Self::extra): views show them, use cases do not
/// interpret them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bug {
    /// Identity, and the key of every Annotation.
    pub id: BugId,
    /// One-line title.
    pub summary: String,
    /// Workflow Status.
    pub status: Status,
    /// How a Closed Bug was resolved, in the tracker's words.
    pub resolution: Option<String>,
    /// Priority, in the tracker's words.
    pub priority: Option<String>,
    /// Severity, in the tracker's words.
    pub severity: Option<String>,
    /// Person in charge.
    pub assignee: Option<String>,
    /// Person who opened the Bug.
    pub reporter: Option<String>,
    /// Creation time.
    pub created: Option<Timestamp>,
    /// Last change time.
    pub updated: Option<Timestamp>,
    /// Deadline date, when the tracker records one.
    #[serde(default)]
    pub deadline: Option<Date>,
    /// People following the Bug.
    #[serde(default)]
    pub cc: Vec<String>,
    /// CVEs tracked by the Bug.
    #[serde(default)]
    pub cves: Vec<Cve>,
    /// Open requests for information.
    #[serde(default)]
    pub needinfo: Vec<NeedinfoRequest>,
    /// All Comments, oldest first.
    #[serde(default)]
    pub comments: Vec<Comment>,
    /// Field changes, oldest first.
    #[serde(default)]
    pub activity: Vec<ActivityEntry>,
    /// Tracker-specific fields (Bugzilla product, GitHub labels, ...).
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
    /// Whether this data is stale because the tracker could not be reached.
    #[serde(default)]
    pub stale: bool,
}

impl Bug {
    /// A Bug with only the mandatory fields; everything else empty.
    #[must_use]
    pub fn new(id: BugId, summary: impl Into<String>, status: Status) -> Self {
        Self {
            id,
            summary: summary.into(),
            status,
            resolution: None,
            priority: None,
            severity: None,
            assignee: None,
            reporter: None,
            created: None,
            updated: None,
            deadline: None,
            cc: Vec::new(),
            cves: Vec::new(),
            needinfo: Vec::new(),
            comments: Vec::new(),
            activity: Vec::new(),
            extra: BTreeMap::new(),
            stale: false,
        }
    }

    /// Whether any comment on this Bug is marked private.
    #[must_use]
    pub fn has_private_comments(&self) -> bool {
        self.comments.iter().any(|c| c.private)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Openness;

    #[test]
    fn a_minimal_json_bug_loads_with_defaults() {
        let json = r#"{
            "id": "boo#7",
            "summary": "crash",
            "status": {"native": "NEW", "openness": "open"}
        }"#;
        let bug: Bug = serde_json::from_str(json).unwrap();
        assert_eq!(bug.id, BugId::Bugzilla(7));
        assert_eq!(bug.status, Status::new("NEW", Openness::Open));
        assert!(bug.comments.is_empty() && bug.assignee.is_none());
    }

    #[test]
    fn a_bug_survives_a_json_round_trip() {
        let mut bug = Bug::new(
            BugId::Bugzilla(1),
            "Zażółć gęślą jaźń",
            Status::new("RESOLVED", Openness::Closed),
        );
        bug.cves = vec!["CVE-2024-1234".parse().unwrap()];
        bug.created = Some(Timestamp::UNIX_EPOCH);
        bug.deadline = Some(Date::constant(2024, 4, 15));
        let json = serde_json::to_string(&bug).unwrap();
        assert!(json.contains(r#""deadline":"2024-04-15""#));
        assert_eq!(serde_json::from_str::<Bug>(&json).unwrap(), bug);
    }

    #[test]
    fn invalid_ids_are_rejected_when_loading() {
        let json = r#"{"id": "nope", "summary": "x",
            "status": {"native": "NEW", "openness": "open"}}"#;
        let err = serde_json::from_str::<Bug>(json).unwrap_err();
        assert!(err.to_string().contains("missing `#`"), "{err}");
    }

    #[test]
    fn detects_presence_of_private_comments() {
        let mut bug = Bug::new(
            BugId::Bugzilla(1),
            "crash",
            Status::new("NEW", Openness::Open),
        );
        assert!(!bug.has_private_comments());
        bug.comments.push(Comment {
            number: 1,
            author: "alice@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: "secret info".into(),
            private: true,
            replies_to: None,
        });
        assert!(bug.has_private_comments());
    }
}

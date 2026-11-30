//! [`Bug`] and the records attached to it.

use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::{BugId, Cve, Status};

/// A message posted on a Bug, optionally replying to an earlier Comment.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedinfoRequest {
    /// The person asked.
    pub requestee: String,
    /// Who asked.
    pub requester: String,
    /// When it was asked.
    pub date: Timestamp,
}

/// One field change in the Activity of a Bug.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// People following the Bug.
    pub cc: Vec<String>,
    /// CVEs tracked by the Bug.
    pub cves: Vec<Cve>,
    /// Open requests for information.
    pub needinfo: Vec<NeedinfoRequest>,
    /// All Comments, oldest first.
    pub comments: Vec<Comment>,
    /// Field changes, oldest first.
    pub activity: Vec<ActivityEntry>,
    /// Tracker-specific fields (Bugzilla product, GitHub labels, ...).
    pub extra: BTreeMap<String, String>,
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
            cc: Vec::new(),
            cves: Vec::new(),
            needinfo: Vec::new(),
            comments: Vec::new(),
            activity: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

//! [`BugUpdate`]: a change the Maintainer wants to write to a Bug.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Bug, BugId, Comment};

/// The Status that needs a Resolution.
const RESOLVED: &str = "RESOLVED";

/// The key of [`Bug::extra`] holding the QA contact, for the trackers that
/// have one. [`BugUpdate::qa_contact`] changes it.
pub const QA_CONTACT: &str = "qa_contact";

/// How an unset value is shown in a summary.
const NONE: &str = "(none)";

/// A Comment to post on a Bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewComment {
    /// The text, reply marker included.
    pub text: String,
    /// Visible only to a restricted group on the Bug Tracker.
    pub private: bool,
    /// The number of the Comment this one answers.
    pub replies_to: Option<u32>,
}

impl NewComment {
    /// A public Comment that answers nothing.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            private: false,
            replies_to: None,
        }
    }

    /// A Reply to `to`, starting with the Bugzilla reply marker
    /// `(In reply to X from comment #N)`.
    ///
    /// A Reply to a Private Comment is private; the Maintainer must make it
    /// public explicitly.
    #[must_use]
    pub fn reply(to: &Comment, text: &str) -> Self {
        let clean = strip_reply_markers(text);
        Self {
            text: format!(
                "(In reply to {} from comment #{})\n{clean}",
                to.author, to.number
            ),
            private: to.private,
            replies_to: Some(to.number),
        }
    }
}

/// Strip leading `(In reply to ... comment #N)` markers from comment text.
#[must_use]
pub fn strip_reply_markers(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim_start();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("(in reply to ")
            && let Some(close_idx) = trimmed.find(')')
            && lower[..close_idx].contains("comment #")
        {
            let rest = &trimmed[close_idx + 1..];
            if let Some(newline_idx) = rest.find('\n') {
                text = &rest[newline_idx + 1..];
                continue;
            }
            text = "";
            break;
        }
        break;
    }
    text.trim_start_matches('\n')
}

/// Why a [`BugUpdate`] cannot be sent.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UpdateError {
    /// Nothing would change.
    #[error("nothing to update")]
    Empty,
    /// The Status becomes RESOLVED without a Resolution.
    #[error("a Resolution is required to resolve a Bug")]
    ResolutionRequired,
    /// A Resolution is given for a Status that does not take one.
    #[error("a Resolution only goes with the RESOLVED Status")]
    ResolutionNotAllowed,
    /// A field is set to blank text.
    #[error("{0} cannot be blank")]
    Blank(&'static str),
    /// A person field does not hold an email address.
    #[error("`{0}` is not an email address")]
    NotAnEmail(String),
}

/// The changes to write to one Bug: fields, CC, Needinfo Requests and a
/// Comment. A field left `None` is not touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BugUpdate {
    /// The Bug to change.
    pub bug: BugId,
    /// New Status, in the tracker's words.
    pub status: Option<String>,
    /// Resolution, with a Status of RESOLVED.
    pub resolution: Option<String>,
    /// New assignee.
    pub assignee: Option<String>,
    /// New QA contact.
    pub qa_contact: Option<String>,
    /// New priority.
    pub priority: Option<String>,
    /// New severity.
    pub severity: Option<String>,
    /// People to add to CC.
    pub cc_add: Vec<String>,
    /// People to remove from CC.
    pub cc_remove: Vec<String>,
    /// People to ask for information.
    pub needinfo_set: Vec<String>,
    /// People whose Needinfo Request is cleared.
    pub needinfo_clear: Vec<String>,
    /// A Comment to post.
    pub comment: Option<NewComment>,
}

impl BugUpdate {
    /// An update of `bug` that changes nothing yet.
    #[must_use]
    pub const fn new(bug: BugId) -> Self {
        Self {
            bug,
            status: None,
            resolution: None,
            assignee: None,
            qa_contact: None,
            priority: None,
            severity: None,
            cc_add: Vec::new(),
            cc_remove: Vec::new(),
            needinfo_set: Vec::new(),
            needinfo_clear: Vec::new(),
            comment: None,
        }
    }

    /// Whether the update changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.resolution.is_none()
            && self.assignee.is_none()
            && self.qa_contact.is_none()
            && self.priority.is_none()
            && self.severity.is_none()
            && self.cc_add.is_empty()
            && self.cc_remove.is_empty()
            && self.needinfo_set.is_empty()
            && self.needinfo_clear.is_empty()
            && self.comment.is_none()
    }

    /// Every email the update writes, to be checked against the tracker
    /// before the update is sent. Removals are not checked: the Maintainer
    /// may need to remove an account that no longer exists.
    #[must_use]
    pub fn emails_to_check(&self) -> Vec<&str> {
        let mut emails: Vec<&str> = [&self.assignee, &self.qa_contact]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        emails.extend(self.cc_add.iter().map(String::as_str));
        emails.extend(self.needinfo_set.iter().map(String::as_str));
        emails.sort_unstable();
        emails.dedup();
        emails
    }

    /// Check the update is consistent, without asking any tracker.
    ///
    /// # Errors
    ///
    /// The first [`UpdateError`] found.
    pub fn validate(&self) -> Result<(), UpdateError> {
        if self.is_empty() {
            return Err(UpdateError::Empty);
        }
        let resolved = self
            .status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(RESOLVED));
        match (&self.resolution, resolved) {
            (None, true) => return Err(UpdateError::ResolutionRequired),
            (Some(_), false) => return Err(UpdateError::ResolutionNotAllowed),
            _ => {}
        }
        let fields = [
            ("status", &self.status),
            ("resolution", &self.resolution),
            ("priority", &self.priority),
            ("severity", &self.severity),
        ];
        for (name, value) in fields {
            if value.as_deref().is_some_and(|v| v.trim().is_empty()) {
                return Err(UpdateError::Blank(name));
            }
        }
        if self
            .comment
            .as_ref()
            .is_some_and(|c| c.text.trim().is_empty())
        {
            return Err(UpdateError::Blank("comment"));
        }
        for email in self.emails_to_check() {
            if !is_email(email) {
                return Err(UpdateError::NotAnEmail(email.to_owned()));
            }
        }
        Ok(())
    }

    /// One line per change, for the confirmation shown before a write.
    /// Fields read `name: old → new`, with their value in `base`, the Bug
    /// as it was when editing started.
    #[must_use]
    pub fn summary(&self, base: &Bug) -> Vec<String> {
        let mut lines = Vec::new();
        let mut field =
            |name: &str, old: Option<&str>, value: &Option<String>| {
                if let Some(v) = value {
                    let old = old.filter(|o| !o.is_empty()).unwrap_or(NONE);
                    lines.push(format!("{name}: {old} → {v}"));
                }
            };
        field("status", Some(base.status.native()), &self.status);
        field("resolution", base.resolution.as_deref(), &self.resolution);
        field("assignee", base.assignee.as_deref(), &self.assignee);
        field(
            "qa_contact",
            base.extra.get(QA_CONTACT).map(String::as_str),
            &self.qa_contact,
        );
        field("priority", base.priority.as_deref(), &self.priority);
        field("severity", base.severity.as_deref(), &self.severity);
        let mut list = |label: &str, people: &[String]| {
            if !people.is_empty() {
                lines.push(format!("{label}: {}", people.join(", ")));
            }
        };
        list("add to CC", &self.cc_add);
        list("remove from CC", &self.cc_remove);
        list("ask for needinfo", &self.needinfo_set);
        list("clear needinfo", &self.needinfo_clear);
        if let Some(c) = &self.comment {
            let kind = if c.private { "private" } else { "public" };
            lines.push(format!("{kind} comment ({} characters)", c.text.len()));
        }
        lines
    }
}

/// A light check: something before and after one `@`, no spaces.
fn is_email(s: &str) -> bool {
    s.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !s.contains(char::is_whitespace)
            && !domain.contains('@')
    })
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;

    fn update() -> BugUpdate {
        BugUpdate::new(BugId::Bugzilla(1))
    }

    #[test]
    fn an_empty_update_is_refused() {
        assert_eq!(update().validate(), Err(UpdateError::Empty));
    }

    #[test]
    fn resolved_needs_a_resolution() {
        let mut u = update();
        u.status = Some("RESOLVED".into());
        assert_eq!(u.validate(), Err(UpdateError::ResolutionRequired));
        u.resolution = Some("FIXED".into());
        assert_eq!(u.validate(), Ok(()));
    }

    #[test]
    fn a_resolution_without_resolved_is_refused() {
        let mut u = update();
        u.status = Some("NEW".into());
        u.resolution = Some("FIXED".into());
        assert_eq!(u.validate(), Err(UpdateError::ResolutionNotAllowed));
        let mut u = update();
        u.resolution = Some("FIXED".into());
        assert_eq!(u.validate(), Err(UpdateError::ResolutionNotAllowed));
    }

    #[test]
    fn blank_values_and_bad_emails_are_refused() {
        let mut u = update();
        u.priority = Some("  ".into());
        assert_eq!(u.validate(), Err(UpdateError::Blank("priority")));
        let mut u = update();
        u.assignee = Some("nobody".into());
        assert_eq!(u.validate(), Err(UpdateError::NotAnEmail("nobody".into())));
        let mut u = update();
        u.comment = Some(NewComment::new("  \n"));
        assert_eq!(u.validate(), Err(UpdateError::Blank("comment")));
    }

    #[test]
    fn emails_to_check_lists_what_is_written_once() {
        let mut u = update();
        u.assignee = Some("a@example.com".into());
        u.cc_add = vec!["a@example.com".into(), "b@example.com".into()];
        u.cc_remove = vec!["gone@example.com".into()];
        u.needinfo_set = vec!["c@example.com".into()];
        assert_eq!(
            u.emails_to_check(),
            ["a@example.com", "b@example.com", "c@example.com"]
        );
    }

    #[test]
    fn a_reply_to_a_private_comment_is_private() {
        let comment = Comment {
            number: 3,
            author: "jane@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: "secret".into(),
            private: true,
            replies_to: None,
        };
        let reply = NewComment::reply(&comment, "thanks");
        assert!(reply.private);
        assert_eq!(reply.replies_to, Some(3));
        assert_eq!(
            reply.text,
            "(In reply to jane@example.com from comment #3)\nthanks"
        );
        let public = Comment {
            private: false,
            ..comment
        };
        assert!(!NewComment::reply(&public, "x").private);
    }

    #[test]
    fn reply_markers_are_never_duplicated() {
        let comment = Comment {
            number: 3,
            author: "jane@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: "secret".into(),
            private: true,
            replies_to: None,
        };
        let text_with_marker =
            "(In reply to jane@example.com from comment #3)\nthanks";
        let reply = NewComment::reply(&comment, text_with_marker);
        assert_eq!(
            reply.text,
            "(In reply to jane@example.com from comment #3)\nthanks"
        );

        let double_marker = "(In reply to a from comment #1)\n\
            (In reply to b from comment #2)\nthanks";
        let reply2 = NewComment::reply(&comment, double_marker);
        assert_eq!(
            reply2.text,
            "(In reply to jane@example.com from comment #3)\nthanks"
        );
    }

    #[test]
    fn strip_reply_markers_handles_various_formats() {
        assert_eq!(strip_reply_markers("hello"), "hello");
        assert_eq!(
            strip_reply_markers(
                "(In reply to user from comment #1)\nactual body"
            ),
            "actual body"
        );
        assert_eq!(
            strip_reply_markers(
                "(in reply to comment #5)\n\
                 (In reply to x from comment #2)\nbody"
            ),
            "body"
        );
        assert_eq!(
            strip_reply_markers("(In reply to user from comment #1)"),
            ""
        );
        assert_eq!(
            strip_reply_markers("(in reply to your question)\nstill here"),
            "(in reply to your question)\nstill here"
        );
    }

    #[test]
    fn the_summary_lists_every_change_from_its_old_value() {
        let mut base = Bug::new(
            BugId::Bugzilla(1),
            "s",
            crate::Status::new("IN_PROGRESS", crate::Openness::Open),
        );
        base.priority = Some("P3 - Medium".into());
        base.extra
            .insert(QA_CONTACT.into(), "qa@example.com".into());
        let mut u = update();
        u.status = Some("RESOLVED".into());
        u.resolution = Some("FIXED".into());
        u.qa_contact = Some("qa2@example.com".into());
        u.priority = Some("P1 - Urgent".into());
        u.cc_add = vec!["a@example.com".into()];
        u.comment = Some(NewComment::new("done"));
        assert_eq!(
            u.summary(&base),
            [
                "status: IN_PROGRESS → RESOLVED",
                "resolution: (none) → FIXED",
                "qa_contact: qa@example.com → qa2@example.com",
                "priority: P3 - Medium → P1 - Urgent",
                "add to CC: a@example.com",
                "public comment (4 characters)",
            ]
        );
    }
}

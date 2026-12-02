//! Annotations: what the Maintainer attaches to a Bug, kept only on their
//! machine (ADR 0001): [`Tag`], [`Note`] and [`PackageLink`].

use jiff::Timestamp;
use thiserror::Error;

use crate::{BugId, Package};

/// Why an Annotation cannot be created.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AnnotationError {
    /// The Tag name is empty, too long or contains spaces.
    #[error("invalid Tag name `{0}` (1-64 characters, no spaces)")]
    InvalidTag(String),
    /// The Note has no text.
    #[error("a Note cannot be empty")]
    EmptyNote,
}

/// A short label the Maintainer puts on a Bug. Names are lower case, so
/// `CVE` and `cve` are the same Tag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tag {
    bug_id: BugId,
    name: String,
}

impl Tag {
    /// Create a Tag.
    ///
    /// # Errors
    ///
    /// [`AnnotationError::InvalidTag`] when `name` is empty, longer than 64
    /// characters or contains whitespace.
    pub fn new(bug_id: BugId, name: &str) -> Result<Self, AnnotationError> {
        let name = name.trim();
        let valid = !name.is_empty()
            && name.chars().count() <= 64
            && !name.chars().any(char::is_whitespace);
        if valid {
            Ok(Self {
                bug_id,
                name: name.to_lowercase(),
            })
        } else {
            Err(AnnotationError::InvalidTag(name.into()))
        }
    }

    /// The Bug this Tag is on.
    #[must_use]
    pub const fn bug_id(&self) -> &BugId {
        &self.bug_id
    }

    /// The Tag name, lower case.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Free text about a Bug. Never posted to the Bug Tracker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    bug_id: BugId,
    text: String,
    created: Timestamp,
    updated: Timestamp,
}

impl Note {
    /// Create a Note, written at `now`.
    ///
    /// # Errors
    ///
    /// [`AnnotationError::EmptyNote`] when `text` is blank.
    pub fn new(
        bug_id: BugId,
        text: impl Into<String>,
        now: Timestamp,
    ) -> Result<Self, AnnotationError> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(AnnotationError::EmptyNote);
        }
        Ok(Self {
            bug_id,
            text,
            created: now,
            updated: now,
        })
    }

    /// Replace the text, recording `now` as the update time.
    ///
    /// # Errors
    ///
    /// [`AnnotationError::EmptyNote`] when `text` is blank; the Note is
    /// left unchanged.
    pub fn edit(
        &mut self,
        text: impl Into<String>,
        now: Timestamp,
    ) -> Result<(), AnnotationError> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(AnnotationError::EmptyNote);
        }
        self.text = text;
        self.updated = now;
        Ok(())
    }

    /// The Bug this Note is about.
    #[must_use]
    pub const fn bug_id(&self) -> &BugId {
        &self.bug_id
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// When the Note was first written.
    #[must_use]
    pub const fn created(&self) -> Timestamp {
        self.created
    }

    /// When the Note was last edited.
    #[must_use]
    pub const fn updated(&self) -> Timestamp {
        self.updated
    }

    /// Restore a Note with its original creation and update timestamps.
    #[must_use]
    pub const fn from_parts(
        bug_id: BugId,
        text: String,
        created: Timestamp,
        updated: Timestamp,
    ) -> Self {
        Self {
            bug_id,
            text,
            created,
            updated,
        }
    }
}

/// All Annotations attached to a Bug.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BugAnnotations {
    /// Tags attached to the Bug.
    pub tags: Vec<Tag>,
    /// Notes attached to the Bug.
    pub notes: Vec<Note>,
    /// Package Links attached to the Bug.
    pub package_links: Vec<PackageLink>,
}

impl BugAnnotations {
    /// An empty set of Annotations.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tags: Vec::new(),
            notes: Vec::new(),
            package_links: Vec::new(),
        }
    }

    /// Whether there are any Annotations attached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
            && self.notes.is_empty()
            && self.package_links.is_empty()
    }
}

/// States that a Bug concerns a Package. Exists only once the Maintainer
/// accepts it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PackageLink {
    /// The Bug.
    pub bug_id: BugId,
    /// The Package it concerns.
    pub package: Package,
    /// When the Maintainer accepted the link.
    pub created: Timestamp,
}

impl PackageLink {
    /// Link a Bug to a Package accepted at `created`.
    #[must_use]
    pub const fn new(
        bug_id: BugId,
        package: Package,
        created: Timestamp,
    ) -> Self {
        Self {
            bug_id,
            package,
            created,
        }
    }
}

/// Any Annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Annotation {
    /// A [`Tag`].
    Tag(Tag),
    /// A [`Note`].
    Note(Note),
    /// A [`PackageLink`].
    PackageLink(PackageLink),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> BugId {
        BugId::Bugzilla(1)
    }

    #[test]
    fn tag_names_are_lower_cased_and_validated() {
        assert_eq!(
            Tag::new(id(), " CVE ").map(|t| t.name().to_owned()),
            Ok("cve".into())
        );
        assert_eq!(
            Tag::new(id(), "é-ü").map(|t| t.name().to_owned()),
            Ok("é-ü".into())
        );
        for bad in ["", "  ", "two words", &"x".repeat(65)] {
            assert!(Tag::new(id(), bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn notes_cannot_be_empty_and_track_updates() {
        let t0 = Timestamp::UNIX_EPOCH;
        let t1 = Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(60);
        assert_eq!(
            Note::new(id(), "  \n", t0),
            Err(AnnotationError::EmptyNote)
        );
        let mut note = Note::new(id(), "first", t0).unwrap();
        assert_eq!(note.edit("", t1), Err(AnnotationError::EmptyNote));
        assert_eq!(note.text(), "first");
        note.edit("second", t1).unwrap();
        assert_eq!(
            (note.text(), note.created(), note.updated()),
            ("second", t0, t1)
        );
    }
}

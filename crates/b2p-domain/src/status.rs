//! [`Status`] and [`Openness`].

use serde::{Deserialize, Serialize};

/// The tracker-independent meaning of a Status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Openness {
    /// Work on the Bug is still expected.
    Open,
    /// Work on the Bug is no longer expected.
    Closed,
}

/// Where a Bug stands in its tracker's workflow.
///
/// Keeps the tracker's own word (`IN_PROGRESS`) next to the derived
/// [`Openness`]. Rules, Groups and sorting rely on the latter. Each tracker
/// adapter decides the mapping, because only it knows its workflow.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Status {
    native: String,
    openness: Openness,
}

impl Status {
    /// Build a Status from the tracker's native value and its openness.
    #[must_use]
    pub fn new(native: impl Into<String>, openness: Openness) -> Self {
        Self {
            native: native.into(),
            openness,
        }
    }

    /// The tracker's own name for the Status.
    #[must_use]
    pub fn native(&self) -> &str {
        &self.native
    }

    /// Whether the Status is Open or Closed.
    #[must_use]
    pub const fn openness(&self) -> Openness {
        self.openness
    }

    /// Shortcut for `openness() == Openness::Open`.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        matches!(self.openness, Openness::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_native_value_and_openness() {
        let s = Status::new("IN_PROGRESS", Openness::Open);
        assert_eq!(s.native(), "IN_PROGRESS");
        assert!(s.is_open());
        assert!(!Status::new("RESOLVED", Openness::Closed).is_open());
    }
}

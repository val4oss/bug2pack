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
/// [`Openness`]. Sorting and the split of the list rely on the latter. Each
/// tracker adapter decides the mapping, because only it knows its workflow.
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

/// A filter on a Bug's [`Status`] openness.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum StatusFilter {
    /// Any status (open or closed).
    #[default]
    All,
    /// Only open bugs.
    Open,
    /// Only closed bugs.
    Closed,
}

impl StatusFilter {
    /// All possible filter options in display order.
    pub const ALL: [Self; 3] = [Self::All, Self::Open, Self::Closed];

    /// Label shown in the search view.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Open => "Open",
            Self::Closed => "Closed",
        }
    }

    /// Select the next option, wrapping around.
    #[must_use]
    pub fn next(self) -> Self {
        let pos = Self::ALL.iter().position(|&s| s == self).unwrap_or(0);
        Self::ALL[(pos + 1) % Self::ALL.len()]
    }

    /// Select the previous option, wrapping around.
    #[must_use]
    pub fn prev(self) -> Self {
        let pos = Self::ALL.iter().position(|&s| s == self).unwrap_or(0);
        Self::ALL[(pos + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Whether this filter matches the given status.
    #[must_use]
    pub const fn matches(self, status: &Status) -> bool {
        match self {
            Self::All => true,
            Self::Open => status.is_open(),
            Self::Closed => !status.is_open(),
        }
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

    #[test]
    fn status_filter_cycles_and_labels() {
        let mut filter = StatusFilter::All;
        assert_eq!(filter.label(), "All");
        filter = filter.next();
        assert_eq!(filter, StatusFilter::Open);
        assert_eq!(filter.label(), "Open");
        filter = filter.next();
        assert_eq!(filter, StatusFilter::Closed);
        assert_eq!(filter.label(), "Closed");
        filter = filter.next();
        assert_eq!(filter, StatusFilter::All);
        let wrapped_prev = filter.prev();
        assert_eq!(wrapped_prev, StatusFilter::Closed);
    }

    #[test]
    fn status_filter_matches() {
        let open = Status::new("NEW", Openness::Open);
        let closed = Status::new("RESOLVED", Openness::Closed);
        assert!(StatusFilter::All.matches(&open));
        assert!(StatusFilter::All.matches(&closed));
        assert!(StatusFilter::Open.matches(&open));
        assert!(!StatusFilter::Open.matches(&closed));
        assert!(!StatusFilter::Closed.matches(&open));
        assert!(StatusFilter::Closed.matches(&closed));
    }
}

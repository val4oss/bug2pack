//! [`Role`]: how a person is involved in a Bug.

use serde::{Deserialize, Serialize};

/// How a person is involved in a Bug. An email search reports the Roles
/// that matched for each Bug.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// In charge of the Bug.
    Assignee,
    /// Opened the Bug.
    Reporter,
    /// In the CC list.
    Cc,
    /// Asked for information in a Needinfo Request.
    Needinfo,
}

/// A filter on a person's [`Role`] in a Bug.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RoleFilter {
    /// Any role (no filter).
    #[default]
    All,
    /// Specifically in this role.
    Role(Role),
}

impl RoleFilter {
    /// All possible filter options in display order.
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Role(Role::Assignee),
        Self::Role(Role::Reporter),
        Self::Role(Role::Cc),
        Self::Role(Role::Needinfo),
    ];

    /// Label shown in the search view.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Role(Role::Assignee) => "Assignee",
            Self::Role(Role::Reporter) => "Reporter",
            Self::Role(Role::Cc) => "CC",
            Self::Role(Role::Needinfo) => "Needinfo",
        }
    }

    /// Select the next option, wrapping around.
    #[must_use]
    pub fn next(self) -> Self {
        let pos = Self::ALL.iter().position(|&r| r == self).unwrap_or(0);
        Self::ALL[(pos + 1) % Self::ALL.len()]
    }

    /// Select the previous option, wrapping around.
    #[must_use]
    pub fn prev(self) -> Self {
        let pos = Self::ALL.iter().position(|&r| r == self).unwrap_or(0);
        Self::ALL[(pos + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Whether this filter matches the roles attached to a hit.
    #[must_use]
    pub fn matches(self, roles: &[Role]) -> bool {
        match self {
            Self::All => true,
            Self::Role(role) => roles.contains(&role),
        }
    }
}

impl From<Option<Role>> for RoleFilter {
    fn from(opt: Option<Role>) -> Self {
        match opt {
            Some(role) => Self::Role(role),
            None => Self::All,
        }
    }
}

impl From<RoleFilter> for Option<Role> {
    fn from(filter: RoleFilter) -> Self {
        match filter {
            RoleFilter::All => None,
            RoleFilter::Role(role) => Some(role),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_filter_cycles_and_labels() {
        let mut filter = RoleFilter::All;
        assert_eq!(filter.label(), "All");
        filter = filter.next();
        assert_eq!(filter, RoleFilter::Role(Role::Assignee));
        assert_eq!(filter.label(), "Assignee");
        filter = filter.prev();
        assert_eq!(filter, RoleFilter::All);
        let wrapped_prev = filter.prev();
        assert_eq!(wrapped_prev, RoleFilter::Role(Role::Needinfo));
    }

    #[test]
    fn role_filter_matches() {
        let roles = [Role::Assignee, Role::Cc];
        assert!(RoleFilter::All.matches(&roles));
        assert!(RoleFilter::Role(Role::Assignee).matches(&roles));
        assert!(!RoleFilter::Role(Role::Reporter).matches(&roles));
    }
}

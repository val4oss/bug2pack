//! [`Role`]: how a person is involved in a Bug.

/// How a person is involved in a Bug. An email search reports the Roles
/// that matched for each Bug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

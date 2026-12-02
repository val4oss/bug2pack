//! The typed errors shared by ports and use cases.

use b2p_domain::Tracker;
use thiserror::Error;

/// Why a use case or a port call failed.
///
/// `Clone` and `PartialEq` let errors travel inside events and be compared
/// in tests.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AppError {
    /// The service (Bug Tracker, Build Service, ...) cannot be reached.
    #[error("{service} is unreachable: {reason}")]
    Unreachable {
        /// Name of the instance that failed.
        service: String,
        /// What went wrong, safe to show (never contains secrets).
        reason: String,
    },
    /// The service refused access: missing or insufficient credentials.
    #[error("not authorised: {0}")]
    Unauthorised(String),
    /// The thing asked for does not exist (or is hidden from the user).
    #[error("{0} not found")]
    NotFound(String),
    /// The input cannot be used (blank search, malformed value, ...).
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The Bug Tracker is used without credentials, so nothing may be
    /// written.
    #[error("read-only: {0}")]
    ReadOnly(String),
    /// The Bug Tracker cannot do this.
    #[error("not supported: {0}")]
    Unsupported(String),
    /// No Bug Tracker is configured for this Bug ID prefix.
    #[error("no Bug Tracker configured for `{0}`")]
    NoTracker(Tracker),
    /// No Bug Tracker is configured at all.
    #[error("no Bug Tracker configured")]
    NoTrackerConfigured,
}

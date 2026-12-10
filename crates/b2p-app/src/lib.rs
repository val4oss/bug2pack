//! Use cases and port traits; depends on `b2p-domain` only.
//!
//! `b2p-domain` is re-exported as [`domain`] because `b2p-tui` may depend
//! on this crate alone (ADR 0002) yet needs the domain types.

pub mod caching;
#[cfg(feature = "test-support")]
pub mod contract;
mod error;
mod handle;
mod ports;
mod registry;
mod update;
mod use_cases;

pub use b2p_domain as domain;
pub use caching::{CachePolicy, CachingBugTracker, CachingBuildService};
pub use error::AppError;
pub use handle::{
    App, AppHandle, Command, Event, GroupBugs, RequestId, SendError,
};
pub use ports::{
    AnnotationStore, BugTracker, BuildService, BuildStatus, Cache, CacheEntry,
    CacheKind, ChangelogEntry, DraftStore, GroupStore, NoDraftStore,
    NoGroupStore, PackageDetails, PackageInfo, PackageSource, PackageVersion,
    SearchHit, TrackerQuery,
};
pub use registry::{BuildServiceRegistry, TrackerRegistry};
pub use update::{
    Approval, Collision, EmailCheck, EmailStatus, UpdateBug, UpdateOutcome,
};
pub use use_cases::{GetBug, SearchBugs, SearchHits, SearchOutcome};

#[cfg(test)]
mod tests;

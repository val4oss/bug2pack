//! Port traits: what the application needs from the outside world.
//!
//! Adapters (`b2p-bugzilla`, `b2p-store`, `b2p-fake`, ...) implement them.
//! They are async and object-safe so the application can hold several
//! implementations behind `dyn`.

mod annotation_store;
mod bug_tracker;
mod build_service;
mod cache;
mod draft_store;
mod group_store;

pub use annotation_store::AnnotationStore;
pub use bug_tracker::{BugTracker, SearchHit, TrackerQuery};
pub use build_service::{
    BuildService, BuildStatus, ChangelogEntry, PackageDetails, PackageInfo,
    PackageSource, PackageVersion,
};
pub use cache::{Cache, CacheEntry, CacheKind};
pub use draft_store::{DraftStore, NoDraftStore};
pub use group_store::{GroupStore, NoGroupStore};

#[cfg(test)]
mod tests {
    use super::*;

    /// Compile-time check: every port can be used as `dyn Trait`.
    #[test]
    fn ports_are_object_safe() {
        fn _check(
            _: Option<&dyn BugTracker>,
            _: Option<&dyn BuildService>,
            _: Option<&dyn AnnotationStore>,
            _: Option<&dyn Cache>,
            _: Option<&dyn GroupStore>,
            _: Option<&dyn DraftStore>,
        ) {
        }
    }
}

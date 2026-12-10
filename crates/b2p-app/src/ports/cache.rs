use async_trait::async_trait;
use jiff::Timestamp;

use crate::AppError;

/// The kind of data cached; each kind has its own time to live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheKind {
    /// A Bug with its Comments.
    Bug,
    /// Search results.
    Search,
    /// Build status of a Package.
    BuildStatus,
    /// Package versions, devel project, and changelogs.
    PackageSource,
    /// Open requests against a Package.
    OpenRequests,
    /// Combined Package information.
    PackageInfo,
    /// Package version and devel project.
    PackageVersion,
    /// Package changelog.
    PackageChangelog,
    /// Package details (changelog, build status, open requests).
    PackageDetails,
}

/// A cached value and when it was fetched from its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    /// The serialised value.
    pub payload: Vec<u8>,
    /// When the value was fetched. Staleness is decided by comparing this
    /// with the time to live of the [`CacheKind`].
    pub fetched_at: Timestamp,
}

/// Disposable cache of Bug Tracker and Build Service data.
#[async_trait]
pub trait Cache: Send + Sync {
    /// The entry for `kind` and `key`, however old.
    async fn get(
        &self,
        kind: CacheKind,
        key: &str,
    ) -> Result<Option<CacheEntry>, AppError>;
    /// Store or replace an entry.
    async fn put(
        &self,
        kind: CacheKind,
        key: &str,
        entry: CacheEntry,
    ) -> Result<(), AppError>;
    /// Remove entries fetched before `cutoff`.
    async fn prune(&self, cutoff: Timestamp) -> Result<(), AppError> {
        let _ = cutoff;
        Ok(())
    }
}

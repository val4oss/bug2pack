use async_trait::async_trait;
use b2p_domain::{BugAnnotations, BugId, Note, Package, PackageLink, Tag};
use jiff::Timestamp;

use crate::AppError;

/// Storage of Annotations and recent searches, on the Maintainer's machine
/// only (ADR 0001). Implementations must never remove data except on an
/// explicit call to one of the `remove_*` / `delete_*` methods.
///
/// A Note is identified by its Bug and creation time.
#[async_trait]
pub trait AnnotationStore: Send + Sync {
    /// Tags on a Bug.
    async fn tags(&self, bug: &BugId) -> Result<Vec<Tag>, AppError>;
    /// Add a Tag; adding an existing Tag changes nothing.
    async fn add_tag(&self, tag: &Tag) -> Result<(), AppError>;
    /// Remove the Tag named `name` from a Bug.
    async fn remove_tag(&self, bug: &BugId, name: &str)
    -> Result<(), AppError>;

    /// Notes on a Bug, oldest first.
    async fn notes(&self, bug: &BugId) -> Result<Vec<Note>, AppError>;
    /// Insert a Note, or update the one with the same Bug and creation
    /// time.
    async fn save_note(&self, note: &Note) -> Result<(), AppError>;
    /// Delete the Note of `bug` created at `created`.
    async fn delete_note(
        &self,
        bug: &BugId,
        created: Timestamp,
    ) -> Result<(), AppError>;

    /// Package Links on a Bug.
    async fn package_links(
        &self,
        bug: &BugId,
    ) -> Result<Vec<PackageLink>, AppError>;
    /// Add a Package Link; adding an existing one changes nothing.
    async fn add_package_link(
        &self,
        link: &PackageLink,
    ) -> Result<(), AppError>;
    /// Remove the Package Link between a Bug and a Package.
    async fn remove_package_link(
        &self,
        bug: &BugId,
        package: &Package,
    ) -> Result<(), AppError>;

    /// All Annotations on a Bug.
    async fn annotations(
        &self,
        bug: &BugId,
    ) -> Result<BugAnnotations, AppError> {
        Ok(BugAnnotations {
            tags: self.tags(bug).await?,
            notes: self.notes(bug).await?,
            package_links: self.package_links(bug).await?,
        })
    }

    /// The Packages the Maintainer tracks although no Bug links them,
    /// by name.
    async fn tracked_packages(&self) -> Result<Vec<Package>, AppError>;
    /// Track a Package; tracking a Package already tracked changes nothing.
    async fn add_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError>;
    /// Stop tracking a Package. It is never called for a Package that a
    /// Bug links: that Package Link is removed on the Bug.
    async fn remove_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError>;

    /// Every Bug that carries at least one Tag, Note or Package Link.
    async fn annotated_bugs(&self) -> Result<Vec<BugId>, AppError>;

    /// All Annotations in the store, grouped by Bug ID.
    async fn all_annotations(
        &self,
    ) -> Result<std::collections::HashMap<BugId, BugAnnotations>, AppError>;

    /// The most recent searches, newest first, at most `limit`.
    async fn recent_searches(
        &self,
        limit: usize,
    ) -> Result<Vec<String>, AppError>;
    /// Remember a search typed at `at`.
    async fn record_search(
        &self,
        query: &str,
        at: Timestamp,
    ) -> Result<(), AppError>;
}

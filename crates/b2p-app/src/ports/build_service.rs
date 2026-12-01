use async_trait::async_trait;
use b2p_domain::{Codestream, Package};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::AppError;

/// One entry of a Package's changelog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangelogEntry {
    /// When the entry was written.
    pub date: Timestamp,
    /// Who wrote it.
    pub author: String,
    /// The entry text; Bug IDs and CVEs in it are Changelog References.
    pub text: String,
}

/// Build state of a Package in one repository and architecture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildStatus {
    /// Repository name.
    pub repository: String,
    /// Architecture.
    pub arch: String,
    /// The Build Service's own state word (`succeeded`, `failed`, ...).
    pub state: String,
}

/// What a Build Service knows about a Package in a Codestream.
///
/// Provisional: the Slice 7 spike on the real `osc api` output may adjust
/// the fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageInfo {
    /// The Package.
    pub package: Package,
    /// The Codestream it was read from.
    pub codestream: Codestream,
    /// Current version.
    pub version: String,
    /// Changelog entries, newest first.
    pub changelog: Vec<ChangelogEntry>,
    /// Project where the Package is developed, if known.
    pub devel_project: Option<String>,
    /// Build state per repository and architecture.
    pub build_status: Vec<BuildStatus>,
    /// Identifiers of open requests against the Package.
    pub open_requests: Vec<String>,
}

/// A Build Service instance (OBS or IBS).
#[async_trait]
pub trait BuildService: Send + Sync {
    /// Name of this instance (`obs`, `ibs`); matches `Codestream::instance`.
    fn name(&self) -> &str;

    /// Read a Package in a Codestream.
    ///
    /// # Errors
    ///
    /// [`AppError::NotFound`] when the Package is not in the Codestream,
    /// [`AppError::Unreachable`] when the instance cannot be reached.
    async fn package_info(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError>;

    /// Read a Package in a Codestream, bypassing any cache.
    ///
    /// Default implementation delegates to [`BuildService::package_info`].
    async fn package_info_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        self.package_info(package, codestream).await
    }
}

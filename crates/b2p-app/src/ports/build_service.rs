use async_trait::async_trait;
use b2p_domain::{Codestream, Package};
use serde::{Deserialize, Serialize};

use crate::AppError;

pub use b2p_domain::ChangelogEntry;

/// Source information for a Package in a Codestream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageSource {
    /// The Package.
    pub package: Package,
    /// The Codestream it was read from.
    pub codestream: Codestream,
    /// Current version.
    pub version: String,
    /// Project where the Package is developed, if known.
    pub devel_project: Option<String>,
    /// Changelog entries, newest first.
    pub changelog: Vec<ChangelogEntry>,
    /// Patch files the specfile refers to, in specfile order.
    pub patches: Vec<String>,
}

/// Version information for a Package in a Codestream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageVersion {
    /// The Package.
    pub package: Package,
    /// The Codestream it was read from.
    pub codestream: Codestream,
    /// Current version.
    pub version: String,
    /// Project where the Package is developed, if known.
    pub devel_project: Option<String>,
}

impl PackageVersion {
    /// Create a new [`PackageVersion`].
    #[must_use]
    pub fn new(
        package: Package,
        codestream: Codestream,
        version: impl Into<String>,
        devel_project: Option<String>,
    ) -> Self {
        Self {
            package,
            codestream,
            version: version.into(),
            devel_project,
        }
    }
}

/// Details of a Package in a Codestream (changelog, build status, open
/// requests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDetails {
    /// The Package.
    pub package: Package,
    /// The Codestream it was read from.
    pub codestream: Codestream,
    /// Changelog entries, newest first.
    pub changelog: Vec<ChangelogEntry>,
    /// Build state per repository and architecture.
    pub build_status: Vec<BuildStatus>,
    /// Requests against the Package that are still open.
    pub open_requests: Vec<OpenRequest>,
    /// Patch files the specfile refers to, in specfile order.
    pub patches: Vec<String>,
}

impl PackageDetails {
    /// Create a new [`PackageDetails`].
    #[must_use]
    pub fn new(
        package: Package,
        codestream: Codestream,
        changelog: Vec<ChangelogEntry>,
        build_status: Vec<BuildStatus>,
        open_requests: Vec<OpenRequest>,
        patches: Vec<String>,
    ) -> Self {
        Self {
            package,
            codestream,
            changelog,
            build_status,
            open_requests,
            patches,
        }
    }
}

/// A request against a Package that is not accepted or declined yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRequest {
    /// The Build Service's own identifier for the request.
    pub id: String,
    /// What the request asks for, as its author wrote it.
    pub description: String,
}

impl OpenRequest {
    /// Create a new [`OpenRequest`].
    #[must_use]
    pub fn new(id: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
        }
    }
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

impl BuildStatus {
    /// Create a new [`BuildStatus`].
    #[must_use]
    pub fn new(
        repository: impl Into<String>,
        arch: impl Into<String>,
        state: impl Into<String>,
    ) -> Self {
        Self {
            repository: repository.into(),
            arch: arch.into(),
            state: state.into(),
        }
    }

    /// Whether this build state is active and worth displaying in the UI
    /// (excluding noisy "excluded" and "disabled" targets).
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.state.eq_ignore_ascii_case("excluded")
            && !self.state.eq_ignore_ascii_case("disabled")
    }
}

/// What a Build Service knows about a Package in a Codestream.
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
    /// Requests against the Package that are still open.
    pub open_requests: Vec<OpenRequest>,
    /// Patch files the specfile refers to, in specfile order.
    pub patches: Vec<String>,
}

impl PackageInfo {
    /// Assemble [`PackageInfo`] from its constituent parts.
    #[must_use]
    pub fn new(
        source: PackageSource,
        build_status: Vec<BuildStatus>,
        open_requests: Vec<OpenRequest>,
    ) -> Self {
        Self {
            package: source.package,
            codestream: source.codestream,
            version: source.version,
            changelog: source.changelog,
            devel_project: source.devel_project,
            build_status,
            open_requests,
            patches: source.patches,
        }
    }

    /// Create an empty [`PackageInfo`] stub for initialization.
    #[must_use]
    pub fn empty(package: Package, codestream: Codestream) -> Self {
        Self {
            package,
            codestream,
            version: String::new(),
            changelog: Vec::new(),
            devel_project: None,
            build_status: Vec::new(),
            open_requests: Vec::new(),
            patches: Vec::new(),
        }
    }
}

/// A Build Service instance (OBS or IBS).
#[async_trait]
pub trait BuildService: Send + Sync {
    /// Name of this instance (`obs`, `ibs`); matches `Codestream::instance`.
    fn name(&self) -> &str;

    /// Read the Package version and devel project.
    async fn package_version(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        let source = self.package_source(package, codestream).await?;
        Ok(PackageVersion {
            package: source.package,
            codestream: source.codestream,
            version: source.version,
            devel_project: source.devel_project,
        })
    }

    /// Read the Package version and devel project, bypassing any cache.
    async fn package_version_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        self.package_version(package, codestream).await
    }

    /// Read the changelog of a Package.
    async fn package_changelog(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<ChangelogEntry>, AppError> {
        let source = self.package_source(package, codestream).await?;
        Ok(source.changelog)
    }

    /// Read the Package source: version, devel project, and changelog.
    async fn package_source(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageSource, AppError>;

    /// Read the build status per repository and architecture.
    async fn build_status(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<BuildStatus>, AppError>;

    /// Read the requests against the Package that are still open.
    async fn open_requests(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<OpenRequest>, AppError>;

    /// Read the Package details (changelog, build status, open requests).
    async fn package_details(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageDetails, AppError> {
        let (source, (build_status, open_requests)) = tokio::try_join!(
            self.package_source(package, codestream),
            async {
                tokio::try_join!(
                    self.build_status(package, codestream),
                    self.open_requests(package, codestream),
                )
            }
        )?;
        Ok(PackageDetails::new(
            package.clone(),
            codestream.clone(),
            source.changelog,
            build_status,
            open_requests,
            source.patches,
        ))
    }

    /// Read the Package details, bypassing any cache.
    async fn package_details_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageDetails, AppError> {
        self.package_details(package, codestream).await
    }

    /// Read the full [`PackageInfo`] by combining source, status, and
    /// requests.
    async fn package_info(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        let source = self.package_source(package, codestream).await?;
        let (status, requests) = tokio::try_join!(
            self.build_status(package, codestream),
            self.open_requests(package, codestream),
        )?;
        Ok(PackageInfo::new(source, status, requests))
    }

    /// Read the full [`PackageInfo`], bypassing any cache.
    async fn package_info_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        self.package_info(package, codestream).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_status_filters_excluded_and_disabled() {
        let active = BuildStatus::new("repo", "x86_64", "succeeded");
        assert!(active.is_active());

        let building = BuildStatus::new("repo", "x86_64", "building");
        assert!(building.is_active());

        let failed = BuildStatus::new("repo", "x86_64", "failed");
        assert!(failed.is_active());

        let excluded = BuildStatus::new("repo", "s390x", "excluded");
        assert!(!excluded.is_active());

        let disabled = BuildStatus::new("repo", "armv7l", "disabled");
        assert!(!disabled.is_active());

        let excluded_upper = BuildStatus::new("repo", "s390x", "EXCLUDED");
        assert!(!excluded_upper.is_active());
    }
}

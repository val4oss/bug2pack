//! [`ObsAdapter`]: [`BuildService`] port implementation for OBS / IBS.

use std::sync::Arc;

use async_trait::async_trait;
use b2p_app::{
    AppError, BuildService, BuildStatus, ChangelogEntry, OpenRequest,
    PackageSource, PackageVersion,
};
use b2p_domain::{Codestream, Package, parse_changes, parse_patch_names};

use crate::dto::{
    CollectionDto, DirectoryDto, PackageMetaDto, ResultListDto, SourceInfoDto,
};
use crate::runner::OscRunner;

/// Default public openSUSE Build Service endpoint.
pub const DEFAULT_OBS_URL: &str = "https://api.opensuse.org";

/// Default SUSE internal Build Service endpoint.
pub const DEFAULT_IBS_URL: &str = "https://api.suse.de";

/// Adapter connecting to an Open Build Service instance via [`OscRunner`].
#[derive(Clone)]
pub struct ObsAdapter {
    name: String,
    api_url: String,
    runner: Arc<dyn OscRunner>,
}

impl ObsAdapter {
    /// Create a new BuildService adapter.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        api_url: impl Into<String>,
        runner: Arc<dyn OscRunner>,
    ) -> Self {
        Self {
            name: name.into(),
            api_url: api_url.into().trim_end_matches('/').to_owned(),
            runner,
        }
    }

    /// Build an adapter for public openSUSE Build Service (`obs`).
    #[must_use]
    pub fn default_obs(runner: Arc<dyn OscRunner>) -> Self {
        Self::new("obs", DEFAULT_OBS_URL, runner)
    }

    /// Build an adapter for internal SUSE Build Service (`ibs`).
    #[must_use]
    pub fn default_ibs(runner: Arc<dyn OscRunner>) -> Self {
        Self::new("ibs", DEFAULT_IBS_URL, runner)
    }
}

#[async_trait]
impl BuildService for ObsAdapter {
    fn name(&self) -> &str {
        &self.name
    }

    async fn package_version(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        let prj = &codestream.project;
        let pkg = package.as_str();

        // 1. Version from sourceinfo
        let info_path = format!("/source/{prj}/{pkg}?view=info&parse=1");
        let info_xml = match self.runner.run(&self.api_url, &info_path).await {
            Ok(xml) => xml,
            Err(AppError::NotFound(reason)) => {
                if reason.to_ascii_lowercase().contains("project not found") {
                    return Err(AppError::NotFound(reason));
                }
                return Err(AppError::NotFound(format!(
                    "Package not found: {prj}/{pkg}"
                )));
            }
            Err(e) => return Err(e),
        };
        let info_dto: SourceInfoDto = quick_xml::de::from_str(&info_xml)
            .map_err(|e| AppError::Unreachable {
                service: self.name.clone(),
                reason: format!("invalid XML from {info_path}: {e}"),
            })?;
        let version = info_dto.version.unwrap_or_default();

        // 2. Devel project from _meta (optional, ignore 404)
        let meta_path = format!("/source/{prj}/{pkg}/_meta");
        let devel_project =
            match self.runner.run(&self.api_url, &meta_path).await {
                Ok(xml) => {
                    let meta_dto: Result<PackageMetaDto, _> =
                        quick_xml::de::from_str(&xml);
                    meta_dto.ok().and_then(|m| m.devel.map(|d| d.project))
                }
                Err(AppError::NotFound(_)) => None,
                Err(e) => return Err(e),
            };

        Ok(PackageVersion {
            package: package.clone(),
            codestream: codestream.clone(),
            version,
            devel_project,
        })
    }

    async fn package_changelog(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<ChangelogEntry>, AppError> {
        let prj = &codestream.project;
        let pkg = package.as_str();
        let changes_path =
            format!("/source/{prj}/{pkg}/{pkg}.changes?expand=1");
        match self.runner.run(&self.api_url, &changes_path).await {
            Ok(text) => Ok(parse_changes(&text)),
            Err(AppError::NotFound(_)) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    async fn package_source(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageSource, AppError> {
        let (version_info, changelog, patches) = tokio::try_join!(
            self.package_version(package, codestream),
            self.package_changelog(package, codestream),
            self.patches(package, codestream),
        )?;
        Ok(PackageSource {
            package: version_info.package,
            codestream: version_info.codestream,
            version: version_info.version,
            devel_project: version_info.devel_project,
            changelog,
            patches,
        })
    }

    async fn build_status(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<BuildStatus>, AppError> {
        let prj = &codestream.project;
        let pkg = package.as_str();
        let path = format!(
            "/build/{prj}/_result?package={pkg}&multibuild=1&locallink=1"
        );
        let xml = match self.runner.run(&self.api_url, &path).await {
            Ok(xml) => xml,
            Err(AppError::NotFound(reason)) => {
                if reason.to_ascii_lowercase().contains("project not found") {
                    return Err(AppError::NotFound(reason));
                }
                return Err(AppError::NotFound(format!(
                    "Package not found: {prj}/{pkg}"
                )));
            }
            Err(e) => return Err(e),
        };
        let result_dto: ResultListDto =
            quick_xml::de::from_str(&xml).map_err(|e| {
                AppError::Unreachable {
                    service: self.name.clone(),
                    reason: format!("invalid XML from {path}: {e}"),
                }
            })?;

        let mut statuses = Vec::new();
        for r in result_dto.results {
            for s in r.statuses {
                if s.package == pkg {
                    statuses.push(BuildStatus {
                        repository: r.repository.clone(),
                        arch: r.arch.clone(),
                        state: s.code,
                    });
                }
            }
        }
        Ok(statuses)
    }

    async fn open_requests(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<OpenRequest>, AppError> {
        let prj = &codestream.project;
        let pkg = package.as_str();
        let path = format!(
            "/request?view=collection&project={prj}&package={pkg}\
             &states=new,review,declined"
        );
        let xml = match self.runner.run(&self.api_url, &path).await {
            Ok(xml) => xml,
            Err(AppError::NotFound(reason)) => {
                if reason.to_ascii_lowercase().contains("project not found") {
                    return Err(AppError::NotFound(reason));
                }
                return Err(AppError::NotFound(format!(
                    "Package not found: {prj}/{pkg}"
                )));
            }
            Err(e) => return Err(e),
        };
        let col: CollectionDto =
            quick_xml::de::from_str(&xml).map_err(|e| {
                AppError::Unreachable {
                    service: self.name.clone(),
                    reason: format!("invalid XML from {path}: {e}"),
                }
            })?;
        Ok(col
            .requests
            .into_iter()
            .map(|r| OpenRequest::new(r.id, r.description.unwrap_or_default()))
            .collect())
    }
}

impl ObsAdapter {
    /// The patch files the specfiles of a Package refer to.
    ///
    /// The directory listing names every source file, so a Package may hold
    /// more than one specfile (`_multibuild`); each is read and their patches
    /// are merged in order, without duplicates. A Package without a specfile
    /// has no patches, which is not an error.
    async fn patches(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<String>, AppError> {
        let prj = &codestream.project;
        let pkg = package.as_str();
        let listing_path = format!("/source/{prj}/{pkg}");
        let listing_xml =
            match self.runner.run(&self.api_url, &listing_path).await {
                Ok(xml) => xml,
                Err(AppError::NotFound(_)) => return Ok(Vec::new()),
                Err(e) => return Err(e),
            };
        let listing: DirectoryDto = quick_xml::de::from_str(&listing_xml)
            .map_err(|e| AppError::Unreachable {
                service: self.name.clone(),
                reason: format!("invalid XML from {listing_path}: {e}"),
            })?;

        let mut patches: Vec<String> = Vec::new();
        for entry in listing.entries {
            if !entry.name.ends_with(".spec") {
                continue;
            }
            let spec_path = format!("/source/{prj}/{pkg}/{}", entry.name);
            let text = match self.runner.run(&self.api_url, &spec_path).await {
                Ok(text) => text,
                Err(AppError::NotFound(_)) => continue,
                Err(e) => return Err(e),
            };
            for name in parse_patch_names(&text) {
                if !patches.contains(&name) {
                    patches.push(name);
                }
            }
        }
        Ok(patches)
    }
}

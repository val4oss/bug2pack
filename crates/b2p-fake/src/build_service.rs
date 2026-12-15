use async_trait::async_trait;
use b2p_app::{
    AppError, BuildService, BuildStatus, ChangelogEntry, OpenRequest,
    PackageInfo, PackageSource, PackageVersion,
};
use b2p_domain::{Codestream, Package};

use crate::Faults;
use crate::fixtures::{self, BuildFixtures, FixtureError};

/// A Build Service holding Package data in memory.
#[derive(Debug, Clone)]
pub struct FakeBuildService {
    name: String,
    packages: Vec<PackageInfo>,
    faults: Faults,
}

impl FakeBuildService {
    /// A Build Service called `name` (`obs`, `ibs`) that serves the
    /// `packages` whose Codestream belongs to that instance.
    #[must_use]
    pub fn new(name: impl Into<String>, packages: Vec<PackageInfo>) -> Self {
        let name = name.into();
        let packages = packages
            .into_iter()
            .filter(|p| p.codestream.instance == name)
            .collect();
        Self {
            name,
            packages,
            faults: Faults::default(),
        }
    }

    /// A Build Service loaded from a JSON fixture (`fixtures/build.json`).
    ///
    /// # Errors
    ///
    /// [`FixtureError`] when the JSON is not valid.
    pub fn from_json(
        name: impl Into<String>,
        json: &str,
    ) -> Result<Self, FixtureError> {
        let f: BuildFixtures = fixtures::parse(json)?;
        Ok(Self::new(name, f.packages))
    }

    /// The bundled fixtures for the instance `name`: `obs` or `ibs`.
    #[must_use]
    #[allow(clippy::expect_used, reason = "embedded data, covered by a test")]
    pub fn bundled(name: &str) -> Self {
        Self::from_json(name, fixtures::BUILD_JSON)
            .expect("bundled build.json is valid")
    }

    /// Handle to inject latency or failures.
    #[must_use]
    pub const fn faults(&self) -> &Faults {
        &self.faults
    }
}

#[async_trait]
impl BuildService for FakeBuildService {
    fn name(&self) -> &str {
        &self.name
    }

    async fn package_version(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        self.faults.gate().await?;
        let p = self
            .packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })?;
        Ok(PackageVersion {
            package: p.package.clone(),
            codestream: p.codestream.clone(),
            version: p.version.clone(),
            devel_project: p.devel_project.clone(),
        })
    }

    async fn package_changelog(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<ChangelogEntry>, AppError> {
        self.faults.gate().await?;
        let p = self
            .packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })?;
        Ok(p.changelog.clone())
    }

    async fn package_source(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageSource, AppError> {
        self.faults.gate().await?;
        let p = self
            .packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })?;
        Ok(PackageSource {
            package: p.package.clone(),
            codestream: p.codestream.clone(),
            version: p.version.clone(),
            devel_project: p.devel_project.clone(),
            changelog: p.changelog.clone(),
            patches: p.patches.clone(),
        })
    }

    async fn build_status(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<BuildStatus>, AppError> {
        self.faults.gate().await?;
        let p = self
            .packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })?;
        Ok(p.build_status.clone())
    }

    async fn open_requests(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<OpenRequest>, AppError> {
        self.faults.gate().await?;
        let p = self
            .packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })?;
        Ok(p.open_requests.clone())
    }

    async fn package_info(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        self.faults.gate().await?;
        self.packages
            .iter()
            .find(|p| &p.package == package && &p.codestream == codestream)
            .cloned()
            .ok_or_else(|| {
                AppError::NotFound(format!(
                    "Package not found: {package} in {}:{}",
                    codestream.instance, codestream.project
                ))
            })
    }
}

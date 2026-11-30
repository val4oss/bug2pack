//! Loading of the JSON fixtures embedded in the crate.

use b2p_app::PackageInfo;
use b2p_domain::{Bug, BugId};
use serde::Deserialize;
use thiserror::Error;

pub(crate) const BUGS_JSON: &str = include_str!("../fixtures/bugs.json");
pub(crate) const BUILD_JSON: &str = include_str!("../fixtures/build.json");

/// A fixture file that cannot be read as domain data.
#[derive(Debug, Error)]
#[error("invalid fixture: {0}")]
pub struct FixtureError(#[from] serde_json::Error);

/// Shape of `bugs.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct BugFixtures {
    /// Bug IDs that exist but cannot be read (private Bugs).
    #[serde(default)]
    pub unavailable: Vec<BugId>,
    pub bugs: Vec<Bug>,
}

/// Shape of `build.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct BuildFixtures {
    pub packages: Vec<PackageInfo>,
}

pub(crate) fn parse<'a, T: Deserialize<'a>>(
    json: &'a str,
) -> Result<T, FixtureError> {
    Ok(serde_json::from_str(json)?)
}

/// Well-known values of the bundled fixtures, for tests and documentation.
pub mod example {
    /// The Maintainer of the fixtures. Appears in every Role.
    pub const MAINTAINER: &str = "alice@example.com";
    /// A Bug where [`MAINTAINER`] is assignee, reporter, in CC and asked in
    /// a Needinfo Request.
    pub const ALL_ROLES_BUG: &str = "bsc#1000008";
    /// A Bug ID that is listed as unavailable (private).
    pub const PRIVATE_BUG: &str = "bsc#1000099";
    /// A Bug ID that does not exist.
    pub const MISSING_BUG: &str = "bsc#1000098";
    /// Number of Bugs in the bundled fixtures.
    pub const BUG_COUNT: usize = 30;
}

//! XML DTOs for Open Build Service API responses.

use serde::Deserialize;

/// Parsed package information returned by `?view=info&parse=1`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SourceInfoDto {
    /// Package name.
    #[serde(default)]
    pub name: Option<String>,
    /// Package version.
    #[serde(default)]
    pub version: Option<String>,
    /// Package release.
    #[serde(default)]
    pub release: Option<String>,
}

/// Metadata payload returned by `/source/<project>/<package>/_meta`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PackageMetaDto {
    /// Optional upstream development project and package.
    #[serde(default)]
    pub devel: Option<DevelDto>,
}

/// Devel project pointer inside `<package>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct DevelDto {
    /// Upstream devel project.
    #[serde(rename = "@project")]
    pub project: String,
    /// Upstream package name in devel project.
    #[serde(default, rename = "@package")]
    pub package: Option<String>,
}

/// Build result collection returned by `/build/<project>/_result`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ResultListDto {
    /// Results per repository and architecture.
    #[serde(default, rename = "result")]
    pub results: Vec<ResultDto>,
}

/// Build result for one repository and architecture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ResultDto {
    /// Repository name.
    #[serde(rename = "@repository")]
    pub repository: String,
    /// Architecture.
    #[serde(rename = "@arch")]
    pub arch: String,
    /// Statuses per package / multibuild flavour.
    #[serde(default, rename = "status")]
    pub statuses: Vec<StatusDto>,
}

/// Build status of one package in a repository/architecture target.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct StatusDto {
    /// Package name (e.g. `curl` or `curl:mini`).
    #[serde(rename = "@package")]
    pub package: String,
    /// Build state code (`succeeded`, `failed`, `building`, etc.).
    #[serde(rename = "@code")]
    pub code: String,
}

/// Source directory listing returned by `/source/<project>/<package>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct DirectoryDto {
    /// One entry per source file.
    #[serde(default, rename = "entry")]
    pub entries: Vec<EntryDto>,
}

/// A source file inside a directory listing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct EntryDto {
    /// File name, relative to the Package.
    #[serde(rename = "@name")]
    pub name: String,
}

/// Request collection returned by `/request?view=collection`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct CollectionDto {
    /// List of matching requests.
    #[serde(default, rename = "request")]
    pub requests: Vec<RequestDto>,
}

/// A single open request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct RequestDto {
    /// Request identifier.
    #[serde(rename = "@id")]
    pub id: String,
    /// What the request asks for, as its author wrote it.
    #[serde(default)]
    pub description: Option<String>,
}

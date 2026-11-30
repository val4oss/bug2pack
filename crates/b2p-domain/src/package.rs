//! [`Package`], [`Codestream`] and [`ChangelogReference`].

use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

use jiff::Timestamp;
use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{BugId, Cve};

/// A source package, identified by its name alone (e.g. `curl`).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct Package(String);

/// Why a string is not a valid [`Package`] name.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid Package name `{0}`")]
pub struct ParsePackageError(String);

impl Package {
    /// The package name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Package {
    type Err = ParsePackageError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let name = input.trim();
        let valid = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._+-:".contains(c));
        if valid {
            Ok(Self(name.into()))
        } else {
            Err(ParsePackageError(input.into()))
        }
    }
}

impl TryFrom<String> for Package {
    type Error = ParsePackageError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Package> for String {
    fn from(package: Package) -> Self {
        package.0
    }
}

impl fmt::Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A product line in which a Package is maintained: a Build Service
/// instance plus a project name (`openSUSE:Factory`).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Codestream {
    /// Name of the Build Service instance (`obs`, `ibs`).
    pub instance: String,
    /// Project name on that instance.
    pub project: String,
}

impl Codestream {
    /// Build a Codestream from its instance and project names.
    #[must_use]
    pub fn new(
        instance: impl Into<String>,
        project: impl Into<String>,
    ) -> Self {
        Self {
            instance: instance.into(),
            project: project.into(),
        }
    }
}

/// What a changelog mentions: a Bug or a CVE.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReferenceTarget {
    /// A Bug ID such as `bsc#123`.
    Bug(BugId),
    /// A CVE such as `CVE-2024-1234`.
    Cve(Cve),
}

/// A mention of a Bug ID or CVE in a Package's changelog within a
/// Codestream. A fact read from the Build Service, never set by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogReference {
    /// The Package whose changelog mentions the target.
    pub package: Package,
    /// The Codestream where it is mentioned.
    pub codestream: Codestream,
    /// The Bug or CVE mentioned.
    pub target: ReferenceTarget,
    /// Date of the changelog entry.
    pub date: Timestamp,
}

// One alternative per kind of reference. `(?i)` accepts `CVE-` and `BSC#`
// in any case; the surrounding `\b` stops matches inside longer words.
const REFERENCE_PATTERN: &str = concat!(
    r"(?i)\b(?:",
    r"(?:bsc|boo|bnc)#\d+",
    r"|jsc#[a-z][a-z0-9_]*-\d+",
    r"|gh#[\w.-]+/[\w.-]+#\d+",
    r"|cve-\d{4}-\d{4,}",
    r")\b"
);

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static REFERENCES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(REFERENCE_PATTERN).expect("REFERENCE_PATTERN is valid")
});

/// Find every Bug ID and CVE mentioned in `text`, once each, in order of
/// first appearance. Bug IDs are normalised (`boo#1` gives `bsc#1`).
#[must_use]
pub fn extract_references(text: &str) -> Vec<ReferenceTarget> {
    let mut found = Vec::new();
    for m in REFERENCES.find_iter(text) {
        let s = m.as_str();
        let target = match s.parse::<Cve>() {
            Ok(cve) => Some(ReferenceTarget::Cve(cve)),
            Err(_) => s.parse::<BugId>().ok().map(ReferenceTarget::Bug),
        };
        if let Some(t) = target
            && !found.contains(&t)
        {
            found.push(t);
        }
    }
    found
}

/// Find every CVE mentioned in `text`, once each, in order of appearance.
#[must_use]
pub fn extract_cves(text: &str) -> Vec<Cve> {
    extract_references(text)
        .into_iter()
        .filter_map(|t| match t {
            ReferenceTarget::Cve(c) => Some(c),
            ReferenceTarget::Bug(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(text: &str) -> Vec<String> {
        extract_references(text)
            .into_iter()
            .map(|t| match t {
                ReferenceTarget::Bug(b) => b.to_string(),
                ReferenceTarget::Cve(c) => c.to_string(),
            })
            .collect()
    }

    #[test]
    fn package_names_are_validated() {
        for ok in ["curl", "python311-foo", "libzypp", "gcc13:flavor", "a+b"] {
            assert!(ok.parse::<Package>().is_ok(), "{ok}");
        }
        for bad in ["", " ", "-curl", "a b", "a/b", "é"] {
            assert!(bad.parse::<Package>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn finds_bugs_and_cves_in_a_changelog() {
        let text = "- Security fix (bsc#1234, CVE-2024-5678).\n\
                    - Also boo#99 and jsc#PED-7, see gh#a/b#3;\n\
                    - bnc#1234 again, cve-2024-5678 too.";
        assert_eq!(
            refs(text),
            [
                "bsc#1234",
                "CVE-2024-5678",
                "bsc#99",
                "jsc#PED-7",
                "gh#a/b#3"
            ]
        );
    }

    #[test]
    fn ignores_lookalikes() {
        assert!(
            refs("xbsc#12 bsc#12abc CVE-2024-12 notCVE-2024-1234").is_empty()
        );
        assert!(refs("").is_empty());
    }

    #[test]
    fn extract_cves_keeps_only_cves() {
        let cves = extract_cves("VUL-0: CVE-2024-1234: curl: bsc#5");
        assert_eq!(cves.len(), 1);
        assert_eq!(cves[0].to_string(), "CVE-2024-1234");
    }
}

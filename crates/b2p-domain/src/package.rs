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

impl fmt::Display for ReferenceTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bug(b) => write!(f, "{b}"),
            Self::Cve(c) => write!(f, "{c}"),
        }
    }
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

/// Extract all unique CVEs and Bugzilla Bug IDs mentioned across
/// `entries`, in order of appearance. Bug IDs are normalised (`boo#1`
/// gives `bsc#1`).
#[must_use]
pub fn extract_changelog_references(
    entries: &[ChangelogEntry],
) -> (Vec<Cve>, Vec<BugId>) {
    let mut cves = Vec::new();
    let mut bugs = Vec::new();
    for entry in entries {
        for target in extract_references(&entry.text) {
            match target {
                ReferenceTarget::Cve(cve) if !cves.contains(&cve) => {
                    cves.push(cve);
                }
                ReferenceTarget::Bug(id)
                    if matches!(id, BugId::Bugzilla(_))
                        && !bugs.contains(&id) =>
                {
                    bugs.push(id);
                }
                _ => {}
            }
        }
    }
    (cves, bugs)
}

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

fn parse_changes_date(s: &str) -> Option<Timestamp> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let month = match parts[1].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let day: i8 = parts[2].parse().ok()?;
    let time_parts: Vec<&str> = parts[3].split(':').collect();
    if time_parts.len() != 3 {
        return None;
    }
    let hour: i8 = time_parts[0].parse().ok()?;
    let min: i8 = time_parts[1].parse().ok()?;
    let sec: i8 = time_parts[2].parse().ok()?;
    let year: i16 = parts.last()?.parse().ok()?;

    let dt = jiff::civil::date(year, month, day).at(hour, min, sec, 0);
    jiff::tz::TimeZone::UTC.to_timestamp(dt).ok()
}

// Pattern matching a patch tag in a specfile: `Patch:`, `Patch0:`, ...
// The value is the file name, or a URL that names it.
const PATCH_TAG_PATTERN: &str = r"(?i)^\s*Patch\d*\s*:\s*(\S.*?)\s*$";

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static PATCH_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(PATCH_TAG_PATTERN).expect("pattern valid"));

/// Find the patch files a specfile refers to, once each, in specfile order.
///
/// A patch is a `Patch:` or `Patch<N>:` line; the value is kept as written,
/// because a specfile may name a file or a URL and both tell which file the
/// Package applies. Conditional sections are not evaluated: every line
/// counts, whatever `%if` surrounds it.
#[must_use]
pub fn parse_patch_names(spec: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in spec.lines() {
        let Some(caps) = PATCH_TAG.captures(line) else {
            continue;
        };
        let Some(name) = caps.get(1) else { continue };
        let name = name.as_str().trim();
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// Parse the raw text of a `.changes` file into a list of [`ChangelogEntry`],
/// newest first.
#[must_use]
pub fn parse_changes(raw: &str) -> Vec<ChangelogEntry> {
    let mut entries = Vec::new();
    let sections = raw.split("\n---");
    for sec in sections {
        let trimmed = sec.trim_start_matches('-').trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut lines = trimmed.lines();
        let Some(first_line) = lines.next() else {
            continue;
        };
        let (date, author) = if let Some((d, a)) = first_line.split_once(" - ")
        {
            let ts =
                parse_changes_date(d.trim()).unwrap_or(Timestamp::UNIX_EPOCH);
            (ts, a.trim().to_string())
        } else {
            (Timestamp::UNIX_EPOCH, first_line.trim().to_string())
        };
        let body: String =
            lines.collect::<Vec<_>>().join("\n").trim().to_string();
        entries.push(ChangelogEntry {
            date,
            author,
            text: body,
        });
    }
    entries
}

// Pattern matching a SUSE security Bug summary:
// `VUL-<n>: CVE-...: <package>: <description>`
const VUL_PATTERN: &str = concat!(
    r"(?i)^VUL-\d+:\s*",
    r"(?:CVE-\d{4}-\d{4,}(?:,\s*|\s+)*)+:\s*",
    r"([a-zA-Z0-9][a-zA-Z0-9._+-:]*):\s*"
);

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static VUL_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(VUL_PATTERN).expect("VUL_PATTERN is valid"));

/// Suggest a [`Package`] name from a Bug's summary, if it follows the
/// SUSE security bug pattern `VUL-<n>: CVE-...: <package>: ...`.
#[must_use]
pub fn suggest_package(summary: &str) -> Option<Package> {
    let caps = VUL_REGEX.captures(summary.trim())?;
    let pkg_name = caps.get(1)?.as_str();
    pkg_name.parse::<Package>().ok()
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
    fn reads_patch_names_from_a_specfile() {
        let spec = "Name:           curl\n\
                    # Patch: not-a-patch-comment.patch\n\
                    Patch0:         curl-CVE-2024-1001.patch\n\
                    Patch1:\tcurl-CVE-2023-9001.patch\n\
                    Patch:          curl-fix-ftp.patch\n\
                    Patch42:        https://example.org/curl-Fix.patch\n\
                    %patch0 -p1\n%patch1 -p1\n";
        assert_eq!(
            parse_patch_names(spec),
            [
                "curl-CVE-2024-1001.patch",
                "curl-CVE-2023-9001.patch",
                "curl-fix-ftp.patch",
                "https://example.org/curl-Fix.patch",
            ]
        );
    }

    #[test]
    fn patch_names_are_deduplicated_and_conditional_on_nothing() {
        let spec = "Patch0: a.patch\n%if 0%{?sle_version}\n\
                    Patch1: b.patch\n%endif\nPatch0: a.patch\n";
        assert_eq!(parse_patch_names(spec), ["a.patch", "b.patch"]);
        assert!(parse_patch_names("Name: curl\n").is_empty());
        assert!(parse_patch_names("").is_empty());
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

    #[test]
    fn parses_changes_entries() {
        let raw = r#"-------------------------------------------------------------------
Mon Oct 26 11:55:32 UTC 2026 - Tomáš Chvátal <tomas.chvatal@gmail.com>

- Make the wcurl subpackage noarch

-------------------------------------------------------------------
Thu Oct 15 13:43:37 UTC 2026 - Pedro Monreal <pmonreal@suse.com>

- Enable also the ftp protocol (bsc#1248984)
"#;
        let entries = parse_changes(raw);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].author,
            "Tomáš Chvátal <tomas.chvatal@gmail.com>"
        );
        assert_eq!(entries[0].date.to_string(), "2026-10-26T11:55:32Z");
        assert!(entries[0].text.contains("wcurl"));
        assert_eq!(entries[1].author, "Pedro Monreal <pmonreal@suse.com>");
        assert_eq!(entries[1].date.to_string(), "2026-10-15T13:43:37Z");
        assert!(entries[1].text.contains("bsc#1248984"));
    }

    #[test]
    fn suggests_packages_from_vul_summaries() {
        assert_eq!(
            suggest_package(
                "VUL-0: CVE-2024-1001: curl: heap overflow in SOCKS5"
            ),
            Some(Package("curl".into()))
        );
        assert_eq!(
            suggest_package(
                "VUL-1: CVE-2024-1002, CVE-2024-1003: openssl-3: side channel"
            ),
            Some(Package("openssl-3".into()))
        );
        assert_eq!(suggest_package("curl: crash on HTTP/2 upgrade"), None);
    }

    #[test]
    fn extracts_changelog_references_cves_and_bugzilla() {
        let entries = vec![
            ChangelogEntry {
                date: jiff::Timestamp::UNIX_EPOCH,
                author: "alice@example.com".into(),
                text: "Security fix for CVE-2024-1001 and bsc#123456".into(),
            },
            ChangelogEntry {
                date: jiff::Timestamp::UNIX_EPOCH,
                author: "bob@example.com".into(),
                text: concat!(
                    "Fix boo#654321, bnc#111222, and ",
                    "CVE-2023-9999 (also CVE-2024-1001)"
                )
                .into(),
            },
        ];
        let (cves, bugs) = extract_changelog_references(&entries);
        let cve_strings: Vec<String> =
            cves.iter().map(ToString::to_string).collect();
        assert_eq!(cve_strings, vec!["CVE-2024-1001", "CVE-2023-9999"]);
        // boo# and bnc# normalise to bsc#, as everywhere else.
        let bug_strings: Vec<String> =
            bugs.iter().map(ToString::to_string).collect();
        assert_eq!(bug_strings, vec!["bsc#123456", "bsc#654321", "bsc#111222"]);
    }
}

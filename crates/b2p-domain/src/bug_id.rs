//! [`BugId`]: the unique identity of a Bug (see GLOSSARY.md).
//!
//! A Bug ID is a prefix naming the Bug Tracker, `#`, then the tracker's own
//! identifier: `bsc#123456`, `jsc#PED-123`, `gh#owner/repo#12`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A Bug Tracker kind, identified by its Bug ID prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tracker {
    /// SUSE Bugzilla (`bsc#`, also written `boo#` or `bnc#`).
    Bugzilla,
    /// SUSE Jira (`jsc#`).
    Jira,
    /// GitHub (`gh#`).
    GitHub,
}

impl Tracker {
    /// The canonical prefix, used as the key of the tracker registry.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Bugzilla => "bsc",
            Self::Jira => "jsc",
            Self::GitHub => "gh",
        }
    }

    /// Parse a prefix, ignoring case. `boo` and `bnc` mean Bugzilla.
    #[must_use]
    pub fn from_prefix(prefix: &str) -> Option<Self> {
        match prefix.to_ascii_lowercase().as_str() {
            "bsc" | "boo" | "bnc" => Some(Self::Bugzilla),
            "jsc" => Some(Self::Jira),
            "gh" => Some(Self::GitHub),
            _ => None,
        }
    }
}

impl fmt::Display for Tracker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.prefix())
    }
}

/// The unique identity of a Bug, always in canonical form.
///
/// `boo#` and `bnc#` are normalised to `bsc#` at parse time, so two spellings
/// of the same Bug are always equal and share their Annotations.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub enum BugId {
    /// `bsc#123456`
    Bugzilla(u64),
    /// `jsc#PED-123`
    Jira {
        /// Project key, upper case (`PED`).
        project: String,
        /// Number inside the project.
        number: u64,
    },
    /// `gh#owner/repo#12`
    GitHub {
        /// Repository owner.
        owner: String,
        /// Repository name.
        repo: String,
        /// Issue or pull request number.
        number: u64,
    },
}

/// Why a string is not a valid [`BugId`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseBugIdError {
    /// The input is empty or only spaces.
    #[error("empty Bug ID")]
    Empty,
    /// There is no `#` between the prefix and the identifier.
    #[error("missing `#` in Bug ID `{0}`")]
    MissingSeparator(String),
    /// The prefix names no known Bug Tracker.
    #[error("unknown Bug Tracker prefix `{0}` (expected bsc, jsc or gh)")]
    UnknownPrefix(String),
    /// The Bugzilla identifier is not a positive number.
    #[error("invalid Bugzilla number `{0}`")]
    InvalidNumber(String),
    /// The Jira identifier is not like `PED-123`.
    #[error("invalid Jira key `{0}` (expected like PED-123)")]
    InvalidJiraKey(String),
    /// The GitHub identifier is not like `owner/repo#12`.
    #[error("invalid GitHub reference `{0}` (expected like owner/repo#12)")]
    InvalidGitHubRef(String),
    /// A bare number was given but the default tracker cannot use one.
    #[error("a bare number cannot identify a Bug on `{0}`")]
    BareNumberUnsupported(Tracker),
}

impl BugId {
    /// The Bug Tracker this Bug lives on.
    #[must_use]
    pub const fn tracker(&self) -> Tracker {
        match self {
            Self::Bugzilla(_) => Tracker::Bugzilla,
            Self::Jira { .. } => Tracker::Jira,
            Self::GitHub { .. } => Tracker::GitHub,
        }
    }

    /// The web URL to view this Bug in a browser.
    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Self::Bugzilla(n) => {
                format!("https://bugzilla.suse.com/show_bug.cgi?id={n}")
            }
            Self::Jira { project, number } => {
                format!("https://jira.suse.com/browse/{project}-{number}")
            }
            Self::GitHub {
                owner,
                repo,
                number,
            } => {
                format!("https://github.com/{owner}/{repo}/issues/{number}")
            }
        }
    }

    /// Parse a Bug ID, accepting a bare number as a Bug of `default`.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseBugIdError`] when the input is not a valid Bug ID.
    pub fn parse_with_default(
        input: &str,
        default: Tracker,
    ) -> Result<Self, ParseBugIdError> {
        let input = input.trim();
        if !input.is_empty() && input.bytes().all(|b| b.is_ascii_digit()) {
            return match default {
                Tracker::Bugzilla => parse_bugzilla(input),
                other => Err(ParseBugIdError::BareNumberUnsupported(other)),
            };
        }
        input.parse()
    }
}

impl FromStr for BugId {
    type Err = ParseBugIdError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.trim();
        if input.is_empty() {
            return Err(ParseBugIdError::Empty);
        }
        let (prefix, rest) = input
            .split_once('#')
            .ok_or_else(|| ParseBugIdError::MissingSeparator(input.into()))?;
        let tracker = Tracker::from_prefix(prefix)
            .ok_or_else(|| ParseBugIdError::UnknownPrefix(prefix.into()))?;
        match tracker {
            Tracker::Bugzilla => parse_bugzilla(rest),
            Tracker::Jira => parse_jira(rest),
            Tracker::GitHub => parse_github(rest),
        }
    }
}

impl TryFrom<String> for BugId {
    type Error = ParseBugIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<BugId> for String {
    fn from(id: BugId) -> Self {
        id.to_string()
    }
}

impl fmt::Display for BugId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bugzilla(n) => write!(f, "bsc#{n}"),
            Self::Jira { project, number } => {
                write!(f, "jsc#{project}-{number}")
            }
            Self::GitHub {
                owner,
                repo,
                number,
            } => {
                write!(f, "gh#{owner}/{repo}#{number}")
            }
        }
    }
}

/// Parse a positive decimal number made only of ASCII digits.
fn parse_number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok().filter(|n| *n > 0)
}

fn parse_bugzilla(s: &str) -> Result<BugId, ParseBugIdError> {
    parse_number(s)
        .map(BugId::Bugzilla)
        .ok_or_else(|| ParseBugIdError::InvalidNumber(s.into()))
}

fn parse_jira(s: &str) -> Result<BugId, ParseBugIdError> {
    let invalid = || ParseBugIdError::InvalidJiraKey(s.into());
    let (project, number) = s.split_once('-').ok_or_else(invalid)?;
    let mut chars = project.chars();
    let valid_project = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid_project {
        return Err(invalid());
    }
    let number = parse_number(number).ok_or_else(invalid)?;
    Ok(BugId::Jira {
        project: project.to_ascii_uppercase(),
        number,
    })
}

fn parse_github(s: &str) -> Result<BugId, ParseBugIdError> {
    let invalid = || ParseBugIdError::InvalidGitHubRef(s.into());
    let (repo_path, number) = s.rsplit_once('#').ok_or_else(invalid)?;
    let (owner, repo) = repo_path.split_once('/').ok_or_else(invalid)?;
    let valid_name = |n: &str| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if !valid_name(owner) || !valid_name(repo) {
        return Err(invalid());
    }
    let number = parse_number(number).ok_or_else(invalid)?;
    Ok(BugId::GitHub {
        owner: owner.into(),
        repo: repo.into(),
        number,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canon(s: &str) -> String {
        s.parse::<BugId>()
            .map(|id| id.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn bugzilla_spellings_are_normalised_to_bsc() {
        assert_eq!(canon("bsc#1"), "bsc#1");
        assert_eq!(canon("boo#1"), "bsc#1");
        assert_eq!(canon("bnc#123456"), "bsc#123456");
        assert_eq!(canon("BOO#7"), "bsc#7");
    }

    #[test]
    fn boo_and_bsc_are_the_same_bug() {
        assert_eq!("boo#5".parse::<BugId>(), "bsc#5".parse::<BugId>());
    }

    #[test]
    fn jira_and_github_round_trip() {
        assert_eq!(canon("jsc#PED-123"), "jsc#PED-123");
        assert_eq!(canon("jsc#ped-9"), "jsc#PED-9");
        assert_eq!(canon("gh#a/b#3"), "gh#a/b#3");
        assert_eq!(canon("gh#val4oss/bug2pack#12"), "gh#val4oss/bug2pack#12");
    }

    #[test]
    fn surrounding_spaces_are_ignored() {
        assert_eq!(canon("  bsc#42 "), "bsc#42");
    }

    #[test]
    fn bug_urls_match_trackers() {
        assert_eq!(
            BugId::Bugzilla(1_000_001).url(),
            "https://bugzilla.suse.com/show_bug.cgi?id=1000001"
        );
        assert_eq!(
            BugId::Jira {
                project: "PED".into(),
                number: 123
            }
            .url(),
            "https://jira.suse.com/browse/PED-123"
        );
        assert_eq!(
            BugId::GitHub {
                owner: "val4oss".into(),
                repo: "bug2pack".into(),
                number: 12
            }
            .url(),
            "https://github.com/val4oss/bug2pack/issues/12"
        );
    }

    #[test]
    fn bare_number_uses_the_default_tracker() {
        assert_eq!(
            BugId::parse_with_default("123456", Tracker::Bugzilla),
            Ok(BugId::Bugzilla(123_456))
        );
        assert_eq!(
            BugId::parse_with_default("jsc#PED-1", Tracker::Bugzilla),
            Ok(BugId::Jira {
                project: "PED".into(),
                number: 1
            })
        );
        assert_eq!(
            BugId::parse_with_default("12", Tracker::GitHub),
            Err(ParseBugIdError::BareNumberUnsupported(Tracker::GitHub))
        );
    }

    #[test]
    fn invalid_inputs_give_typed_errors() {
        use ParseBugIdError::*;
        let parse = |s: &str| s.parse::<BugId>();
        assert_eq!(parse(""), Err(Empty));
        assert_eq!(parse("   "), Err(Empty));
        assert_eq!(parse("123"), Err(MissingSeparator("123".into())));
        assert_eq!(parse("xyz#1"), Err(UnknownPrefix("xyz".into())));
        assert_eq!(parse("bsc#"), Err(InvalidNumber(String::new())));
        assert_eq!(parse("bsc#0"), Err(InvalidNumber("0".into())));
        assert_eq!(parse("bsc#-1"), Err(InvalidNumber("-1".into())));
        assert_eq!(parse("bsc#12a"), Err(InvalidNumber("12a".into())));
        assert_eq!(
            parse("bsc#99999999999999999999999"),
            Err(InvalidNumber("99999999999999999999999".into()))
        );
        assert_eq!(parse("jsc#PED"), Err(InvalidJiraKey("PED".into())));
        assert_eq!(parse("jsc#1-2"), Err(InvalidJiraKey("1-2".into())));
        assert_eq!(parse("gh#a/b"), Err(InvalidGitHubRef("a/b".into())));
        assert_eq!(parse("gh#a#3"), Err(InvalidGitHubRef("a#3".into())));
        assert_eq!(parse("gh#/b#3"), Err(InvalidGitHubRef("/b#3".into())));
    }

    #[test]
    fn error_messages_are_readable() {
        let err = "xyz#1".parse::<BugId>().unwrap_err();
        assert_eq!(
            err.to_string(),
            "unknown Bug Tracker prefix `xyz` (expected bsc, jsc or gh)"
        );
    }

    #[test]
    fn tracker_prefix_is_the_registry_key() {
        let id: BugId = "boo#1".parse().unwrap_or(BugId::Bugzilla(0));
        assert_eq!(id.tracker().prefix(), "bsc");
    }
}

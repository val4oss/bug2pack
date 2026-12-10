//! [`Rule`]: the condition deciding membership of a Group (ADR 0003).
//!
//! A Rule is written as a one-line expression, for example
//! `summary ~ "^VUL-0: CVE" and open`. The grammar is in `docs/TDD.md`.

mod lexer;
mod parser;

use std::str::FromStr;

use regex::Regex;
use thiserror::Error;

use crate::{Bug, Package, Tag};

/// A syntax or validation error in a Rule, with where it happened.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("at column {column}: {message}")]
pub struct RuleError {
    column: usize,
    message: String,
}

impl RuleError {
    fn new(column: usize, message: impl Into<String>) -> Self {
        Self {
            column,
            message: message.into(),
        }
    }

    /// 1-based column, counted in characters, where the problem starts.
    #[must_use]
    pub const fn column(&self) -> usize {
        self.column
    }

    /// What is wrong and what was expected.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// A Bug field a Rule can compare with `=`, `!=` or `~`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The canonical Bug ID.
    Id,
    /// The summary.
    Summary,
    /// The tracker's native Status.
    Status,
    /// The priority.
    Priority,
    /// The severity.
    Severity,
    /// The assignee.
    Assignee,
    /// The reporter.
    Reporter,
    /// The deadline date, if set.
    Deadline,
}

impl Field {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "id" => Self::Id,
            "summary" => Self::Summary,
            "status" => Self::Status,
            "priority" => Self::Priority,
            "severity" => Self::Severity,
            "assignee" => Self::Assignee,
            "reporter" => Self::Reporter,
            "deadline" | "dateline" => Self::Deadline,
            _ => return None,
        })
    }

    fn value(self, bug: &Bug) -> Option<String> {
        match self {
            Self::Id => Some(bug.id.to_string()),
            Self::Summary => Some(bug.summary.clone()),
            Self::Status => Some(bug.status.native().to_owned()),
            Self::Priority => bug.priority.clone(),
            Self::Severity => bug.severity.clone(),
            Self::Assignee => bug.assignee.clone(),
            Self::Reporter => bug.reporter.clone(),
            Self::Deadline => bug.deadline.as_ref().map(ToString::to_string),
        }
    }
}

/// A collection a Rule can test with `has`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetField {
    /// The Maintainer's Tags on the Bug.
    Tag,
    /// The Packages the Bug is linked to.
    Package,
    /// The CVEs the Bug tracks.
    Cve,
    /// The people with a Needinfo Request on the Bug.
    Needinfo,
}

impl SetField {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "tag" | "tags" => Self::Tag,
            "package" | "packages" => Self::Package,
            "cve" | "cves" => Self::Cve,
            "needinfo" => Self::Needinfo,
            _ => return None,
        })
    }
}

/// Convert glob wildcards (* and ?) to regex equivalents while preserving
/// existing regex syntax.
#[must_use]
pub fn wildcard_to_regex(pat: &str) -> String {
    let mut out = String::new();
    let mut prev = '\0';
    for c in pat.chars() {
        match c {
            '*' if prev != '.' && prev != '\\' => {
                out.push_str(".*");
            }
            '?' if !matches!(prev, '(' | '*' | '+' | '\\') => {
                out.push('.');
            }
            _ => {
                out.push(c);
            }
        }
        prev = c;
    }
    out
}

/// A compiled regular expression that remembers its source text.
#[derive(Debug, Clone)]
pub struct Pattern {
    source: String,
    regex: Regex,
}

impl Pattern {
    /// Build a pattern from source string, converting glob wildcards (* and ?)
    /// to regex equivalents if needed.
    pub fn new(source: impl Into<String>) -> Result<Self, regex::Error> {
        let source = source.into();
        let regex_str = wildcard_to_regex(&source);
        let regex = Regex::new(&regex_str)?;
        Ok(Self { source, regex })
    }

    /// The regular expression as written.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl Eq for Pattern {}

/// How a field is compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Test {
    /// `=`: equal, ignoring case.
    Equals(String),
    /// `!=`: not equal (also true when the field is absent).
    NotEquals(String),
    /// `~`: matches the regular expression.
    Matches(Pattern),
}

/// A parsed Rule: the expression tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// All of the sub-rules hold.
    And(Vec<Rule>),
    /// At least one of the sub-rules holds.
    Or(Vec<Rule>),
    /// The sub-rule does not hold.
    Not(Box<Rule>),
    /// The Bug's Status is Open.
    Open,
    /// The Bug's Status is Closed.
    Closed,
    /// `field op "value"`
    Compare {
        /// The field read from the Bug.
        field: Field,
        /// The comparison.
        test: Test,
    },
    /// `field has "value"`
    Has {
        /// The collection searched.
        field: SetField,
        /// The value looked for, already normalised.
        value: String,
    },
    /// `field ~= "pattern"`
    SetMatches {
        /// The collection field.
        field: SetField,
        /// The pattern it must match.
        pattern: Pattern,
    },
    /// `field = ""` (empty collection)
    SetEmpty(SetField),
}

/// Everything a Rule can look at: a Bug and the Annotations on it.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// The Bug.
    pub bug: &'a Bug,
    /// The Maintainer's Tags on it.
    pub tags: &'a [Tag],
    /// The Packages it is linked to.
    pub packages: &'a [Package],
}

impl Rule {
    /// Does `candidate` satisfy this Rule?
    #[must_use]
    pub fn evaluate(&self, candidate: &Candidate<'_>) -> bool {
        let bug = candidate.bug;
        match self {
            Self::And(rules) => rules.iter().all(|r| r.evaluate(candidate)),
            Self::Or(rules) => rules.iter().any(|r| r.evaluate(candidate)),
            Self::Not(rule) => !rule.evaluate(candidate),
            Self::Open => bug.status.is_open(),
            Self::Closed => !bug.status.is_open(),
            Self::Compare { field, test } => {
                let value = field.value(bug);
                match test {
                    Test::Equals(want) => value.is_some_and(|v| same(&v, want)),
                    Test::NotEquals(want) => {
                        !value.is_some_and(|v| same(&v, want))
                    }
                    Test::Matches(p) => {
                        value.is_some_and(|v| p.regex.is_match(&v))
                    }
                }
            }
            Self::Has { field, value } => match field {
                SetField::Tag => {
                    candidate.tags.iter().any(|t| same(t.name(), value))
                }
                SetField::Package => {
                    candidate.packages.iter().any(|p| same(p.as_str(), value))
                }
                SetField::Cve => {
                    bug.cves.iter().any(|c| same(&c.to_string(), value))
                }
                SetField::Needinfo => {
                    bug.needinfo.iter().any(|n| same(&n.requestee, value))
                }
            },
            Self::SetMatches { field, pattern } => match field {
                SetField::Tag => candidate
                    .tags
                    .iter()
                    .any(|t| pattern.regex.is_match(t.name())),
                SetField::Package => candidate
                    .packages
                    .iter()
                    .any(|p| pattern.regex.is_match(p.as_str())),
                SetField::Cve => bug
                    .cves
                    .iter()
                    .any(|c| pattern.regex.is_match(&c.to_string())),
                SetField::Needinfo => bug
                    .needinfo
                    .iter()
                    .any(|n| pattern.regex.is_match(&n.requestee)),
            },
            Self::SetEmpty(field) => match field {
                SetField::Tag => candidate.tags.is_empty(),
                SetField::Package => candidate.packages.is_empty(),
                SetField::Cve => bug.cves.is_empty(),
                SetField::Needinfo => bug.needinfo.is_empty(),
            },
        }
    }
}

/// Case-insensitive equality.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl std::fmt::Display for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id => write!(f, "id"),
            Self::Summary => write!(f, "summary"),
            Self::Status => write!(f, "status"),
            Self::Priority => write!(f, "priority"),
            Self::Severity => write!(f, "severity"),
            Self::Assignee => write!(f, "assignee"),
            Self::Reporter => write!(f, "reporter"),
            Self::Deadline => write!(f, "deadline"),
        }
    }
}

impl std::fmt::Display for SetField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tag => write!(f, "tag"),
            Self::Package => write!(f, "package"),
            Self::Cve => write!(f, "cve"),
            Self::Needinfo => write!(f, "needinfo"),
        }
    }
}

impl std::fmt::Display for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => write!(f, "open"),
            Self::Closed => write!(f, "closed"),
            Self::Not(inner) => write!(f, "not ({inner})"),
            Self::And(rules) => {
                let parts: Vec<String> =
                    rules.iter().map(ToString::to_string).collect();
                write!(f, "{}", parts.join(" and "))
            }
            Self::Or(rules) => {
                let parts: Vec<String> =
                    rules.iter().map(ToString::to_string).collect();
                write!(f, "{}", parts.join(" or "))
            }
            Self::Compare { field, test } => match test {
                Test::Equals(val) => write!(f, "{field} = {val:?}"),
                Test::NotEquals(val) => write!(f, "{field} != {val:?}"),
                Test::Matches(pat) => write!(f, "{field} ~ {:?}", pat.source()),
            },
            Self::Has { field, value } => write!(f, "{field} has {value:?}"),
            Self::SetMatches { field, pattern } => {
                write!(f, "{field} ~= {:?}", pattern.source())
            }
            Self::SetEmpty(field) => write!(f, "{field} = \"\""),
        }
    }
}

impl FromStr for Rule {
    type Err = RuleError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parser::parse(input)
    }
}

#[cfg(test)]
mod tests;

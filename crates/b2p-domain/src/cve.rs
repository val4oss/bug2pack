//! [`Cve`]: a public vulnerability identifier, `CVE-YYYY-NNNN...`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A validated CVE identifier, stored in canonical (upper case) form.
///
/// The only way to build one is [`FromStr`], so a `Cve` is always valid.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct Cve {
    year: u16,
    number: u64,
}

/// Why a string is not a valid [`Cve`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid CVE `{0}` (expected CVE-YYYY-NNNN with at least 4 digits)")]
pub struct ParseCveError(String);

impl Cve {
    /// The four-digit year part.
    #[must_use]
    pub const fn year(&self) -> u16 {
        self.year
    }

    /// The sequence number part.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }
}

impl FromStr for Cve {
    type Err = ParseCveError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let err = || ParseCveError(input.into());
        let parts: Vec<&str> = input.trim().split('-').collect();
        let [prefix, year, number] = parts.as_slice() else {
            return Err(err());
        };
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if !prefix.eq_ignore_ascii_case("CVE")
            || year.len() != 4
            || !digits(year)
            || number.len() < 4
            || !digits(number)
        {
            return Err(err());
        }
        Ok(Self {
            year: year.parse().map_err(|_| err())?,
            number: number.parse().map_err(|_| err())?,
        })
    }
}

impl TryFrom<String> for Cve {
    type Error = ParseCveError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Cve> for String {
    fn from(cve: Cve) -> Self {
        cve.to_string()
    }
}

impl fmt::Display for Cve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CVE-{}-{:04}", self.year, self.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_cves_round_trip() {
        for s in ["CVE-2024-1234", "CVE-2024-123456", "CVE-1999-0001"] {
            assert_eq!(s.parse::<Cve>().map(|c| c.to_string()), Ok(s.into()));
        }
    }

    #[test]
    fn lower_case_is_normalised() {
        let cve: Result<Cve, _> = " cve-2024-1234 ".parse();
        assert_eq!(cve.map(|c| c.to_string()), Ok("CVE-2024-1234".into()));
    }

    #[test]
    fn accessors_expose_the_parts() {
        let cve: Cve = "CVE-2024-123456".parse().unwrap();
        assert_eq!((cve.year(), cve.number()), (2024, 123_456));
    }

    #[test]
    fn invalid_cves_are_rejected() {
        for s in [
            "",
            "CVE",
            "CVE-2024",
            "CVE-24-1234",
            "CVE-2024-123",
            "CVE-2024-12a4",
            "CVE-2024-1234-5",
            "XVE-2024-1234",
            "CVE-2024-99999999999999999999999",
        ] {
            assert!(s.parse::<Cve>().is_err(), "{s} should be invalid");
        }
    }
}

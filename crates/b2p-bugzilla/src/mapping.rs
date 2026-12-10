//! Mapping from Bugzilla DTOs to `b2p-domain` entities.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use b2p_domain::{
    ActivityEntry, Bug, BugId, Comment, Cve, NeedinfoRequest, Openness,
    QA_CONTACT, Status,
};
use jiff::Timestamp;
use jiff::civil::Date;
use regex::Regex;

use crate::dto::{BugDto, CommentDto, HistoryItemDto};

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static CVE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bCVE-\d{4}-\d{4,}\b").expect("valid CVE regex")
});

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static REPLY_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\(in reply to .*?comment\s*#(\d+)\)")
        .expect("valid reply regex")
});

/// Parse a Bugzilla date string into a [`Timestamp`].
pub fn parse_timestamp(s: &str) -> Option<Timestamp> {
    s.parse::<Timestamp>().ok()
}

/// Parse a Bugzilla date string into a [`Date`].
pub fn parse_date(s: &str) -> Option<Date> {
    let date_str = s.split('T').next().unwrap_or(s);
    date_str.parse::<Date>().ok()
}

/// Determine whether a Bugzilla status denotes an open or closed Bug.
pub fn derive_openness(status: &str, is_open: Option<bool>) -> Openness {
    match status.to_ascii_uppercase().as_str() {
        "NEW" | "CONFIRMED" | "IN_PROGRESS" | "REOPENED" | "NEEDINFO"
        | "UNCONFIRMED" | "ASSIGNED" => Openness::Open,
        "RESOLVED" | "VERIFIED" | "CLOSED" => Openness::Closed,
        _ => {
            if is_open.unwrap_or(true) {
                Openness::Open
            } else {
                Openness::Closed
            }
        }
    }
}

/// Extract CVEs from a list of alias strings and a summary text.
pub fn extract_cves(aliases: &[String], summary: &str) -> Vec<Cve> {
    let mut cves = Vec::new();
    for alias in aliases {
        if let Ok(cve) = alias.parse::<Cve>() {
            cves.push(cve);
        }
    }
    for mat in CVE_REGEX.find_iter(summary) {
        if let Ok(cve) = mat.as_str().parse::<Cve>() {
            cves.push(cve);
        }
    }
    cves.sort();
    cves.dedup();
    cves
}

/// Detect the comment number that `text` replies to, if indicated.
pub fn detect_reply(text: &str) -> Option<u32> {
    REPLY_REGEX
        .captures(text)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
}

/// Convert a [`BugDto`] to a domain [`Bug`], without comments or activity.
pub fn map_bug(dto: BugDto) -> Bug {
    let openness = derive_openness(&dto.status, dto.is_open);
    let status = Status::new(dto.status, openness);
    let resolution = if dto.resolution.trim().is_empty() {
        None
    } else {
        Some(dto.resolution)
    };
    let cves = extract_cves(&dto.alias, &dto.summary);

    let mut needinfo = Vec::new();
    for flag in dto.flags {
        if flag.name.eq_ignore_ascii_case("needinfo") && flag.status == "?" {
            needinfo.push(NeedinfoRequest {
                requestee: flag.requestee.unwrap_or_default(),
                requester: flag.setter.unwrap_or_default(),
                date: flag
                    .creation_date
                    .as_deref()
                    .and_then(parse_timestamp)
                    .unwrap_or(Timestamp::UNIX_EPOCH),
            });
        }
    }

    let mut extra = BTreeMap::new();
    if let Some(product) = dto.product
        && !product.is_empty()
    {
        extra.insert("product".into(), product);
    }
    if let Some(component) = dto.component
        && !component.is_empty()
    {
        extra.insert("component".into(), component);
    }
    if let Some(qa_contact) = dto.qa_contact
        && !qa_contact.is_empty()
    {
        extra.insert(QA_CONTACT.into(), qa_contact);
    }

    Bug {
        id: BugId::Bugzilla(dto.id),
        summary: dto.summary,
        status,
        resolution,
        priority: dto.priority.filter(|s| !s.is_empty()),
        severity: dto.severity.filter(|s| !s.is_empty()),
        assignee: dto.assigned_to.filter(|s| !s.is_empty()),
        reporter: dto.creator.filter(|s| !s.is_empty()),
        created: dto.creation_time.as_deref().and_then(parse_timestamp),
        updated: dto.last_change_time.as_deref().and_then(parse_timestamp),
        deadline: dto
            .deadline
            .as_deref()
            .filter(|s| !s.is_empty())
            .and_then(parse_date),
        cc: dto.cc,
        cves,
        needinfo,
        comments: Vec::new(),
        activity: Vec::new(),
        extra,
        stale: false,
    }
}

/// Convert [`CommentDto`]s into domain [`Comment`]s sorted by number.
pub fn map_comments(mut dtos: Vec<CommentDto>) -> Vec<Comment> {
    dtos.sort_by_key(|c| c.count);
    dtos.into_iter()
        .map(|c| {
            let replies_to = detect_reply(&c.text);
            Comment {
                number: c.count,
                author: c.creator,
                date: c
                    .creation_time
                    .as_deref()
                    .and_then(parse_timestamp)
                    .unwrap_or(Timestamp::UNIX_EPOCH),
                text: c.text,
                private: c.is_private,
                replies_to,
            }
        })
        .collect()
}

/// Convert history items into domain [`ActivityEntry`] records.
pub fn map_history(mut history: Vec<HistoryItemDto>) -> Vec<ActivityEntry> {
    let mut entries = Vec::new();
    // Sort change sets chronologically if timestamps are present.
    history.sort_by(|a, b| a.when.cmp(&b.when));
    for item in history {
        let when = item
            .when
            .as_deref()
            .and_then(parse_timestamp)
            .unwrap_or(Timestamp::UNIX_EPOCH);
        for change in item.changes {
            entries.push(ActivityEntry {
                who: item.who.clone(),
                when,
                field: change.field_name,
                old: change.removed,
                new: change.added,
            });
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::{BugsResponse, ChangeDto};

    #[test]
    fn maps_bug_example() {
        let json = include_str!("../tests/fixtures/bug_example.json");
        let resp: BugsResponse = serde_json::from_str(json).unwrap();
        let bug = map_bug(resp.bugs.into_iter().next().unwrap());

        assert_eq!(bug.id, BugId::Bugzilla(1_000_001));
        assert_eq!(bug.status.native(), "NEW");
        assert_eq!(bug.status.openness(), Openness::Open);
        assert_eq!(bug.resolution, None);
        assert_eq!(bug.assignee.as_deref(), Some("alice@example.com"));
        assert_eq!(bug.reporter.as_deref(), Some("bob@example.com"));
        assert_eq!(bug.cc, vec!["carol@example.org".to_string()]);
        assert_eq!(
            bug.extra.get("product").unwrap(),
            "SUSE Linux Enterprise Server 15 SP6"
        );
        assert_eq!(bug.extra.get("component").unwrap(), "Network");
        assert_eq!(bug.deadline, Some(Date::constant(2024, 4, 15)));
    }

    #[test]
    fn parses_dates_in_various_formats() {
        assert_eq!(parse_date("2024-05-01"), Some(Date::constant(2024, 5, 1)));
        assert_eq!(
            parse_date("2024-05-01T12:00:00Z"),
            Some(Date::constant(2024, 5, 1))
        );
        assert_eq!(parse_date(""), None);
        assert_eq!(parse_date("invalid-date"), None);
    }

    #[test]
    fn extracts_cves_from_alias_and_summary() {
        let aliases = vec!["CVE-2024-1001".into(), "not-a-cve".into()];
        let summary =
            "VUL-0: CVE-2024-1002: curl: fix buffer overflow (CVE-2024-1001)";
        let cves = extract_cves(&aliases, summary);
        assert_eq!(
            cves,
            vec![
                "CVE-2024-1001".parse().unwrap(),
                "CVE-2024-1002".parse().unwrap(),
            ]
        );
    }

    #[test]
    fn detects_reply_markers() {
        let text1 = "(In reply to Alice from comment #3)\nSounds good.";
        let text2 = "(in reply to comment #12)\nThanks.";
        let text3 = "No reply marker here.";
        assert_eq!(detect_reply(text1), Some(3));
        assert_eq!(detect_reply(text2), Some(12));
        assert_eq!(detect_reply(text3), None);
    }

    #[test]
    fn maps_comments_with_replies() {
        let dtos = vec![
            CommentDto {
                id: 101,
                bug_id: 123,
                count: 1,
                text: "(In reply to author from comment #0)\nReply text".into(),
                creator: "alice@example.com".into(),
                creation_time: Some("2024-03-02T10:00:00Z".into()),
                is_private: true,
            },
            CommentDto {
                id: 100,
                bug_id: 123,
                count: 0,
                text: "Original description".into(),
                creator: "bob@example.com".into(),
                creation_time: Some("2024-03-01T10:00:00Z".into()),
                is_private: false,
            },
        ];

        let comments = map_comments(dtos);
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0].number, 0);
        assert!(!comments[0].private);
        assert_eq!(comments[0].replies_to, None);

        assert_eq!(comments[1].number, 1);
        assert!(comments[1].private);
        assert_eq!(comments[1].replies_to, Some(0));
    }

    #[test]
    fn maps_history_entries() {
        let history = vec![HistoryItemDto {
            when: Some("2024-03-03T12:00:00Z".into()),
            who: "alice@example.com".into(),
            changes: vec![ChangeDto {
                field_name: "status".into(),
                added: "IN_PROGRESS".into(),
                removed: "NEW".into(),
            }],
        }];
        let entries = map_history(history);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].field, "status");
        assert_eq!(entries[0].old, "NEW");
        assert_eq!(entries[0].new, "IN_PROGRESS");
    }

    #[test]
    fn derives_openness_for_standard_and_legacy_statuses() {
        assert_eq!(derive_openness("NEW", None), Openness::Open);
        assert_eq!(derive_openness("CONFIRMED", None), Openness::Open);
        assert_eq!(derive_openness("IN_PROGRESS", None), Openness::Open);
        assert_eq!(derive_openness("ASSIGNED", None), Openness::Open);
        assert_eq!(derive_openness("UNCONFIRMED", None), Openness::Open);
        assert_eq!(derive_openness("RESOLVED", None), Openness::Closed);
        assert_eq!(derive_openness("VERIFIED", None), Openness::Closed);
        assert_eq!(derive_openness("CLOSED", None), Openness::Closed);
    }
}

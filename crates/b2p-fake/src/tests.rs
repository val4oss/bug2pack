use std::time::Duration;

use b2p_app::contract::{
    BugTrackerExpectations, BuildServiceExpectations, check_annotation_store,
    check_bug_tracker, check_build_service, check_cache,
};
use b2p_app::{AppError, BugTracker, BuildService, TrackerQuery};
use b2p_domain::{Bug, BugId, Codestream, Openness, Role, build_threads};

use crate::*;

fn bug_id(s: &str) -> BugId {
    s.parse().unwrap()
}

fn tracker() -> FakeBugTracker {
    FakeBugTracker::bundled()
}

// --- Port contract tests (shared with the real adapters) -----------------

#[tokio::test]
async fn fake_bug_tracker_honours_the_contract() {
    check_bug_tracker(
        &tracker(),
        &BugTrackerExpectations {
            known_bug: bug_id("bsc#1000001"),
            known_summary: "curl: crash on HTTP/2 upgrade with an empty \
                            Host header"
                .into(),
            keyword: "HTTP/2".into(),
            missing_bug: bug_id(example::MISSING_BUG),
            unmatched_keyword: "zzzunmatched".into(),
            email: example::MAINTAINER.into(),
        },
    )
    .await;
}

#[tokio::test]
async fn fake_build_service_honours_the_contract() {
    let cases: [(&str, &str, &[&str]); 2] = [
        (
            "obs",
            "openSUSE:Factory",
            &["curl-CVE-2024-1001.patch", "curl-fix-ftp.patch"],
        ),
        (
            "ibs",
            "SUSE:SLE-15-SP6:Update",
            &["curl-CVE-2024-1001.patch"],
        ),
    ];
    for (instance, project, patches) in cases {
        check_build_service(
            &FakeBuildService::bundled(instance),
            &BuildServiceExpectations {
                package: "curl".parse().unwrap(),
                codestream: Codestream::new(instance, project),
                missing_package: "no-such-package".parse().unwrap(),
                patches: patches.iter().map(|p| (*p).to_string()).collect(),
            },
        )
        .await;
    }
}

#[tokio::test]
async fn in_memory_annotation_store_honours_the_contract() {
    check_annotation_store(&InMemoryAnnotationStore::new()).await;
}

#[tokio::test]
async fn in_memory_cache_honours_the_contract() {
    check_cache(&InMemoryCache::new()).await;
}

// --- The bundled fixtures cover what the plan asks for -------------------

async fn all_bugs() -> Vec<Bug> {
    let t = tracker();
    let mut bugs = Vec::new();
    for n in 1..=30 {
        bugs.push(t.get_bug(&BugId::Bugzilla(1_000_000 + n)).await.unwrap());
    }
    bugs
}

#[tokio::test]
async fn fixtures_hold_thirty_bugs_with_both_openness_values() {
    let bugs = all_bugs().await;
    assert_eq!(bugs.len(), example::BUG_COUNT);
    assert!(bugs.iter().any(|b| b.status.openness() == Openness::Open));
    assert!(bugs.iter().any(|b| b.status.openness() == Openness::Closed));
}

/// The Statuses of SUSE Bugzilla that b2p knows (see the TDD).
const STATUSES: [&str; 7] = [
    "NEW",
    "CONFIRMED",
    "IN_PROGRESS",
    "RESOLVED",
    "REOPENED",
    "NEEDINFO",
    "VERIFIED",
];

/// The Resolutions of SUSE Bugzilla (see the TDD).
const RESOLUTIONS: [&str; 6] = [
    "FIXED",
    "INVALID",
    "WONTFIX",
    "DUPLICATE",
    "WORKSFORME",
    "MOVED",
];

#[tokio::test]
async fn fixtures_follow_the_status_and_resolution_lists() {
    let bugs = all_bugs().await;
    for bug in &bugs {
        let status = bug.status.native();
        assert!(STATUSES.contains(&status), "{}: {status}", bug.id);
        // A Resolution is set once a Bug is RESOLVED, and VERIFIED keeps it.
        match (status, bug.resolution.as_deref()) {
            ("RESOLVED" | "VERIFIED", Some(r)) => {
                assert!(RESOLUTIONS.contains(&r), "{}: {r}", bug.id);
                assert_eq!(bug.status.openness(), Openness::Closed);
            }
            ("RESOLVED" | "VERIFIED", None) => {
                panic!("{}: {status} without a Resolution", bug.id)
            }
            (_, Some(r)) => panic!("{}: {status} with {r}", bug.id),
            (_, None) => assert!(bug.status.is_open(), "{}", bug.id),
        }
    }
    // Every Status and a few Resolutions are exercised by the fixtures.
    for status in STATUSES {
        assert!(bugs.iter().any(|b| b.status.native() == status), "{status}");
    }
    let resolutions: Vec<_> = bugs
        .iter()
        .filter_map(|b| b.resolution.as_deref())
        .collect();
    for r in ["FIXED", "WONTFIX", "DUPLICATE"] {
        assert!(resolutions.contains(&r), "{r}");
    }
}

#[tokio::test]
async fn fixtures_cover_cves_private_comments_replies_and_needinfo() {
    let bugs = all_bugs().await;
    assert!(bugs.iter().any(|b| {
        b.summary.starts_with("VUL-0: CVE-") && !b.cves.is_empty()
    }));
    assert!(bugs.iter().any(|b| b.cves.len() > 1));
    assert!(bugs.iter().any(|b| b.comments.iter().any(|c| c.private)));
    assert!(bugs.iter().any(|b| !b.needinfo.is_empty()));
    // A Reply to a Private Comment exists and is private (glossary rule).
    let private_reply = bugs.iter().any(|b| {
        b.comments.iter().any(|c| {
            c.private
                && c.replies_to.is_some_and(|n| {
                    b.comments.iter().any(|p| p.number == n && p.private)
                })
        })
    });
    assert!(private_reply);
    // Nested Replies: some Thread reaches depth 3 or more.
    let deepest = bugs
        .iter()
        .flat_map(|b| build_threads(&b.comments))
        .flat_map(|t| t.entries().iter().map(|e| e.depth).collect::<Vec<_>>())
        .max();
    assert!(deepest >= Some(3), "deepest Thread: {deepest:?}");
}

#[tokio::test]
async fn fixtures_cover_long_and_unicode_text() {
    let bugs = all_bugs().await;
    assert!(bugs.iter().any(|b| b.summary.chars().count() > 150));
    assert!(
        bugs.iter()
            .any(|b| b.comments.iter().any(|c| c.text.len() > 2000))
    );
    assert!(bugs.iter().any(|b| b.summary.contains("日本語")));
}

#[tokio::test]
async fn one_email_matches_a_bug_in_several_roles() {
    let hits = tracker()
        .search(&TrackerQuery::Email(example::MAINTAINER.to_uppercase()))
        .await
        .unwrap();
    let all_roles = hits
        .iter()
        .find(|h| h.bug.id == bug_id(example::ALL_ROLES_BUG))
        .map(|h| h.roles.clone());
    assert_eq!(
        all_roles,
        Some(vec![
            Role::Assignee,
            Role::Reporter,
            Role::Cc,
            Role::Needinfo
        ])
    );
    // List-level data only: Comments and Activity are left out of hits.
    assert!(hits.iter().all(|h| h.bug.comments.is_empty()));
}

#[tokio::test]
async fn a_private_bug_is_unavailable_not_missing() {
    let t = tracker();
    assert!(matches!(
        t.get_bug(&bug_id(example::PRIVATE_BUG)).await,
        Err(AppError::Unauthorised(_))
    ));
    assert!(matches!(
        t.get_bug(&bug_id(example::MISSING_BUG)).await,
        Err(AppError::NotFound(_))
    ));
}

#[tokio::test]
async fn fixtures_are_anonymised() {
    for json in [crate::fixtures::BUGS_JSON, crate::fixtures::BUILD_JSON] {
        for word in
            json.split(|c: char| !(c.is_alphanumeric() || "@._-".contains(c)))
        {
            if let Some((_, domain)) = word.split_once('@') {
                assert!(
                    domain == "example.com" || domain == "example.org",
                    "real-looking address: {word}"
                );
            }
        }
    }
}

#[tokio::test]
async fn build_fixtures_reference_fixture_bugs_and_cves() {
    let curl = "curl".parse().unwrap();
    let factory = Codestream::new("obs", "openSUSE:Factory");
    let sp5 = Codestream::new("ibs", "SUSE:SLE-15-SP5:Update");
    let obs = FakeBuildService::bundled("obs");
    let ibs = FakeBuildService::bundled("ibs");

    let new = obs.package_info(&curl, &factory).await.unwrap();
    let old = ibs.package_info(&curl, &sp5).await.unwrap();
    let text = |i: &b2p_app::PackageInfo| {
        i.changelog
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(text(&new).contains("CVE-2024-1001"));
    assert!(text(&new).contains("bsc#1000002"));
    // The older Codestream does not mention the fix yet.
    assert!(!text(&old).contains("CVE-2024-1001"));
    // Each instance only serves its own Codestreams.
    assert!(matches!(
        obs.package_info(&curl, &sp5).await,
        Err(AppError::NotFound(_))
    ));
}

// --- Latency and failure injection ---------------------------------------

#[tokio::test(start_paused = true)]
async fn latency_delays_every_call() {
    let t = tracker();
    t.faults().set_latency(Duration::from_secs(5));
    let start = tokio::time::Instant::now();
    t.get_bug(&bug_id("bsc#1000001")).await.unwrap();
    assert!(start.elapsed() >= Duration::from_secs(5));
}

#[tokio::test]
async fn injected_failures_can_be_cleared_while_running() {
    let t = tracker();
    let faults = t.faults().clone();
    let down = AppError::Unreachable {
        service: "fake bugzilla".into(),
        reason: "injected".into(),
    };
    faults.fail_with(down.clone());
    assert_eq!(t.get_bug(&bug_id("bsc#1000001")).await, Err(down.clone()));
    assert_eq!(
        t.search(&TrackerQuery::Keywords("curl".into())).await,
        Err(down)
    );
    faults.recover();
    assert!(t.get_bug(&bug_id("bsc#1000001")).await.is_ok());
}

#[tokio::test]
async fn build_service_failures_are_injectable_too() {
    let svc = FakeBuildService::bundled("ibs");
    svc.faults().fail_with(AppError::Unreachable {
        service: "ibs".into(),
        reason: "no VPN".into(),
    });
    let r = svc
        .package_info(
            &"curl".parse().unwrap(),
            &Codestream::new("ibs", "SUSE:SLE-15-SP6:Update"),
        )
        .await;
    assert!(matches!(r, Err(AppError::Unreachable { .. })));
}

#[tokio::test]
async fn in_memory_draft_store_honours_the_contract() {
    b2p_app::contract::check_draft_store(&InMemoryDraftStore::new()).await;
}

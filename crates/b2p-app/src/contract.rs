//! Port contract tests, shared by every implementation of a port.
//!
//! Each `check_*` function asserts the behaviour that all implementations
//! of a port must have, whatever they talk to: the in-memory fakes run them
//! today, the real adapters (on recorded responses) run them later. They
//! take the facts they need (which Bug exists, ...) as parameters, because
//! each implementation is loaded with different data.
//!
//! Only compiled with the `test-support` feature, from tests.

use b2p_domain::{
    BugId, BugUpdate, Codestream, NewComment, Note, Package, PackageLink, Tag,
};
use jiff::Timestamp;

use crate::{
    AnnotationStore, AppError, BugTracker, BuildService, Cache, CacheEntry,
    CacheKind, DraftStore, TrackerQuery,
};

/// Unwrap a port result in a test, naming the step that failed.
fn ok<T>(result: Result<T, AppError>, step: &str) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("contract: {step} failed: {e}"),
    }
}

fn at(seconds: u64) -> Timestamp {
    Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds)
}

/// Facts about the data behind a [`BugTracker`] under test.
#[derive(Debug, Clone)]
pub struct BugTrackerExpectations {
    /// A Bug the tracker can return.
    pub known_bug: BugId,
    /// Its summary.
    pub known_summary: String,
    /// A word of that summary, found by a keyword search.
    pub keyword: String,
    /// A Bug ID the tracker does not know.
    pub missing_bug: BugId,
    /// Keywords that match nothing.
    pub unmatched_keyword: String,
    /// An email involved in at least one Bug.
    pub email: String,
}

/// Behaviour every [`BugTracker`] must have.
pub async fn check_bug_tracker(
    tracker: &dyn BugTracker,
    e: &BugTrackerExpectations,
) {
    assert!(!tracker.name().is_empty(), "contract: name is empty");

    let bug = ok(tracker.get_bug(&e.known_bug).await, "get known Bug");
    assert_eq!(
        bug.id, e.known_bug,
        "contract: get_bug returned another Bug"
    );
    assert_eq!(bug.summary, e.known_summary);

    let missing = tracker.get_bug(&e.missing_bug).await;
    assert!(
        matches!(missing, Err(AppError::NotFound(_))),
        "contract: a missing Bug must give NotFound, got {missing:?}"
    );

    let by_word = ok(
        tracker
            .search(&TrackerQuery::Keywords(e.keyword.clone()))
            .await,
        "keyword search",
    );
    let found = by_word.iter().find(|h| h.bug.id == e.known_bug);
    assert!(found.is_some(), "contract: keyword search misses the Bug");
    assert!(
        by_word.iter().all(|h| h.roles.is_empty()),
        "contract: keyword hits have no Roles"
    );

    let none = ok(
        tracker
            .search(&TrackerQuery::Keywords(e.unmatched_keyword.clone()))
            .await,
        "unmatched keyword search",
    );
    assert!(
        none.is_empty(),
        "contract: nothing should match, got {none:?}"
    );

    let by_email = ok(
        tracker.search(&TrackerQuery::Email(e.email.clone())).await,
        "email search",
    );
    assert!(!by_email.is_empty(), "contract: email search finds nothing");
    assert!(
        by_email.iter().all(|h| !h.roles.is_empty()),
        "contract: every email hit must say which Role matched"
    );
}

/// Behaviour every [`AnnotationStore`] must have. The store must be empty.
pub async fn check_annotation_store(store: &dyn AnnotationStore) {
    let one = BugId::Bugzilla(1);
    let two = BugId::Bugzilla(2);

    // Tags: lower case, idempotent, scoped to their Bug.
    let tag = ok(Tag::new(one.clone(), "Urgent").map_err(invalid), "Tag");
    ok(store.add_tag(&tag).await, "add Tag");
    ok(store.add_tag(&tag).await, "add the same Tag again");
    let tags = ok(store.tags(&one).await, "list Tags");
    assert_eq!(
        tags.len(),
        1,
        "contract: adding a Tag twice must not duplicate"
    );
    assert_eq!(tags[0].name(), "urgent");
    assert!(ok(store.tags(&two).await, "list other Tags").is_empty());
    ok(
        store.remove_tag(&two, "urgent").await,
        "remove a missing Tag",
    );
    assert_eq!(ok(store.tags(&one).await, "list Tags").len(), 1);
    ok(store.remove_tag(&one, "urgent").await, "remove Tag");
    assert!(ok(store.tags(&one).await, "list Tags").is_empty());

    // Notes: upsert by (Bug, created), oldest first, explicit delete.
    let first = ok(
        Note::new(one.clone(), "first", at(10)).map_err(invalid),
        "Note",
    );
    let second = ok(
        Note::new(one.clone(), "second", at(20)).map_err(invalid),
        "Note",
    );
    ok(store.save_note(&second).await, "save Note");
    ok(store.save_note(&first).await, "save Note");
    let mut edited = first.clone();
    ok(
        edited.edit("first, edited", at(30)).map_err(invalid),
        "edit Note",
    );
    ok(store.save_note(&edited).await, "update Note");
    let notes = ok(store.notes(&one).await, "list Notes");
    let texts: Vec<&str> = notes.iter().map(Note::text).collect();
    assert_eq!(texts, ["first, edited", "second"], "contract: Notes");
    assert!(ok(store.notes(&two).await, "list other Notes").is_empty());
    ok(store.delete_note(&one, at(10)).await, "delete Note");
    assert_eq!(ok(store.notes(&one).await, "list Notes").len(), 1);

    // Package Links: idempotent, scoped to their Bug.
    let curl: Package = ok(
        "curl"
            .parse()
            .map_err(|e| AppError::InvalidInput(format!("{e}"))),
        "Package",
    );
    let link = PackageLink {
        bug_id: one.clone(),
        package: curl.clone(),
        created: at(5),
    };
    ok(store.add_package_link(&link).await, "add Package Link");
    ok(
        store.add_package_link(&link).await,
        "add the same Package Link",
    );
    assert_eq!(ok(store.package_links(&one).await, "list links").len(), 1);
    assert!(ok(store.package_links(&two).await, "list links").is_empty());
    ok(store.remove_package_link(&one, &curl).await, "remove link");
    assert!(ok(store.package_links(&one).await, "list links").is_empty());

    // Tracked Packages: idempotent, unaffected by Package Links, and never
    // counted as an Annotation of a Bug.
    assert!(
        ok(store.tracked_packages().await, "list tracked").is_empty(),
        "contract: a fresh store tracks no Package"
    );
    let openssl: Package = ok(
        "openssl"
            .parse()
            .map_err(|e| AppError::InvalidInput(format!("{e}"))),
        "Package",
    );
    ok(store.add_tracked_package(&openssl).await, "track a Package");
    ok(
        store.add_tracked_package(&openssl).await,
        "track the same Package again",
    );
    ok(store.add_tracked_package(&curl).await, "track another");
    let tracked = ok(store.tracked_packages().await, "list tracked");
    assert_eq!(
        tracked.len(),
        2,
        "contract: tracking a Package twice must not duplicate"
    );
    assert!(
        tracked.windows(2).all(|w| w[0] <= w[1]),
        "contract: tracked Packages come sorted"
    );
    ok(
        store.remove_tracked_package(&openssl).await,
        "stop tracking",
    );
    ok(
        store.remove_tracked_package(&openssl).await,
        "stop tracking twice",
    );
    assert_eq!(
        ok(store.tracked_packages().await, "list tracked"),
        vec![curl.clone()]
    );
    assert!(
        ok(store.tracked_packages().await, "list tracked")
            .iter()
            .all(|p| p != &openssl)
    );

    // Annotated bugs and annotations on a Bug.
    let ann = ok(store.annotations(&one).await, "annotations");
    assert_eq!(ann.notes.len(), 1);
    let bugs = ok(store.annotated_bugs().await, "annotated bugs");
    assert_eq!(bugs, vec![one.clone()]);
    let all = ok(store.all_annotations().await, "all annotations");
    assert_eq!(all.len(), 1);
    assert_eq!(all.get(&one).map(|a| a.notes.len()), Some(1));

    // Recent searches: newest first, no duplicates, limited.
    assert!(ok(store.recent_searches(10).await, "recent").is_empty());
    ok(store.record_search("a", at(1)).await, "record");
    ok(store.record_search("b", at(2)).await, "record");
    ok(store.record_search("a", at(3)).await, "record again");
    assert_eq!(ok(store.recent_searches(10).await, "recent"), ["a", "b"]);
    assert_eq!(ok(store.recent_searches(1).await, "recent"), ["a"]);
}

fn invalid(e: impl std::fmt::Display) -> AppError {
    AppError::InvalidInput(e.to_string())
}

/// Behaviour every [`Cache`] must have. The cache must be empty.
pub async fn check_cache(cache: &dyn Cache) {
    let entry = |bytes: &[u8], secs| CacheEntry {
        payload: bytes.to_vec(),
        fetched_at: at(secs),
    };

    assert_eq!(ok(cache.get(CacheKind::Bug, "k").await, "get miss"), None);

    ok(
        cache.put(CacheKind::Bug, "k", entry(b"one", 1)).await,
        "put",
    );
    assert_eq!(
        ok(cache.get(CacheKind::Bug, "k").await, "get"),
        Some(entry(b"one", 1))
    );

    ok(
        cache.put(CacheKind::Bug, "k", entry(b"two", 2)).await,
        "replace",
    );
    assert_eq!(
        ok(cache.get(CacheKind::Bug, "k").await, "get"),
        Some(entry(b"two", 2)),
        "contract: put must replace the previous entry"
    );

    // The same key in another kind, or another key, is a different entry.
    assert_eq!(ok(cache.get(CacheKind::Search, "k").await, "get"), None);
    assert_eq!(ok(cache.get(CacheKind::Bug, "other").await, "get"), None);
}

/// Facts about the data behind a [`BuildService`] under test.
#[derive(Debug, Clone)]
pub struct BuildServiceExpectations {
    /// A Package the service knows.
    pub package: Package,
    /// A Codestream of this service where that Package exists.
    pub codestream: Codestream,
    /// A Package that does not exist in that Codestream.
    pub missing_package: Package,
    /// Patch files the specfile of `package` refers to, in order.
    pub patches: Vec<String>,
}

/// Behaviour every [`BuildService`] must have.
pub async fn check_build_service(
    service: &dyn BuildService,
    e: &BuildServiceExpectations,
) {
    assert!(!service.name().is_empty(), "contract: name is empty");
    assert_eq!(
        service.name(),
        e.codestream.instance,
        "contract: the service name is the Codestream instance"
    );

    let info = ok(
        service.package_info(&e.package, &e.codestream).await,
        "package info",
    );
    assert_eq!(info.package, e.package);
    assert_eq!(info.codestream, e.codestream);
    assert!(!info.version.is_empty(), "contract: empty version");

    let source = ok(
        service.package_source(&e.package, &e.codestream).await,
        "package source",
    );
    assert_eq!(source.package, e.package);
    assert_eq!(source.codestream, e.codestream);
    assert!(!source.version.is_empty(), "contract: empty source version");
    assert_eq!(source.patches, e.patches, "contract: wrong patches");

    let ver = ok(
        service.package_version(&e.package, &e.codestream).await,
        "package version",
    );
    assert_eq!(ver.package, e.package);
    assert_eq!(ver.codestream, e.codestream);
    assert!(!ver.version.is_empty(), "contract: empty package_version");

    let details = ok(
        service.package_details(&e.package, &e.codestream).await,
        "package details",
    );
    assert_eq!(details.package, e.package);
    assert_eq!(details.codestream, e.codestream);

    assert_eq!(
        details.patches, e.patches,
        "contract: the details carry the patches of the source"
    );
    assert_eq!(
        info.patches, e.patches,
        "contract: the info carries the patches of the source"
    );
    assert_eq!(
        info.open_requests,
        ok(
            service.open_requests(&e.package, &e.codestream).await,
            "open requests"
        ),
        "contract: the info carries the open requests of the service"
    );

    let status = ok(
        service.build_status(&e.package, &e.codestream).await,
        "build status",
    );
    assert!(!status.is_empty(), "contract: build status is empty");

    let missing = service
        .package_info(&e.missing_package, &e.codestream)
        .await;
    assert!(
        matches!(missing, Err(AppError::NotFound(_))),
        "contract: a missing Package must give NotFound, got {missing:?}"
    );

    assert!(matches!(
        service
            .package_source(&e.missing_package, &e.codestream)
            .await,
        Err(AppError::NotFound(_))
    ));
    assert!(matches!(
        service
            .build_status(&e.missing_package, &e.codestream)
            .await,
        Err(AppError::NotFound(_))
    ));
    assert!(matches!(
        service
            .open_requests(&e.missing_package, &e.codestream)
            .await,
        Err(AppError::NotFound(_))
    ));
}

/// Behaviour every [`DraftStore`] must have. The store must be empty.
pub async fn check_draft_store(store: &dyn DraftStore) {
    let bug = BugId::Bugzilla(1);
    let other = BugId::Bugzilla(2);
    let mut draft = BugUpdate::new(bug.clone());
    draft.priority = Some("P1 - Urgent".into());
    draft.comment = Some(NewComment::new("line one\nline two"));

    assert_eq!(ok(store.load(&bug).await, "load none"), None);

    ok(store.save(&draft).await, "save");
    assert_eq!(ok(store.load(&bug).await, "load"), Some(draft.clone()));
    assert_eq!(ok(store.load(&other).await, "load other"), None);

    let mut newer = draft.clone();
    newer.priority = Some("P2 - High".into());
    ok(store.save(&newer).await, "replace");
    assert_eq!(ok(store.load(&bug).await, "load newer"), Some(newer));

    ok(store.discard(&other).await, "discard other");
    assert!(ok(store.load(&bug).await, "still there").is_some());
    ok(store.discard(&bug).await, "discard");
    assert_eq!(ok(store.load(&bug).await, "gone"), None);
    ok(store.discard(&bug).await, "discard twice");
}

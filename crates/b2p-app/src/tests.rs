//! Use-case tests against hand-written stubs of the ports.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use b2p_domain::{Bug, BugId, Openness, Role, Status, Tracker};

use crate::handle::AppHandle;
use crate::*;

/// A Bug Tracker stub: answers from memory, or fails on demand.
struct Stub {
    name: &'static str,
    bugs: Vec<Bug>,
    hits: Vec<SearchHit>,
    fail: Option<AppError>,
    queries: Mutex<Vec<TrackerQuery>>,
    known_users: Option<Vec<String>>,
}

impl Stub {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            bugs: Vec::new(),
            hits: Vec::new(),
            fail: None,
            queries: Mutex::new(Vec::new()),
            known_users: None,
        }
    }
}

#[async_trait]
impl BugTracker for Stub {
    fn name(&self) -> &str {
        self.name
    }

    async fn search(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        self.queries.lock().unwrap().push(query.clone());
        match &self.fail {
            Some(e) => Err(e.clone()),
            None => Ok(self.hits.clone()),
        }
    }

    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        self.bugs
            .iter()
            .find(|b| &b.id == id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(id.to_string()))
    }

    async fn find_user(&self, email: &str) -> Result<bool, AppError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        if let Some(users) = &self.known_users {
            let email = email.trim();
            Ok(users.iter().any(|u| u.eq_ignore_ascii_case(email)))
        } else {
            Err(AppError::Unsupported(format!(
                "{} cannot look users up",
                self.name
            )))
        }
    }
}

fn bug(id: BugId, summary: &str) -> Bug {
    Bug::new(id, summary, Status::new("NEW", Openness::Open))
}

fn down(service: &str) -> AppError {
    AppError::Unreachable {
        service: service.into(),
        reason: "timeout".into(),
    }
}

fn bugzilla(stub: Stub) -> Arc<TrackerRegistry> {
    Arc::new(TrackerRegistry::new().with(Tracker::Bugzilla, Arc::new(stub)))
}

fn search(registry: Arc<TrackerRegistry>) -> SearchBugs {
    SearchBugs::new(registry, Tracker::Bugzilla)
}

fn hit(n: u64, roles: &[Role]) -> SearchHit {
    SearchHit {
        bug: bug(BugId::Bugzilla(n), "a bug"),
        roles: roles.to_vec(),
    }
}

#[test]
fn registry_reports_a_missing_tracker() {
    let registry = TrackerRegistry::new();
    assert!(registry.is_empty());
    assert!(matches!(
        registry.get(Tracker::Jira),
        Err(AppError::NoTracker(Tracker::Jira))
    ));
}

#[tokio::test]
async fn get_bug_dispatches_on_the_prefix() {
    let mut bz = Stub::new("bugzilla");
    bz.bugs.push(bug(BugId::Bugzilla(1), "from bugzilla"));
    let mut jira = Stub::new("jira");
    let jira_id: BugId = "jsc#PED-1".parse().unwrap();
    jira.bugs.push(bug(jira_id.clone(), "from jira"));
    let registry = Arc::new(
        TrackerRegistry::new()
            .with(Tracker::Bugzilla, Arc::new(bz))
            .with(Tracker::Jira, Arc::new(jira)),
    );
    let get = GetBug::new(registry);

    assert_eq!(
        get.execute(&BugId::Bugzilla(1)).await.map(|b| b.summary),
        Ok("from bugzilla".into())
    );
    assert_eq!(
        get.execute(&jira_id).await.map(|b| b.summary),
        Ok("from jira".into())
    );
}

#[tokio::test]
async fn get_bug_without_a_tracker_is_a_typed_error() {
    let get = GetBug::new(bugzilla(Stub::new("bugzilla")));
    let id: BugId = "gh#a/b#1".parse().unwrap();
    assert_eq!(
        get.execute(&id).await,
        Err(AppError::NoTracker(Tracker::GitHub))
    );
}

#[tokio::test]
async fn get_bug_passes_tracker_errors_through() {
    let mut stub = Stub::new("bugzilla");
    stub.fail = Some(AppError::Unauthorised("private Bug".into()));
    let get = GetBug::new(bugzilla(stub));
    assert_eq!(
        get.execute(&BugId::Bugzilla(1)).await,
        Err(AppError::Unauthorised("private Bug".into()))
    );
}

#[tokio::test]
async fn a_bug_id_opens_the_bug_directly() {
    let mut stub = Stub::new("bugzilla");
    stub.bugs.push(bug(BugId::Bugzilla(42), "the answer"));
    let uc = search(bugzilla(stub));
    for input in ["bsc#42", "boo#42", "bnc#42", " 42 "] {
        let outcome = uc.execute(input).await;
        let summary = match &outcome {
            Ok(SearchOutcome::Bug(b)) => Some(b.summary.as_str()),
            _ => None,
        };
        assert_eq!(summary, Some("the answer"), "{input}: {outcome:?}");
    }
}

#[tokio::test]
async fn an_unknown_bug_id_is_not_found() {
    let uc = search(bugzilla(Stub::new("bugzilla")));
    assert_eq!(
        uc.execute("bsc#7").await,
        Err(AppError::NotFound("bsc#7".into()))
    );
}

#[tokio::test]
async fn an_email_is_searched_with_its_roles() {
    let mut stub = Stub::new("bugzilla");
    stub.hits = vec![
        hit(1, &[Role::Assignee, Role::Cc]),
        hit(2, &[Role::Needinfo]),
    ];
    let stub = Arc::new(stub);
    let registry =
        Arc::new(TrackerRegistry::new().with(Tracker::Bugzilla, stub.clone()));

    let outcome = search(registry).execute("jane@example.com").await;

    let Ok(SearchOutcome::Hits(found)) = outcome else {
        panic!("expected hits, got {outcome:?}");
    };
    assert_eq!(found.hits.len(), 2);
    assert_eq!(found.hits[0].roles, [Role::Assignee, Role::Cc]);
    assert!(found.unavailable.is_empty());
    assert_eq!(
        *stub.queries.lock().unwrap(),
        [TrackerQuery::Email("jane@example.com".into())]
    );
}

#[tokio::test]
async fn an_unknown_email_is_not_found_before_search() {
    let mut stub = Stub::new("bugzilla");
    stub.known_users = Some(vec!["alice@example.com".into()]);
    let stub = Arc::new(stub);
    let registry =
        Arc::new(TrackerRegistry::new().with(Tracker::Bugzilla, stub.clone()));

    let outcome = search(registry).execute("ghost@example.com").await;

    assert_eq!(outcome, Err(AppError::NotFound("ghost@example.com".into())));
    assert!(stub.queries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_email_with_role_is_not_found() {
    let mut stub = Stub::new("bugzilla");
    stub.known_users = Some(vec!["alice@example.com".into()]);
    let stub = Arc::new(stub);
    let registry =
        Arc::new(TrackerRegistry::new().with(Tracker::Bugzilla, stub.clone()));

    let query = b2p_domain::SearchQuery::Role {
        role: Role::Assignee,
        email: "ghost@example.com".into(),
        status: None,
    };
    let outcome = search(registry).execute_query(&query).await;

    assert_eq!(outcome, Err(AppError::NotFound("ghost@example.com".into())));
    assert!(stub.queries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failing_tracker_on_user_check_stops_search() {
    let mut stub = Stub::new("bugzilla");
    stub.fail = Some(down("bugzilla"));
    stub.known_users = Some(vec!["alice@example.com".into()]);
    let stub = Arc::new(stub);
    let registry =
        Arc::new(TrackerRegistry::new().with(Tracker::Bugzilla, stub.clone()));

    let outcome = search(registry).execute("alice@example.com").await;

    assert_eq!(outcome, Err(down("bugzilla")));
    assert!(stub.queries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn keywords_are_searched_on_every_tracker() {
    let mut bz = Stub::new("bugzilla");
    bz.hits = vec![hit(1, &[])];
    let mut jira = Stub::new("jira");
    jira.hits = vec![SearchHit {
        bug: bug("jsc#PED-9".parse().unwrap(), "jira bug"),
        roles: vec![],
    }];
    let registry = Arc::new(
        TrackerRegistry::new()
            .with(Tracker::Bugzilla, Arc::new(bz))
            .with(Tracker::Jira, Arc::new(jira)),
    );

    let outcome = search(registry).execute("curl crash").await;

    let Ok(SearchOutcome::Hits(found)) = outcome else {
        panic!("expected hits, got {outcome:?}");
    };
    let ids: Vec<String> =
        found.hits.iter().map(|h| h.bug.id.to_string()).collect();
    assert_eq!(ids, ["bsc#1", "jsc#PED-9"]);
}

#[tokio::test]
async fn one_failing_tracker_does_not_hide_the_others() {
    let mut bz = Stub::new("bugzilla");
    bz.hits = vec![hit(1, &[])];
    let mut jira = Stub::new("jira");
    jira.fail = Some(down("jira"));
    let registry = Arc::new(
        TrackerRegistry::new()
            .with(Tracker::Bugzilla, Arc::new(bz))
            .with(Tracker::Jira, Arc::new(jira)),
    );

    let outcome = search(registry).execute("curl").await;

    let Ok(SearchOutcome::Hits(found)) = outcome else {
        panic!("expected hits, got {outcome:?}");
    };
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.unavailable, [(Tracker::Jira, down("jira"))]);
}

#[tokio::test]
async fn when_every_tracker_fails_the_search_fails() {
    let mut stub = Stub::new("bugzilla");
    stub.fail = Some(down("bugzilla"));
    assert_eq!(
        search(bugzilla(stub)).execute("curl").await,
        Err(down("bugzilla"))
    );
}

#[tokio::test]
async fn blank_input_and_empty_registry_are_typed_errors() {
    let uc = search(bugzilla(Stub::new("bugzilla")));
    assert!(matches!(
        uc.execute("  ").await,
        Err(AppError::InvalidInput(_))
    ));
    let empty = search(Arc::new(TrackerRegistry::new()));
    assert_eq!(
        empty.execute("curl").await,
        Err(AppError::NoTrackerConfigured)
    );
}

fn app(stub: Stub) -> App {
    App::new(
        bugzilla(stub),
        Arc::new(StubAnnotations::default()),
        Tracker::Bugzilla,
    )
}

#[derive(Default)]
struct StubAnnotations {
    searches: Mutex<Vec<String>>,
    tags: Mutex<Vec<b2p_domain::Tag>>,
    notes: Mutex<Vec<b2p_domain::Note>>,
    links: Mutex<Vec<b2p_domain::PackageLink>>,
}

#[async_trait]
impl AnnotationStore for StubAnnotations {
    async fn tags(
        &self,
        bug: &BugId,
    ) -> Result<Vec<b2p_domain::Tag>, AppError> {
        let list = self.tags.lock().unwrap();
        Ok(list.iter().filter(|t| t.bug_id() == bug).cloned().collect())
    }
    async fn add_tag(&self, tag: &b2p_domain::Tag) -> Result<(), AppError> {
        let mut list = self.tags.lock().unwrap();
        if !list.contains(tag) {
            list.push(tag.clone());
        }
        Ok(())
    }
    async fn remove_tag(
        &self,
        bug: &BugId,
        name: &str,
    ) -> Result<(), AppError> {
        let mut list = self.tags.lock().unwrap();
        let name_lower = name.to_lowercase();
        list.retain(|t| !(t.bug_id() == bug && t.name() == name_lower));
        Ok(())
    }
    async fn notes(
        &self,
        bug: &BugId,
    ) -> Result<Vec<b2p_domain::Note>, AppError> {
        let list = self.notes.lock().unwrap();
        let mut notes: Vec<_> =
            list.iter().filter(|n| n.bug_id() == bug).cloned().collect();
        notes.sort_by_key(|n| n.created());
        Ok(notes)
    }
    async fn save_note(&self, note: &b2p_domain::Note) -> Result<(), AppError> {
        let mut list = self.notes.lock().unwrap();
        if let Some(pos) = list.iter().position(|n| {
            n.bug_id() == note.bug_id() && n.created() == note.created()
        }) {
            list[pos] = note.clone();
        } else {
            list.push(note.clone());
        }
        Ok(())
    }
    async fn delete_note(
        &self,
        bug: &BugId,
        created: jiff::Timestamp,
    ) -> Result<(), AppError> {
        let mut list = self.notes.lock().unwrap();
        list.retain(|n| !(n.bug_id() == bug && n.created() == created));
        Ok(())
    }
    async fn package_links(
        &self,
        bug: &BugId,
    ) -> Result<Vec<b2p_domain::PackageLink>, AppError> {
        let list = self.links.lock().unwrap();
        Ok(list.iter().filter(|l| &l.bug_id == bug).cloned().collect())
    }
    async fn add_package_link(
        &self,
        link: &b2p_domain::PackageLink,
    ) -> Result<(), AppError> {
        let mut list = self.links.lock().unwrap();
        let exists = list
            .iter()
            .any(|l| l.bug_id == link.bug_id && l.package == link.package);
        if !exists {
            list.push(link.clone());
        }
        Ok(())
    }
    async fn remove_package_link(
        &self,
        bug: &BugId,
        package: &b2p_domain::Package,
    ) -> Result<(), AppError> {
        let mut list = self.links.lock().unwrap();
        list.retain(|l| !(&l.bug_id == bug && &l.package == package));
        Ok(())
    }
    async fn annotated_bugs(&self) -> Result<Vec<BugId>, AppError> {
        let mut bugs = Vec::new();
        for t in self.tags.lock().unwrap().iter() {
            bugs.push(t.bug_id().clone());
        }
        for n in self.notes.lock().unwrap().iter() {
            bugs.push(n.bug_id().clone());
        }
        for l in self.links.lock().unwrap().iter() {
            bugs.push(l.bug_id.clone());
        }
        bugs.sort();
        bugs.dedup();
        Ok(bugs)
    }
    async fn all_annotations(
        &self,
    ) -> Result<
        std::collections::HashMap<BugId, b2p_domain::BugAnnotations>,
        AppError,
    > {
        let mut map: std::collections::HashMap<
            BugId,
            b2p_domain::BugAnnotations,
        > = std::collections::HashMap::new();
        for t in self.tags.lock().unwrap().iter() {
            map.entry(t.bug_id().clone())
                .or_default()
                .tags
                .push(t.clone());
        }
        for n in self.notes.lock().unwrap().iter() {
            map.entry(n.bug_id().clone())
                .or_default()
                .notes
                .push(n.clone());
        }
        for l in self.links.lock().unwrap().iter() {
            map.entry(l.bug_id.clone())
                .or_default()
                .package_links
                .push(l.clone());
        }
        Ok(map)
    }
    async fn recent_searches(
        &self,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        let list = self.searches.lock().unwrap();
        Ok(list.iter().take(limit).cloned().collect())
    }
    async fn record_search(
        &self,
        query: &str,
        _: jiff::Timestamp,
    ) -> Result<(), AppError> {
        let mut list = self.searches.lock().unwrap();
        list.retain(|q| q != query);
        list.insert(0, query.to_owned());
        Ok(())
    }
}

#[tokio::test]
async fn handle_answers_commands_with_matching_request_ids() {
    let mut stub = Stub::new("bugzilla");
    stub.bugs.push(bug(BugId::Bugzilla(5), "five"));
    stub.hits = vec![hit(5, &[])];
    let mut handle = AppHandle::spawn(app(stub));

    handle
        .send(Command::search(RequestId(1), "five".into()))
        .unwrap();
    handle
        .send(Command::open_bug(RequestId(2), BugId::Bugzilla(5)))
        .unwrap();

    let mut seen = Vec::new();
    for _ in 0..2 {
        match handle.next_event().await {
            Some(Event::SearchDone { id, result }) => {
                assert!(matches!(result, Ok(SearchOutcome::Hits(_))));
                seen.push(id);
            }
            Some(Event::BugLoaded { id, result }) => {
                assert_eq!(result.map(|b| b.summary), Ok("five".into()));
                seen.push(id);
            }
            Some(_) => panic!("unexpected event"),
            None => panic!("application stopped"),
        }
    }
    seen.sort_by_key(|r| r.0);
    assert_eq!(seen, [RequestId(1), RequestId(2)]);
    assert_eq!(handle.try_next_event(), None);
}

#[tokio::test]
async fn handle_reports_errors_as_events() {
    let mut stub = Stub::new("bugzilla");
    stub.fail = Some(down("bugzilla"));
    let mut handle = AppHandle::spawn(app(stub));
    handle
        .send(Command::open_bug(RequestId(9), BugId::Bugzilla(1)))
        .unwrap();
    assert_eq!(
        handle.next_event().await,
        Some(Event::BugLoaded {
            id: RequestId(9),
            result: Err(down("bugzilla"))
        })
    );
}

#[tokio::test]
async fn send_never_waits_and_reports_a_full_queue() {
    let mut handle = AppHandle::spawn_with_capacity(app(Stub::new("b")), 2);
    let cmd = || Command::search(RequestId(0), "x".into());
    // The application task cannot run until we await, so the queue fills.
    assert_eq!(handle.send(cmd()), Ok(()));
    assert_eq!(handle.send(cmd()), Ok(()));
    assert_eq!(handle.send(cmd()), Err(SendError::Busy));
    // After yielding, the queue drains and sending works again.
    assert!(handle.next_event().await.is_some());
    assert_eq!(handle.send(cmd()), Ok(()));
}

#[tokio::test]
async fn role_query_filters_hits_to_requested_role() {
    let mut stub = Stub::new("bugzilla");
    let hit_assignee = hit(1, &[Role::Assignee]);
    let hit_cc = hit(2, &[Role::Cc]);
    stub.hits = vec![hit_assignee, hit_cc];

    let registry = bugzilla(stub);
    let uc = SearchBugs::new(registry, Tracker::Bugzilla);
    let outcome = uc
        .execute_query(&b2p_domain::SearchQuery::Role {
            role: Role::Assignee,
            email: "alice@example.com".into(),
            status: None,
        })
        .await
        .expect("search succeeds");

    match outcome {
        SearchOutcome::Hits(found) => {
            assert_eq!(found.hits.len(), 1);
            assert_eq!(found.hits[0].bug.id, BugId::Bugzilla(1));
            assert_eq!(found.hits[0].roles, vec![Role::Assignee]);
        }
        _ => panic!("expected hits"),
    }
}

#[tokio::test]
async fn role_query_filters_hits_to_requested_role_and_status() {
    let mut stub = Stub::new("bugzilla");
    let mut open_hit = hit(1, &[Role::Assignee]);
    open_hit.bug.status = Status::new("NEW", Openness::Open);
    let mut closed_hit = hit(2, &[Role::Assignee]);
    closed_hit.bug.status = Status::new("RESOLVED", Openness::Closed);
    stub.hits = vec![open_hit, closed_hit];

    let registry = bugzilla(stub);
    let uc = SearchBugs::new(registry, Tracker::Bugzilla);

    let open_outcome = uc
        .execute_query(&b2p_domain::SearchQuery::Role {
            role: Role::Assignee,
            email: "alice@example.com".into(),
            status: Some(b2p_domain::StatusFilter::Open),
        })
        .await
        .expect("search succeeds");

    match open_outcome {
        SearchOutcome::Hits(found) => {
            assert_eq!(found.hits.len(), 1);
            assert_eq!(found.hits[0].bug.id, BugId::Bugzilla(1));
        }
        _ => panic!("expected hits"),
    }

    let closed_outcome = uc
        .execute_query(&b2p_domain::SearchQuery::Role {
            role: Role::Assignee,
            email: "alice@example.com".into(),
            status: Some(b2p_domain::StatusFilter::Closed),
        })
        .await
        .expect("search succeeds");

    match closed_outcome {
        SearchOutcome::Hits(found) => {
            assert_eq!(found.hits.len(), 1);
            assert_eq!(found.hits[0].bug.id, BugId::Bugzilla(2));
        }
        _ => panic!("expected hits"),
    }
}

#[tokio::test]
async fn handle_answers_load_recent_searches() {
    let stub = Stub::new("bugzilla");
    let annotations = Arc::new(StubAnnotations::default());
    annotations
        .record_search("recent_term", jiff::Timestamp::now())
        .await
        .unwrap();

    let app = App::new(bugzilla(stub), annotations, Tracker::Bugzilla);
    let mut handle = AppHandle::spawn(app);

    handle
        .send(Command::load_recent_searches(RequestId(42), 10))
        .unwrap();

    match handle.next_event().await {
        Some(Event::RecentSearchesLoaded { id, result }) => {
            assert_eq!(id, RequestId(42));
            assert_eq!(result.unwrap(), vec!["recent_term"]);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn handle_answers_annotation_commands() {
    let stub = Stub::new("bugzilla");
    let annotations = Arc::new(StubAnnotations::default());
    let app = App::new(bugzilla(stub), annotations, Tracker::Bugzilla);
    let mut handle = AppHandle::spawn(app);

    let bug_id = BugId::Bugzilla(1);
    let tag = b2p_domain::Tag::new(bug_id.clone(), "cve").unwrap();

    handle
        .send(Command::AddTag {
            id: RequestId(1),
            tag: tag.clone(),
        })
        .unwrap();

    match handle.next_event().await {
        Some(Event::TagAdded { id, result }) => {
            assert_eq!(id, RequestId(1));
            assert_eq!(result.unwrap(), tag);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    handle
        .send(Command::LoadAnnotations {
            id: RequestId(2),
            bug_id: bug_id.clone(),
        })
        .unwrap();

    match handle.next_event().await {
        Some(Event::AnnotationsLoaded { id, result, .. }) => {
            assert_eq!(id, RequestId(2));
            assert_eq!(result.unwrap().tags, vec![tag]);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    handle
        .send(Command::RemoveTag {
            id: RequestId(3),
            bug_id,
            name: "cve".into(),
        })
        .unwrap();

    match handle.next_event().await {
        Some(Event::TagRemoved { id, result, .. }) => {
            assert_eq!(id, RequestId(3));
            assert!(result.is_ok());
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn handle_populates_groups_and_handles_overlaps_and_unavailable() {
    use b2p_domain::{Group, Openness, SavedSearch, SearchQuery, Status};

    let mut stub = Stub::new("bugzilla");
    let mut b1 =
        bug(BugId::Bugzilla(1), "VUL-0: CVE-2024-1234: curl: overflow");
    b1.status = Status::new("NEW", Openness::Open);
    stub.bugs.push(b1.clone());

    let mut b2 = bug(BugId::Bugzilla(2), "VUL-0: CVE-2024-5678: curl: crash");
    b2.status = Status::new("RESOLVED", Openness::Closed);
    stub.bugs.push(b2.clone());

    let mut b3 = bug(BugId::Bugzilla(3), "VUL-0: CVE-2024-9999: curl: leak");
    b3.status = Status::new("NEW", Openness::Open);
    stub.bugs.push(b3);

    stub.hits = vec![
        SearchHit {
            bug: b1.clone(),
            roles: vec![Role::Assignee],
        },
        SearchHit {
            bug: b2.clone(),
            roles: vec![Role::Assignee],
        },
    ];

    let annotations = Arc::new(StubAnnotations::default());
    annotations
        .add_tag(&b2p_domain::Tag::new(BugId::Bugzilla(1), "urgent").unwrap())
        .await
        .unwrap();
    annotations
        .add_tag(&b2p_domain::Tag::new(BugId::Bugzilla(4), "urgent").unwrap())
        .await
        .unwrap();

    let app = App::new(bugzilla(stub), annotations, Tracker::Bugzilla);
    let mut handle = AppHandle::spawn(app);

    let g1 = Group {
        name: "CVE".into(),
        rule: r#"summary ~ "^VUL-0: CVE" and open"#.parse().unwrap(),
        from: Some(vec!["Assigned to me".into()]),
    };
    let g2 = Group {
        name: "Urgent".into(),
        rule: r#"tag has "urgent""#.parse().unwrap(),
        from: None,
    };

    let saved = vec![SavedSearch::new(
        "Assigned to me",
        SearchQuery::Keywords("curl".into()),
    )];

    handle
        .send(Command::PopulateGroups {
            id: RequestId(10),
            groups: vec![g1, g2],
            saved_searches: saved,
            bypass_cache: false,
        })
        .unwrap();

    match handle.next_event().await {
        Some(Event::GroupsPopulated { id, result }) => {
            assert_eq!(id, RequestId(10));
            let groups_bugs = result.unwrap();
            assert_eq!(groups_bugs.len(), 2);

            let cve_bugs = &groups_bugs[0];
            assert_eq!(cve_bugs.group.name, "CVE");
            assert_eq!(cve_bugs.hits.len(), 1);
            assert_eq!(cve_bugs.hits[0].bug.id, BugId::Bugzilla(1));

            let urgent_bugs = &groups_bugs[1];
            assert_eq!(urgent_bugs.group.name, "Urgent");
            let ids: Vec<_> =
                urgent_bugs.hits.iter().map(|h| &h.bug.id).collect();
            assert!(ids.contains(&&BugId::Bugzilla(1)));
            assert!(ids.contains(&&BugId::Bugzilla(4)));

            let b4 = urgent_bugs
                .hits
                .iter()
                .find(|h| h.bug.id == BugId::Bugzilla(4))
                .unwrap();
            assert!(b4.bug.stale);
            assert_eq!(b4.bug.summary, "(unavailable)");
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn only_an_explicit_remove_command_deletes_annotations() {
    let mut stub = Stub::new("bugzilla");
    stub.bugs.push(bug(BugId::Bugzilla(1), "curl: overflow"));
    let annotations = Arc::new(StubAnnotations::default());
    let tag = b2p_domain::Tag::new(BugId::Bugzilla(1), "urgent").unwrap();
    annotations.add_tag(&tag).await.unwrap();

    let app = App::new(bugzilla(stub), annotations.clone(), Tracker::Bugzilla);
    let mut handle = AppHandle::spawn(app);

    let others = vec![
        Command::search(RequestId(1), "curl".into()),
        Command::search_fresh(RequestId(2), "curl".into()),
        Command::LoadAnnotations {
            id: RequestId(3),
            bug_id: BugId::Bugzilla(1),
        },
        Command::LoadAllAnnotations { id: RequestId(4) },
        Command::PopulateGroups {
            id: RequestId(5),
            groups: Vec::new(),
            saved_searches: Vec::new(),
            bypass_cache: true,
        },
        Command::SaveGroups {
            id: RequestId(6),
            groups: Vec::new(),
        },
    ];
    for command in others {
        handle.send(command).unwrap();
        handle.next_event().await.expect("an event");
    }
    let kept = annotations.tags(&BugId::Bugzilla(1)).await.unwrap();
    assert_eq!(kept, vec![tag]);

    handle
        .send(Command::RemoveTag {
            id: RequestId(7),
            bug_id: BugId::Bugzilla(1),
            name: "urgent".into(),
        })
        .unwrap();
    handle.next_event().await.expect("an event");
    assert!(
        annotations
            .tags(&BugId::Bugzilla(1))
            .await
            .unwrap()
            .is_empty()
    );
}

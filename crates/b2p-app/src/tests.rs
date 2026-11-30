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
}

impl Stub {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            bugs: Vec::new(),
            hits: Vec::new(),
            fail: None,
            queries: Mutex::new(Vec::new()),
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
    let registry = bugzilla(stub);
    App {
        get_bug: GetBug::new(Arc::clone(&registry)),
        search: search(registry),
    }
}

#[tokio::test]
async fn handle_answers_commands_with_matching_request_ids() {
    let mut stub = Stub::new("bugzilla");
    stub.bugs.push(bug(BugId::Bugzilla(5), "five"));
    stub.hits = vec![hit(5, &[])];
    let mut handle = AppHandle::spawn(app(stub));

    handle
        .send(Command::Search {
            id: RequestId(1),
            input: "five".into(),
        })
        .unwrap();
    handle
        .send(Command::OpenBug {
            id: RequestId(2),
            bug_id: BugId::Bugzilla(5),
        })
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
        .send(Command::OpenBug {
            id: RequestId(9),
            bug_id: BugId::Bugzilla(1),
        })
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
    let cmd = || Command::Search {
        id: RequestId(0),
        input: "x".into(),
    };
    // The application task cannot run until we await, so the queue fills.
    assert_eq!(handle.send(cmd()), Ok(()));
    assert_eq!(handle.send(cmd()), Ok(()));
    assert_eq!(handle.send(cmd()), Err(SendError::Busy));
    // After yielding, the queue drains and sending works again.
    assert!(handle.next_event().await.is_some());
    assert_eq!(handle.send(cmd()), Ok(()));
}

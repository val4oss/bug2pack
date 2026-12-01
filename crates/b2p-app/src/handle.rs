//! [`AppHandle`]: the boundary between the TUI and the use cases.
//!
//! The TUI sends [`Command`]s and receives [`Event`]s over channels, so it
//! never awaits I/O and its event loop never blocks.

use std::sync::Arc;

use b2p_domain::{Bug, BugId, Tracker};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::{
    AnnotationStore, AppError, GetBug, SearchBugs, SearchOutcome,
    TrackerRegistry,
};

/// Identifies a request; echoed in its [`Event`] so the TUI can ignore the
/// answer to a request it has since replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

/// What the TUI asks the application to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Run the search box input.
    Search {
        /// Request identifier.
        id: RequestId,
        /// The text typed by the Maintainer.
        input: String,
        /// Whether to bypass any cache.
        bypass_cache: bool,
        /// Query string to record in recent searches upon success.
        record_as: Option<String>,
    },
    /// Run a structured query directly (for example from a Saved Search).
    SearchQuery {
        /// Request identifier.
        id: RequestId,
        /// The query to execute.
        query: b2p_domain::SearchQuery,
        /// Whether to bypass any cache.
        bypass_cache: bool,
        /// Query string to record in recent searches upon success.
        record_as: Option<String>,
    },
    /// Fetch one Bug (for example to open it from the list).
    OpenBug {
        /// Request identifier.
        id: RequestId,
        /// The Bug to fetch.
        bug_id: BugId,
        /// Whether to bypass any cache.
        bypass_cache: bool,
    },
    /// Load recent searches.
    LoadRecentSearches {
        /// Request identifier.
        id: RequestId,
        /// Maximum number of searches to load.
        limit: usize,
    },
}

impl Command {
    /// Build a standard [`Command::Search`].
    #[must_use]
    pub fn search(id: RequestId, input: String) -> Self {
        let record = input.clone();
        Self::Search {
            id,
            input,
            bypass_cache: false,
            record_as: Some(record),
        }
    }

    /// Build a [`Command::Search`] that bypasses any cache.
    #[must_use]
    pub const fn search_fresh(id: RequestId, input: String) -> Self {
        Self::Search {
            id,
            input,
            bypass_cache: true,
            record_as: None,
        }
    }

    /// Build a standard [`Command::SearchQuery`].
    #[must_use]
    pub const fn search_query(
        id: RequestId,
        query: b2p_domain::SearchQuery,
    ) -> Self {
        Self::SearchQuery {
            id,
            query,
            bypass_cache: false,
            record_as: None,
        }
    }

    /// Build a [`Command::SearchQuery`] that bypasses any cache.
    #[must_use]
    pub const fn search_query_fresh(
        id: RequestId,
        query: b2p_domain::SearchQuery,
    ) -> Self {
        Self::SearchQuery {
            id,
            query,
            bypass_cache: true,
            record_as: None,
        }
    }

    /// Attach a specific query string to record upon search success.
    #[must_use]
    pub fn with_record(mut self, record: impl Into<String>) -> Self {
        let rec = Some(record.into());
        match &mut self {
            Self::Search { record_as, .. }
            | Self::SearchQuery { record_as, .. } => {
                *record_as = rec;
            }
            _ => {}
        }
        self
    }

    /// Build a standard [`Command::OpenBug`].
    #[must_use]
    pub const fn open_bug(id: RequestId, bug_id: BugId) -> Self {
        Self::OpenBug {
            id,
            bug_id,
            bypass_cache: false,
        }
    }

    /// Build a [`Command::OpenBug`] that bypasses any cache.
    #[must_use]
    pub const fn open_bug_fresh(id: RequestId, bug_id: BugId) -> Self {
        Self::OpenBug {
            id,
            bug_id,
            bypass_cache: true,
        }
    }

    /// Build a [`Command::LoadRecentSearches`].
    #[must_use]
    pub const fn load_recent_searches(id: RequestId, limit: usize) -> Self {
        Self::LoadRecentSearches { id, limit }
    }
}

/// What the application tells the TUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A [`Command::Search`] or [`Command::SearchQuery`] finished.
    SearchDone {
        /// Request identifier of the command.
        id: RequestId,
        /// Its outcome.
        result: Result<SearchOutcome, AppError>,
    },
    /// A [`Command::OpenBug`] finished.
    BugLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The Bug, or why it could not be fetched.
        result: Result<Box<Bug>, AppError>,
    },
    /// A [`Command::LoadRecentSearches`] finished.
    RecentSearchesLoaded {
        /// Request identifier of the command.
        id: RequestId,
        /// The recent search queries loaded.
        result: Result<Vec<String>, AppError>,
    },
}

/// The use cases the application runs.
#[derive(Clone)]
pub struct App {
    /// Fetch a Bug.
    pub get_bug: GetBug,
    /// Search by Bug ID, email or keywords.
    pub search: SearchBugs,
    /// Local annotations and recent searches.
    pub annotations: Arc<dyn AnnotationStore>,
}

impl App {
    /// Build the use cases over one registry of Bug Trackers.
    /// `default_tracker` gives a meaning to a bare number in the search box.
    #[must_use]
    pub fn new(
        registry: Arc<TrackerRegistry>,
        annotations: Arc<dyn AnnotationStore>,
        default_tracker: Tracker,
    ) -> Self {
        Self {
            get_bug: GetBug::new(Arc::clone(&registry)),
            search: SearchBugs::new(registry, default_tracker)
                .with_annotations(Arc::clone(&annotations)),
            annotations,
        }
    }

    /// Run one command to completion and describe the result as an event.
    pub async fn handle(&self, command: Command) -> Event {
        match command {
            Command::Search {
                id,
                input,
                bypass_cache,
                record_as,
            } => {
                let result = if bypass_cache {
                    self.search.execute_fresh(&input).await
                } else {
                    self.search.execute(&input).await
                };
                if let (Ok(_), Some(rec)) = (&result, record_as) {
                    let _ = self
                        .annotations
                        .record_search(&rec, jiff::Timestamp::now())
                        .await;
                }
                Event::SearchDone { id, result }
            }
            Command::SearchQuery {
                id,
                query,
                bypass_cache,
                record_as,
            } => {
                let result = if bypass_cache {
                    self.search.execute_query_fresh(&query).await
                } else {
                    self.search.execute_query(&query).await
                };
                if let (Ok(_), Some(rec)) = (&result, record_as) {
                    let _ = self
                        .annotations
                        .record_search(&rec, jiff::Timestamp::now())
                        .await;
                }
                Event::SearchDone { id, result }
            }
            Command::OpenBug {
                id,
                bug_id,
                bypass_cache,
            } => Event::BugLoaded {
                id,
                result: if bypass_cache {
                    self.get_bug.execute_fresh(&bug_id).await.map(Box::new)
                } else {
                    self.get_bug.execute(&bug_id).await.map(Box::new)
                },
            },
            Command::LoadRecentSearches { id, limit } => {
                Event::RecentSearchesLoaded {
                    id,
                    result: self.annotations.recent_searches(limit).await,
                }
            }
        }
    }
}

/// Why a command could not be queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SendError {
    /// Too many commands are waiting; try again shortly.
    #[error("the application is busy")]
    Busy,
    /// The application task has stopped.
    #[error("the application has stopped")]
    Stopped,
}

const COMMAND_CAPACITY: usize = 32;
const EVENT_CAPACITY: usize = 64;

/// The TUI's side of the channels.
pub struct AppHandle {
    commands: mpsc::Sender<Command>,
    events: mpsc::Receiver<Event>,
}

impl AppHandle {
    /// Start the application task and return the handle to talk to it.
    ///
    /// Must be called inside a Tokio runtime. Every command runs in its own
    /// task, so a slow request never delays another.
    #[must_use]
    pub fn spawn(app: App) -> Self {
        Self::spawn_with_capacity(app, COMMAND_CAPACITY)
    }

    pub(crate) fn spawn_with_capacity(
        app: App,
        command_capacity: usize,
    ) -> Self {
        let (command_tx, mut command_rx) = mpsc::channel(command_capacity);
        let (event_tx, event_rx) = mpsc::channel(EVENT_CAPACITY);
        tokio::spawn(async move {
            // Ends when the handle (the only command sender) is dropped.
            while let Some(command) = command_rx.recv().await {
                let app = app.clone();
                let event_tx = event_tx.clone();
                tokio::spawn(async move {
                    let event = app.handle(command).await;
                    // An error means the TUI is gone: nobody to tell.
                    let _ = event_tx.send(event).await;
                });
            }
        });
        Self {
            commands: command_tx,
            events: event_rx,
        }
    }

    /// Queue a command without waiting.
    ///
    /// # Errors
    ///
    /// [`SendError::Busy`] when the queue is full, [`SendError::Stopped`]
    /// when the application task is gone.
    pub fn send(&self, command: Command) -> Result<(), SendError> {
        self.commands.try_send(command).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => SendError::Busy,
            mpsc::error::TrySendError::Closed(_) => SendError::Stopped,
        })
    }

    /// Wait for the next event; `None` when the application has stopped.
    /// Cancel-safe, so it can sit in a `tokio::select!`.
    pub async fn next_event(&mut self) -> Option<Event> {
        self.events.recv().await
    }

    /// The next event if one is already waiting, without blocking.
    pub fn try_next_event(&mut self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

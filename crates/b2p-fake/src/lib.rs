//! In-memory adapters of every port, with anonymised fixtures.
//!
//! Used by use-case and TUI tests and by `b2p --mock`, so the application
//! runs with no network, no credentials and no real Bug Tracker.
//!
//! - [`FakeBugTracker`], [`FakeBuildService`], [`InMemoryAnnotationStore`]
//!   and [`InMemoryCache`] implement the ports of `b2p-app`.
//! - [`Faults`] adds artificial latency or failures to the first two, to
//!   exercise loading and unavailable states.
//! - The `fixtures/` directory holds the data, as JSON in domain shape.

mod annotations;
mod build_service;
mod cache;
mod drafts;
mod faults;
mod fixtures;
mod tracker;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub use annotations::InMemoryAnnotationStore;
pub use build_service::FakeBuildService;
pub use cache::InMemoryCache;
pub use drafts::InMemoryDraftStore;
pub use faults::Faults;
pub use fixtures::{FixtureError, example};
pub use tracker::FakeBugTracker;

/// Lock a mutex, recovering the data if another thread panicked while
/// holding it: the fakes keep no invariant that a panic could break.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;

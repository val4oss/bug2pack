//! [`TrackerRegistry`]: Bug Trackers keyed by Bug ID prefix.

use std::collections::BTreeMap;
use std::sync::Arc;

use b2p_domain::Tracker;

use crate::{AppError, BugTracker};

/// The configured Bug Trackers, one per [`Tracker`] kind (Bug ID prefix).
#[derive(Default)]
pub struct TrackerRegistry {
    trackers: BTreeMap<Tracker, Arc<dyn BugTracker>>,
}

impl TrackerRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register the implementation for `kind`, replacing any previous one.
    #[must_use]
    pub fn with(mut self, kind: Tracker, tracker: Arc<dyn BugTracker>) -> Self {
        self.trackers.insert(kind, tracker);
        self
    }

    /// The Bug Tracker for `kind`.
    ///
    /// # Errors
    ///
    /// [`AppError::NoTracker`] when none is registered for `kind`.
    pub fn get(&self, kind: Tracker) -> Result<&Arc<dyn BugTracker>, AppError> {
        self.trackers.get(&kind).ok_or(AppError::NoTracker(kind))
    }

    /// Every registered Bug Tracker, in prefix order.
    pub fn iter(
        &self,
    ) -> impl Iterator<Item = (Tracker, &Arc<dyn BugTracker>)> {
        self.trackers.iter().map(|(k, v)| (*k, v))
    }

    /// Is the registry empty?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.trackers.is_empty()
    }
}

/// The configured Build Services, keyed by instance name (`obs`, `ibs`).
#[derive(Default)]
pub struct BuildServiceRegistry {
    services: BTreeMap<String, Arc<dyn crate::BuildService>>,
}

impl BuildServiceRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register the implementation for `name`, replacing any previous one.
    #[must_use]
    pub fn with(
        mut self,
        name: impl Into<String>,
        service: Arc<dyn crate::BuildService>,
    ) -> Self {
        self.services.insert(name.into(), service);
        self
    }

    /// The Build Service for `name`.
    ///
    /// # Errors
    ///
    /// [`AppError::Unsupported`] when none is registered for `name`.
    pub fn get(
        &self,
        name: &str,
    ) -> Result<&Arc<dyn crate::BuildService>, AppError> {
        self.services.get(name).ok_or_else(|| {
            AppError::Unsupported(format!("no Build Service for `{name}`"))
        })
    }

    /// Every registered Build Service.
    pub fn iter(
        &self,
    ) -> impl Iterator<Item = (&str, &Arc<dyn crate::BuildService>)> {
        self.services.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Is the registry empty?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.services.is_empty()
    }
}

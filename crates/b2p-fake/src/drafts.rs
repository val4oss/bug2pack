use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use b2p_app::{AppError, DraftStore};
use b2p_domain::{BugId, BugUpdate};

/// A [`DraftStore`] kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryDraftStore {
    drafts: Mutex<HashMap<BugId, BugUpdate>>,
}

impl InMemoryDraftStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl DraftStore for InMemoryDraftStore {
    async fn save(&self, draft: &BugUpdate) -> Result<(), AppError> {
        crate::lock(&self.drafts).insert(draft.bug.clone(), draft.clone());
        Ok(())
    }

    async fn load(&self, bug: &BugId) -> Result<Option<BugUpdate>, AppError> {
        Ok(crate::lock(&self.drafts).get(bug).cloned())
    }

    async fn discard(&self, bug: &BugId) -> Result<(), AppError> {
        crate::lock(&self.drafts).remove(bug);
        Ok(())
    }
}

use async_trait::async_trait;
use b2p_domain::{BugId, BugUpdate};

use crate::AppError;

/// Storage of the update the Maintainer is writing, one per Bug, so that
/// it survives a crash or a closed terminal.
///
/// A draft is removed only by [`DraftStore::discard`], called when the
/// update was written or the Maintainer threw it away.
#[async_trait]
pub trait DraftStore: Send + Sync {
    /// Keep `draft`, replacing the one of the same Bug.
    async fn save(&self, draft: &BugUpdate) -> Result<(), AppError>;
    /// The draft of `bug`, if any.
    async fn load(&self, bug: &BugId) -> Result<Option<BugUpdate>, AppError>;
    /// Forget the draft of `bug`; no error when there is none.
    async fn discard(&self, bug: &BugId) -> Result<(), AppError>;
}

/// A [`DraftStore`] that keeps nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDraftStore;

#[async_trait]
impl DraftStore for NoDraftStore {
    async fn save(&self, _draft: &BugUpdate) -> Result<(), AppError> {
        Ok(())
    }

    async fn load(&self, _bug: &BugId) -> Result<Option<BugUpdate>, AppError> {
        Ok(None)
    }

    async fn discard(&self, _bug: &BugId) -> Result<(), AppError> {
        Ok(())
    }
}

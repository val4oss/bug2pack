use async_trait::async_trait;
use b2p_domain::Group;

use crate::AppError;

/// Persistence of the Maintainer's Groups (the `[[group]]` entries of
/// the configuration).
///
/// An implementation replaces the whole list and must never damage
/// anything else the Maintainer keeps next to it.
#[async_trait]
pub trait GroupStore: Send + Sync {
    /// Replace the stored Groups with `groups`.
    async fn save_groups(&self, groups: &[Group]) -> Result<(), AppError>;
}

/// A [`GroupStore`] that keeps nothing: Groups last for the session.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGroupStore;

#[async_trait]
impl GroupStore for NoGroupStore {
    async fn save_groups(&self, _groups: &[Group]) -> Result<(), AppError> {
        Ok(())
    }
}

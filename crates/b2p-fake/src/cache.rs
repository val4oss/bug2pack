use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use b2p_app::{AppError, Cache, CacheEntry, CacheKind};

/// A [`Cache`] kept in memory.
#[derive(Debug, Default)]
pub struct InMemoryCache {
    entries: Mutex<HashMap<(CacheKind, String), CacheEntry>>,
}

impl InMemoryCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl Cache for InMemoryCache {
    async fn get(
        &self,
        kind: CacheKind,
        key: &str,
    ) -> Result<Option<CacheEntry>, AppError> {
        let entries = crate::lock(&self.entries);
        Ok(entries.get(&(kind, key.to_owned())).cloned())
    }

    async fn put(
        &self,
        kind: CacheKind,
        key: &str,
        entry: CacheEntry,
    ) -> Result<(), AppError> {
        crate::lock(&self.entries).insert((kind, key.to_owned()), entry);
        Ok(())
    }
}

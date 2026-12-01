//! SQLite storage: Cache and AnnotationStore.
//!
//! [`SqliteCache`] implements the [`b2p_app::Cache`] port on top of a
//! disposable SQLite database (`cache.db`).

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use b2p_app::{AppError, Cache, CacheEntry, CacheKind};
use jiff::Timestamp;
use rusqlite::params;

/// Schema version of the cache database.
const SCHEMA_VERSION: u32 = 1;

/// Errors occurring in the storage layer.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite engine error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// File I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A [`Cache`] backed by SQLite.
#[derive(Clone)]
pub struct SqliteCache {
    conn: Arc<Mutex<rusqlite::Connection>>,
}

impl SqliteCache {
    /// Open or create `cache.db` at `path`.
    ///
    /// # Errors
    ///
    /// [`StoreError`] if directory creation, database open or table setup
    /// fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = rusqlite::Connection::open(path)?;
        Self::init(conn)
    }

    /// Open an in-memory cache database, for tests.
    ///
    /// # Errors
    ///
    /// [`StoreError`] if table setup fails.
    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = rusqlite::Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(mut conn: rusqlite::Connection) -> Result<Self, StoreError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let version: u32 =
            conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;

        if version != SCHEMA_VERSION {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "DROP TABLE IF EXISTS entry;
                 CREATE TABLE entry (
                     kind TEXT NOT NULL,
                     key TEXT NOT NULL,
                     payload BLOB NOT NULL,
                     fetched_at TEXT NOT NULL,
                     PRIMARY KEY (kind, key)
                 );",
            )?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

fn kind_to_str(kind: CacheKind) -> &'static str {
    match kind {
        CacheKind::Bug => "bug",
        CacheKind::Search => "search",
        CacheKind::BuildStatus => "build_status",
        CacheKind::PackageInfo => "package_info",
    }
}

#[async_trait]
impl Cache for SqliteCache {
    async fn get(
        &self,
        kind: CacheKind,
        key: &str,
    ) -> Result<Option<CacheEntry>, AppError> {
        let conn = Arc::clone(&self.conn);
        let kind_str = kind_to_str(kind).to_owned();
        let key = key.to_owned();

        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "cache.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare_cached(
                    "SELECT payload, fetched_at FROM entry \
                     WHERE kind = ?1 AND key = ?2",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "cache.db".into(),
                    reason: e.to_string(),
                })?;

            let mut rows = stmt.query(params![kind_str, key]).map_err(|e| {
                AppError::Unreachable {
                    service: "cache.db".into(),
                    reason: e.to_string(),
                }
            })?;

            if let Some(row) =
                rows.next().map_err(|e| AppError::Unreachable {
                    service: "cache.db".into(),
                    reason: e.to_string(),
                })?
            {
                let payload: Vec<u8> =
                    row.get(0).map_err(|e| AppError::Unreachable {
                        service: "cache.db".into(),
                        reason: e.to_string(),
                    })?;
                let fetched_at_str: String =
                    row.get(1).map_err(|e| AppError::Unreachable {
                        service: "cache.db".into(),
                        reason: e.to_string(),
                    })?;
                let fetched_at =
                    fetched_at_str.parse::<Timestamp>().map_err(|e| {
                        AppError::Unreachable {
                            service: "cache.db".into(),
                            reason: e.to_string(),
                        }
                    })?;
                Ok(Some(CacheEntry {
                    payload,
                    fetched_at,
                }))
            } else {
                Ok(None)
            }
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "cache.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn put(
        &self,
        kind: CacheKind,
        key: &str,
        entry: CacheEntry,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let kind_str = kind_to_str(kind).to_owned();
        let key = key.to_owned();
        let fetched_at_str = entry.fetched_at.to_string();

        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "cache.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT OR REPLACE INTO entry \
                 (kind, key, payload, fetched_at) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![kind_str, key, entry.payload, fetched_at_str],
            )
            .map_err(|e| AppError::Unreachable {
                service: "cache.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "cache.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::contract::check_cache;

    use super::*;

    #[tokio::test]
    async fn sqlite_cache_honours_the_contract() {
        let cache = SqliteCache::in_memory().expect("in-memory db");
        check_cache(&cache).await;
    }

    #[tokio::test]
    async fn file_based_cache_creates_directory_and_persists() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("valid time")
            .as_nanos();
        let path = std::env::temp_dir()
            .join(format!("b2p-test-cache-{unique}"))
            .join("cache.db");

        {
            let cache = SqliteCache::open(&path).expect("open new cache");
            check_cache(&cache).await;
        }

        // Reopen existing database and verify data persists
        {
            let cache = SqliteCache::open(&path).expect("reopen cache");
            let entry =
                cache.get(CacheKind::Bug, "k").await.expect("get succeeds");
            assert!(entry.is_some(), "data should persist across reopens");
        }

        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[tokio::test]
    async fn schema_change_recreates_table() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("valid time")
            .as_nanos();
        let path = std::env::temp_dir()
            .join(format!("b2p-test-schema-{unique}"))
            .join("cache.db");

        {
            let cache = SqliteCache::open(&path).expect("open new cache");
            cache
                .put(
                    CacheKind::Bug,
                    "k",
                    CacheEntry {
                        payload: b"old".to_vec(),
                        fetched_at: Timestamp::UNIX_EPOCH,
                    },
                )
                .await
                .expect("put succeeds");
        }

        // Simulate an older or different schema version by altering user_version
        {
            let conn = rusqlite::Connection::open(&path).expect("raw open");
            conn.pragma_update(None, "user_version", 999)
                .expect("change version");
        }

        // Opening again should detect version != SCHEMA_VERSION, recreate table
        {
            let cache =
                SqliteCache::open(&path).expect("open with new version");
            let entry = cache.get(CacheKind::Bug, "k").await.expect("get");
            assert_eq!(entry, None, "table was recreated on schema change");
        }

        // Deleting cache.db loses cached data but recreates transparently
        let _ = std::fs::remove_file(&path);
        {
            let cache = SqliteCache::open(&path).expect("open after deletion");
            assert_eq!(
                cache.get(CacheKind::Bug, "k").await.expect("get"),
                None
            );
            check_cache(&cache).await;
        }

        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }
}

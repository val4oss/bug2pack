//! SQLite storage: Cache and AnnotationStore.
//!
//! [`SqliteCache`] implements the [`b2p_app::Cache`] port on top of a
//! disposable SQLite database (`cache.db`).

mod drafts;

pub use drafts::FileDraftStore;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use b2p_app::{AnnotationStore, AppError, Cache, CacheEntry, CacheKind};
use b2p_domain::{BugAnnotations, BugId, Note, Package, PackageLink, Tag};
use jiff::Timestamp;
use rusqlite::params;
use rusqlite_migration::{M, Migrations};

/// Schema version of the cache database.
const SCHEMA_VERSION: u32 = 1;

/// Migrations for `annotations.db`.
pub fn annotation_migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(
            "CREATE TABLE recent_search (
                id INTEGER PRIMARY KEY,
                query TEXT NOT NULL UNIQUE,
                used_at TEXT NOT NULL
            );
            CREATE INDEX idx_recent_search_used_at
                ON recent_search (used_at DESC);",
        ),
        M::up(
            "CREATE TABLE tag (
                bug_id TEXT NOT NULL,
                name TEXT NOT NULL,
                PRIMARY KEY (bug_id, name)
            );
            CREATE TABLE note (
                id INTEGER PRIMARY KEY,
                bug_id TEXT NOT NULL,
                text TEXT NOT NULL,
                created TEXT NOT NULL,
                updated TEXT NOT NULL,
                UNIQUE (bug_id, created)
            );
            CREATE INDEX idx_note_bug_created ON note (bug_id, created);
            CREATE TABLE package_link (
                bug_id TEXT NOT NULL,
                package TEXT NOT NULL,
                created TEXT NOT NULL,
                PRIMARY KEY (bug_id, package)
            );",
        ),
        // Tracked Packages: Packages the Maintainer follows although no Bug
        // links them. Precious, like every other table of this database.
        M::up(
            "CREATE TABLE tracked_package (
                package TEXT NOT NULL PRIMARY KEY
            );",
        ),
    ])
}

/// Errors occurring in the storage layer.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite engine error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Schema migration error.
    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    /// File I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(unix)]
fn restrict_permissions(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = path.metadata() {
        let mut perms = meta.permissions();
        perms.set_mode(mode);
        let _ = std::fs::set_permissions(path, perms);
    }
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
            #[cfg(unix)]
            restrict_permissions(parent, 0o700);
        }
        let conn = rusqlite::Connection::open(path)?;
        #[cfg(unix)]
        restrict_permissions(path, 0o600);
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
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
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
        CacheKind::PackageSource => "package_source",
        CacheKind::OpenRequests => "open_requests",
        CacheKind::PackageInfo => "package_info",
        CacheKind::PackageVersion => "package_version",
        CacheKind::PackageChangelog => "package_changelog",
        CacheKind::PackageDetails => "package_details",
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

    async fn prune(&self, cutoff: Timestamp) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let cutoff_str = cutoff.to_string();

        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "cache.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "DELETE FROM entry WHERE fetched_at < ?1;",
                params![cutoff_str],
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

/// An [`AnnotationStore`] backed by SQLite (`annotations.db`).
#[derive(Clone)]
pub struct SqliteAnnotationStore {
    conn: Arc<Mutex<rusqlite::Connection>>,
}

impl SqliteAnnotationStore {
    /// Open or create `annotations.db` at `path` and run migrations.
    ///
    /// # Errors
    ///
    /// [`StoreError`] if directory creation, database open or migration fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            restrict_permissions(parent, 0o700);
        }
        let conn = rusqlite::Connection::open(path)?;
        #[cfg(unix)]
        restrict_permissions(path, 0o600);
        Self::init(conn)
    }

    /// Open an in-memory database and run migrations, for tests.
    ///
    /// # Errors
    ///
    /// [`StoreError`] if database open or migration fails.
    pub fn in_memory() -> Result<Self, StoreError> {
        let conn = rusqlite::Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(mut conn: rusqlite::Connection) -> Result<Self, StoreError> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        annotation_migrations().to_latest(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

#[async_trait]
impl AnnotationStore for SqliteAnnotationStore {
    async fn tags(&self, bug: &BugId) -> Result<Vec<Tag>, AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let bug_clone = bug.clone();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT name FROM tag
                     WHERE bug_id = ?1 ORDER BY name ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map(params![bug_id], |row| row.get::<_, String>(0))
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for name in rows {
                let name = name.map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
                if let Ok(tag) = Tag::new(bug_clone.clone(), &name) {
                    result.push(tag);
                }
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn add_tag(&self, tag: &Tag) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = tag.bug_id().to_string();
        let name = tag.name().to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT OR IGNORE INTO tag (bug_id, name) VALUES (?1, ?2);",
                params![bug_id, name],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn remove_tag(
        &self,
        bug: &BugId,
        name: &str,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let name = name.to_lowercase();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "DELETE FROM tag WHERE bug_id = ?1 AND name = ?2;",
                params![bug_id, name],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn notes(&self, bug: &BugId) -> Result<Vec<Note>, AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let bug_clone = bug.clone();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT text, created, updated FROM note
                     WHERE bug_id = ?1 ORDER BY created ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map(params![bug_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for row in rows {
                let (text, created_str, updated_str) =
                    row.map_err(|e| AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    })?;
                let created =
                    created_str.parse::<Timestamp>().map_err(|e| {
                        AppError::Unreachable {
                            service: "annotations.db".into(),
                            reason: e.to_string(),
                        }
                    })?;
                let updated =
                    updated_str.parse::<Timestamp>().map_err(|e| {
                        AppError::Unreachable {
                            service: "annotations.db".into(),
                            reason: e.to_string(),
                        }
                    })?;
                result.push(Note::from_parts(
                    bug_clone.clone(),
                    text,
                    created,
                    updated,
                ));
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn save_note(&self, note: &Note) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = note.bug_id().to_string();
        let text = note.text().to_string();
        let created = note.created().to_string();
        let updated = note.updated().to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT INTO note (bug_id, text, created, updated)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(bug_id, created) DO UPDATE SET
                     text = excluded.text,
                     updated = excluded.updated;",
                params![bug_id, text, created, updated],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn delete_note(
        &self,
        bug: &BugId,
        created: Timestamp,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let created_str = created.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "DELETE FROM note WHERE bug_id = ?1 AND created = ?2;",
                params![bug_id, created_str],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn package_links(
        &self,
        bug: &BugId,
    ) -> Result<Vec<PackageLink>, AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let bug_clone = bug.clone();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT package, created FROM package_link
                     WHERE bug_id = ?1 ORDER BY created ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map(params![bug_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for row in rows {
                let (pkg_str, created_str) =
                    row.map_err(|e| AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    })?;
                let package = pkg_str.parse::<Package>().map_err(|e| {
                    AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    }
                })?;
                let created =
                    created_str.parse::<Timestamp>().map_err(|e| {
                        AppError::Unreachable {
                            service: "annotations.db".into(),
                            reason: e.to_string(),
                        }
                    })?;
                result.push(PackageLink {
                    bug_id: bug_clone.clone(),
                    package,
                    created,
                });
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn add_package_link(
        &self,
        link: &PackageLink,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = link.bug_id.to_string();
        let package = link.package.as_str().to_string();
        let created = link.created.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT OR IGNORE INTO package_link (bug_id, package, created)
                 VALUES (?1, ?2, ?3);",
                params![bug_id, package, created],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn remove_package_link(
        &self,
        bug: &BugId,
        package: &Package,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let bug_id = bug.to_string();
        let package = package.as_str().to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "DELETE FROM package_link
                 WHERE bug_id = ?1 AND package = ?2;",
                params![bug_id, package],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn tracked_packages(&self) -> Result<Vec<Package>, AppError> {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT package FROM tracked_package
                     ORDER BY package ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for row in rows {
                let name = row.map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
                if let Ok(package) = name.parse::<Package>() {
                    result.push(package);
                }
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn add_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let name = package.as_str().to_owned();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT OR IGNORE INTO tracked_package (package)
                 VALUES (?1);",
                params![name],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn remove_tracked_package(
        &self,
        package: &Package,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let name = package.as_str().to_owned();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "DELETE FROM tracked_package WHERE package = ?1;",
                params![name],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn annotated_bugs(&self) -> Result<Vec<BugId>, AppError> {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT bug_id FROM tag
                     UNION
                     SELECT bug_id FROM note
                     UNION
                     SELECT bug_id FROM package_link
                     ORDER BY bug_id ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for row in rows {
                let id_str = row.map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
                if let Ok(id) = id_str.parse::<BugId>() {
                    result.push(id);
                }
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn all_annotations(
        &self,
    ) -> Result<HashMap<BugId, BugAnnotations>, AppError> {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut map: HashMap<BugId, BugAnnotations> = HashMap::new();

            // Tags
            let mut stmt = conn
                .prepare("SELECT bug_id, name FROM tag ORDER BY name ASC;")
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let tag_rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            for row in tag_rows {
                let (bug_str, name) =
                    row.map_err(|e| AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    })?;
                if let Ok(id) = bug_str.parse::<BugId>()
                    && let Ok(tag) = Tag::new(id.clone(), &name)
                {
                    map.entry(id).or_default().tags.push(tag);
                }
            }

            // Notes
            let mut stmt = conn
                .prepare(
                    "SELECT bug_id, text, created, updated FROM note
                     ORDER BY created ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let note_rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            for row in note_rows {
                let (bug_str, text, c_str, u_str) =
                    row.map_err(|e| AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    })?;
                if let Ok(id) = bug_str.parse::<BugId>() {
                    let created = c_str
                        .parse::<Timestamp>()
                        .unwrap_or(Timestamp::UNIX_EPOCH);
                    let updated = u_str
                        .parse::<Timestamp>()
                        .unwrap_or(Timestamp::UNIX_EPOCH);
                    map.entry(id.clone())
                        .or_default()
                        .notes
                        .push(Note::from_parts(id, text, created, updated));
                }
            }

            // Package Links
            let mut stmt = conn
                .prepare(
                    "SELECT bug_id, package, created FROM package_link
                     ORDER BY created ASC;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let link_rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            for row in link_rows {
                let (bug_str, pkg_str, c_str) =
                    row.map_err(|e| AppError::Unreachable {
                        service: "annotations.db".into(),
                        reason: e.to_string(),
                    })?;
                if let Ok(id) = bug_str.parse::<BugId>()
                    && let Ok(package) = pkg_str.parse::<Package>()
                {
                    let created = c_str
                        .parse::<Timestamp>()
                        .unwrap_or(Timestamp::UNIX_EPOCH);
                    map.entry(id.clone())
                        .or_default()
                        .package_links
                        .push(PackageLink::new(id, package, created));
                }
            }

            Ok(map)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn recent_searches(
        &self,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            let mut stmt = conn
                .prepare(
                    "SELECT query FROM recent_search
                     ORDER BY used_at DESC LIMIT ?1;",
                )
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let rows = stmt
                .query_map(params![limit as i64], |row| row.get(0))
                .map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?;
            let mut result = Vec::new();
            for r in rows {
                result.push(r.map_err(|e| AppError::Unreachable {
                    service: "annotations.db".into(),
                    reason: e.to_string(),
                })?);
            }
            Ok(result)
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }

    async fn record_search(
        &self,
        query: &str,
        at: Timestamp,
    ) -> Result<(), AppError> {
        let conn = Arc::clone(&self.conn);
        let query = query.to_owned();
        let at_str = at.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = conn.lock().map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: format!("lock poisoned: {e}"),
            })?;
            conn.execute(
                "INSERT INTO recent_search (query, used_at) VALUES (?1, ?2)
                 ON CONFLICT(query) DO UPDATE SET used_at = excluded.used_at;",
                params![query, at_str],
            )
            .map_err(|e| AppError::Unreachable {
                service: "annotations.db".into(),
                reason: e.to_string(),
            })?;
            Ok(())
        })
        .await
        .map_err(|e| AppError::Unreachable {
            service: "annotations.db".into(),
            reason: format!("task join error: {e}"),
        })?
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::contract::{check_annotation_store, check_cache};

    use super::*;

    #[tokio::test]
    async fn sqlite_annotation_store_honours_the_contract() {
        let store = SqliteAnnotationStore::in_memory().expect("in-memory db");
        check_annotation_store(&store).await;
    }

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

        // Simulate a different schema version by altering user_version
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

    #[tokio::test]
    async fn cache_deletion_does_not_affect_annotations() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("valid time")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("b2p-test-survive-{unique}"));
        let cache_path = dir.join("cache.db");
        let ann_path = dir.join("annotations.db");

        let cache = SqliteCache::open(&cache_path).expect("open cache");
        let store = SqliteAnnotationStore::open(&ann_path).expect("open store");

        let tag = Tag::new(BugId::Bugzilla(1), "cve").expect("tag");
        store.add_tag(&tag).await.expect("add tag");

        // Delete cache.db
        drop(cache);
        std::fs::remove_file(&cache_path).expect("remove cache.db");

        // Annotations are intact
        let tags = store.tags(&BugId::Bugzilla(1)).await.expect("tags");
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name(), "cve");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn sqlite_annotation_store_recent_searches() {
        let store = SqliteAnnotationStore::in_memory().expect("in-memory db");
        assert!(store.recent_searches(10).await.expect("query").is_empty());

        let t1 = Timestamp::from_second(1_000).expect("timestamp");
        let t2 = Timestamp::from_second(2_000).expect("timestamp");
        let t3 = Timestamp::from_second(3_000).expect("timestamp");

        store.record_search("curl", t1).await.expect("record");
        store.record_search("kernel", t2).await.expect("record");
        store.record_search("curl", t3).await.expect("record again");

        let recent = store.recent_searches(10).await.expect("query");
        assert_eq!(recent, vec!["curl", "kernel"]);

        let limited = store.recent_searches(1).await.expect("query");
        assert_eq!(limited, vec!["curl"]);
    }

    #[tokio::test]
    async fn sqlite_annotation_store_persists_to_file() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("valid time")
            .as_nanos();
        let path = std::env::temp_dir()
            .join(format!("b2p-test-ann-{unique}"))
            .join("annotations.db");

        let t = Timestamp::from_second(5_000).expect("timestamp");
        {
            let store =
                SqliteAnnotationStore::open(&path).expect("open new store");
            store.record_search("bsc#123", t).await.expect("record");
        }

        // Reopen existing database and verify data persists
        {
            let store =
                SqliteAnnotationStore::open(&path).expect("reopen store");
            let recent = store.recent_searches(10).await.expect("query");
            assert_eq!(recent, vec!["bsc#123"]);
        }

        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[tokio::test]
    async fn sqlite_cache_prune_removes_old_entries() {
        let cache = SqliteCache::in_memory().expect("in-memory db");
        let t_old = Timestamp::from_second(1_000).expect("timestamp");
        let t_new = Timestamp::from_second(5_000).expect("timestamp");
        let cutoff = Timestamp::from_second(3_000).expect("timestamp");

        cache
            .put(
                CacheKind::Bug,
                "old_bug",
                CacheEntry {
                    payload: b"old".to_vec(),
                    fetched_at: t_old,
                },
            )
            .await
            .expect("put old");

        cache
            .put(
                CacheKind::Bug,
                "new_bug",
                CacheEntry {
                    payload: b"new".to_vec(),
                    fetched_at: t_new,
                },
            )
            .await
            .expect("put new");

        // Prune before cutoff (3000)
        cache.prune(cutoff).await.expect("prune succeeds");

        // Old entry is gone, new entry remains
        let old = cache.get(CacheKind::Bug, "old_bug").await.unwrap();
        assert_eq!(old, None);
        let new = cache.get(CacheKind::Bug, "new_bug").await.unwrap();
        assert!(new.is_some());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sqlite_cache_and_annotations_restrict_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("valid time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("b2p-test-perms-{unique}"));
        let cache_path = dir.join("cache.db");
        let ann_path = dir.join("annotations.db");

        let _cache = SqliteCache::open(&cache_path).expect("open cache");
        let _store =
            SqliteAnnotationStore::open(&ann_path).expect("open store");

        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(dir_mode & 0o777, 0o700, "directory must be 0700");

        let cache_mode =
            std::fs::metadata(&cache_path).unwrap().permissions().mode();
        assert_eq!(cache_mode & 0o777, 0o600, "cache.db must be 0600");

        let ann_mode =
            std::fs::metadata(&ann_path).unwrap().permissions().mode();
        assert_eq!(ann_mode & 0o777, 0o600, "annotations.db must be 0600");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

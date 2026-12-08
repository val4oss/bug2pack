//! [`FileDraftStore`]: one JSON file per Bug in a directory.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use b2p_app::{AppError, DraftStore};
use b2p_domain::{BugId, BugUpdate};

/// Keeps drafts as `<dir>/<bug id>.json`, written to a temporary file and
/// renamed so a crash never leaves half a draft.
#[derive(Debug, Clone)]
pub struct FileDraftStore {
    dir: PathBuf,
}

impl FileDraftStore {
    /// Keep drafts in `dir`, created on the first save.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn file(&self, bug: &BugId) -> PathBuf {
        let name: String = bug
            .to_string()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.dir.join(format!("{name}.json"))
    }
}

fn failure(reason: impl ToString) -> AppError {
    AppError::Unreachable {
        service: "drafts".into(),
        reason: reason.to_string(),
    }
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

fn write(path: &Path, text: &str) -> Result<(), AppError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failure)?;
        #[cfg(unix)]
        restrict_permissions(dir, 0o700);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(failure)?;
    #[cfg(unix)]
    restrict_permissions(&tmp, 0o600);
    std::fs::rename(&tmp, path).map_err(failure)?;
    #[cfg(unix)]
    restrict_permissions(path, 0o600);
    Ok(())
}

#[async_trait]
impl DraftStore for FileDraftStore {
    async fn save(&self, draft: &BugUpdate) -> Result<(), AppError> {
        let text = serde_json::to_string_pretty(draft).map_err(failure)?;
        let path = self.file(&draft.bug);
        tokio::task::spawn_blocking(move || write(&path, &text))
            .await
            .map_err(failure)?
    }

    async fn load(&self, bug: &BugId) -> Result<Option<BugUpdate>, AppError> {
        let path = self.file(bug);
        let text = match tokio::fs::read_to_string(&path).await {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(e) => return Err(failure(e)),
        };
        // A draft that cannot be read is kept on disk and reported, never
        // deleted: it may still be recoverable by hand.
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| failure(format!("{}: {e}", path.display())))
    }

    async fn discard(&self, bug: &BugId) -> Result<(), AppError> {
        match tokio::fs::remove_file(self.file(bug)).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(failure(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use b2p_app::contract::check_draft_store;

    use super::*;

    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("b2p_drafts_{name}_{}", std::process::id()))
    }

    #[tokio::test]
    async fn the_file_store_honours_the_contract() {
        let dir = dir("contract");
        let _ = std::fs::remove_dir_all(&dir);
        check_draft_store(&FileDraftStore::new(&dir)).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_draft_survives_a_new_store_and_a_broken_one_is_kept() {
        let dir = dir("restart");
        let _ = std::fs::remove_dir_all(&dir);
        let bug = BugId::Bugzilla(7);
        let mut draft = BugUpdate::new(bug.clone());
        draft.severity = Some("Critical".into());
        FileDraftStore::new(&dir).save(&draft).await.unwrap();

        let store = FileDraftStore::new(&dir);
        assert_eq!(store.load(&bug).await.unwrap(), Some(draft));

        let file = store.file(&bug);
        std::fs::write(&file, "{ not json").unwrap();
        assert!(store.load(&bug).await.is_err());
        assert!(file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! [`GroupStore`] over `config.toml`: rewrites the `[[group]]` entries and
//! leaves every other line of the file as the Maintainer wrote it.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use b2p_app::domain::Group;
use b2p_app::{AppError, GroupStore};
use serde::Serialize;

use crate::config::GroupConfig;

/// Saves Groups into `config.toml`.
#[derive(Debug, Clone)]
pub struct ConfigGroupStore {
    path: PathBuf,
}

impl ConfigGroupStore {
    /// Store Groups in the config file at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

#[derive(Serialize)]
struct GroupTable<'a> {
    group: &'a [GroupConfig],
}

#[async_trait]
impl GroupStore for ConfigGroupStore {
    async fn save_groups(&self, groups: &[Group]) -> Result<(), AppError> {
        let path = self.path.clone();
        let entries: Vec<GroupConfig> = groups
            .iter()
            .map(|g| GroupConfig {
                name: g.name.clone(),
                rule: g.rule.to_string(),
                from: g.from.clone(),
            })
            .collect();
        tokio::task::spawn_blocking(move || rewrite(&path, &entries))
            .await
            .map_err(|e| failure(&e.to_string()))?
    }
}

fn failure(reason: &str) -> AppError {
    AppError::Unreachable {
        service: "config.toml".into(),
        reason: reason.to_owned(),
    }
}

/// Read the file, swap its `[[group]]` entries, write it back atomically.
fn rewrite(path: &Path, entries: &[GroupConfig]) -> Result<(), AppError> {
    let current = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(failure(&e.to_string())),
    };
    let groups = if entries.is_empty() {
        String::new()
    } else {
        toml::to_string(&GroupTable { group: entries })
            .map_err(|e| failure(&e.to_string()))?
    };
    let text = replace_groups(&current, &groups);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| failure(&e.to_string()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| failure(&e.to_string()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        failure(&e.to_string())
    })
}

/// Drop the `[[group]]` tables of `text`, keep everything else, and
/// append `groups`.
fn replace_groups(text: &str, groups: &str) -> String {
    let mut kept = String::new();
    let mut in_group = false;
    for line in text.lines() {
        let head = line.trim();
        if head.starts_with('[') {
            in_group = head.starts_with("[[group]]");
        }
        if !in_group {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    let kept = kept.trim_end();
    match (kept.is_empty(), groups.is_empty()) {
        (_, true) if kept.is_empty() => String::new(),
        (_, true) => format!("{kept}\n"),
        (true, false) => groups.to_owned(),
        (false, false) => format!("{kept}\n\n{groups}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, rule: &str, from: Option<Vec<String>>) -> Group {
        Group {
            name: name.into(),
            rule: rule.parse().expect("valid rule"),
            from,
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("b2p_group_store_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir.join("config.toml")
    }

    #[tokio::test]
    async fn other_settings_and_comments_are_kept() {
        let path = temp("keep");
        std::fs::write(
            &path,
            "# my key\n[bugzilla]\napi_key = \"k\"\n\n\
             [[group]]\nname = \"old\"\nrule = \"open\"\n\n\
             [[saved_search]]\nname = \"s\"\nquery = \"q\"\n",
        )
        .expect("write");
        let store = ConfigGroupStore::new(path.clone());
        store
            .save_groups(&[group("new", "open", None)])
            .await
            .expect("save");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("# my key"));
        assert!(text.contains("api_key = \"k\""));
        assert!(text.contains("[[saved_search]]"));
        assert!(!text.contains("\"old\""));
        assert!(text.contains("name = \"new\""));
        assert!(toml::from_str::<toml::Table>(&text).is_ok());
    }

    #[tokio::test]
    async fn awkward_characters_round_trip() {
        let path = temp("escape");
        let store = ConfigGroupStore::new(path.clone());
        let g = group(
            "quote \" back\\slash é",
            "summary ~ \"a\\\\b\"",
            Some(vec!["x \"y\"".into()]),
        );
        store
            .save_groups(std::slice::from_ref(&g))
            .await
            .expect("save");
        let cfg: crate::config::Config =
            toml::from_str(&std::fs::read_to_string(&path).expect("read"))
                .expect("valid toml");
        assert_eq!(cfg.group.len(), 1);
        assert_eq!(cfg.group[0].name, g.name);
        assert_eq!(cfg.group[0].from, g.from);
        assert!(cfg.group[0].rule.parse::<b2p_app::domain::Rule>().is_ok());
    }

    #[tokio::test]
    async fn deleting_every_group_leaves_the_rest() {
        let path = temp("empty");
        std::fs::write(
            &path,
            "email = \"a\"\n[[group]]\nname=\"g\"\nrule=\"open\"\n",
        )
        .expect("write");
        ConfigGroupStore::new(path.clone())
            .save_groups(&[])
            .await
            .expect("save");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "email = \"a\"\n"
        );
        assert!(!path.with_extension("toml.tmp").exists());
    }
}

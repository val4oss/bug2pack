//! Configuration loading for bug2pack (`~/.config/b2p/config.toml`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use b2p_app::domain::{
    Group, Role, Rule, SavedSearch, SearchQuery, StatusFilter, Tracker,
};
use color_eyre::eyre::{Result, WrapErr};
use serde::{Deserialize, Serialize};

/// The default name of the config file.
pub const CONFIG_FILE: &str = "config.toml";

/// Representation of `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Config {
    /// The maintainer's default email address.
    #[serde(default)]
    pub email: Option<String>,
    /// Global API key (used if tracker-specific key is not set).
    #[serde(default)]
    pub api_key: Option<String>,
    /// Tracker-specific configurations.
    #[serde(default)]
    pub tracker: TrackerConfigs,
    /// Cache settings.
    #[serde(default)]
    pub cache: CacheConfig,
    /// Default role for email searches ("all", "assignee", "reporter",
    /// "cc", "needinfo").
    #[serde(default)]
    pub search_default_role: Option<String>,
    /// Saved Searches defined by the user.
    #[serde(default)]
    pub saved_search: Vec<SavedSearchConfig>,
    /// Groups defined by the user.
    #[serde(default)]
    pub group: Vec<GroupConfig>,
    /// Build Service instances configured by the user.
    #[serde(default)]
    pub build_service: Vec<BuildServiceConfig>,
}

/// A Build Service entry in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BuildServiceConfig {
    /// Name of this instance (`obs`, `ibs`).
    pub name: String,
    /// API endpoint URL.
    #[serde(default)]
    pub api: Option<String>,
    /// Codestreams to follow.
    #[serde(default)]
    pub codestreams: Vec<String>,
}

/// A saved search entry in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SavedSearchConfig {
    /// Name shown to the Maintainer.
    pub name: String,
    /// The query string.
    pub query: String,
    /// Optional role filter (for email queries): "assignee", "reporter",
    /// "cc", "needinfo".
    #[serde(default)]
    pub role: Option<String>,
    /// Optional status filter: "all", "open", "closed".
    #[serde(default)]
    pub status: Option<String>,
}

/// A Group entry in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GroupConfig {
    /// Name shown to the Maintainer.
    pub name: String,
    /// The rule expression string.
    pub rule: String,
    /// Names of the Saved Searches feeding the Group; `None` means all.
    #[serde(default)]
    pub from: Option<Vec<String>>,
}

/// Cache settings in `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CacheConfig {
    /// Where cached data is kept: "memory" (default) or "disk".
    #[serde(default)]
    pub storage: Option<String>,
    /// Whether to persist Bug details and Comments to disk. Defaults to false.
    #[serde(default)]
    pub persist_bugs: Option<bool>,
    /// Whether to persist Bugs with private comments to disk.
    /// Defaults to false.
    #[serde(default)]
    pub persist_private_bugs: Option<bool>,
    /// TTL for Bug details and Comments, in seconds.
    #[serde(default)]
    pub bug_ttl: Option<u64>,
    /// TTL for search results, in seconds.
    #[serde(default)]
    pub search_ttl: Option<u64>,
    /// TTL for Package build status, in seconds.
    #[serde(default)]
    pub build_ttl: Option<u64>,
    /// TTL for Package versions and changelogs, in seconds.
    #[serde(default)]
    pub package_ttl: Option<u64>,
}

/// Where cached data is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CacheStorage {
    /// Held in memory for this session only; not saved to disk.
    #[default]
    Memory,
    /// Persisted on disk at `$XDG_CACHE_HOME/b2p/cache.db`.
    Disk,
}

/// Tracker sections in `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct TrackerConfigs {
    /// Settings for SUSE Bugzilla (`bsc#`).
    #[serde(default)]
    pub bsc: Option<BugzillaConfig>,
}

/// Settings for SUSE Bugzilla.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct BugzillaConfig {
    /// Bugzilla API key.
    #[serde(default)]
    pub api_key: Option<String>,
    /// Custom base URL.
    #[serde(default)]
    pub url: Option<String>,
}

/// The effective configuration after merging environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    /// Maintainer identity email.
    pub email: Option<String>,
    /// SUSE Bugzilla API key.
    pub bz_api_key: Option<String>,
    /// Custom Bugzilla base URL, if configured.
    pub bz_url: Option<String>,
    /// Storage medium for cached data.
    pub cache_storage: CacheStorage,
    /// Cache policy with resolved TTLs.
    pub cache_policy: b2p_app::CachePolicy,
    /// Path to cache.db.
    pub cache_path: PathBuf,
    /// Path to annotations.db.
    pub annotations_path: PathBuf,
    /// Directory of the drafts of updates being written.
    pub drafts_dir: PathBuf,
    /// Default role filter for searches.
    pub search_default_role: Option<Role>,
    /// Saved Searches (built-ins + user configured).
    pub saved_searches: Vec<SavedSearch>,
    /// Groups defined by the user.
    pub groups: Vec<Group>,
    /// Config parsing errors (such as invalid Group rules).
    pub group_errors: Vec<String>,
    /// Build Service instances and their Codestreams.
    pub build_services: Vec<BuildServiceConfig>,
    /// Path to config.toml, if known.
    pub config_path: Option<PathBuf>,
}

impl ResolvedConfig {
    /// True when running without a Bugzilla API key.
    #[must_use]
    pub const fn is_anonymous(&self) -> bool {
        self.bz_api_key.is_none()
    }
}

/// Determine the config directory following XDG specification.
pub fn config_dir(
    xdg_config_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let xdg = xdg_config_home
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = match xdg {
        Some(dir) => dir,
        None => PathBuf::from(home?).join(".config"),
    };
    Some(base.join("b2p"))
}

/// The directory holding cached data.
pub fn cache_dir(
    xdg_cache_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let xdg = xdg_cache_home
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = match xdg {
        Some(dir) => dir,
        None => PathBuf::from(home?).join(".cache"),
    };
    Some(base.join("b2p"))
}

/// The directory holding precious data (annotations, recent searches).
pub fn data_dir(
    xdg_data_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let xdg = xdg_data_home.map(PathBuf::from).filter(|p| p.is_absolute());
    let base = match xdg {
        Some(dir) => dir,
        None => PathBuf::from(home?).join(".local").join("share"),
    };
    Some(base.join("b2p"))
}

/// The directory holding state worth keeping across runs (drafts).
pub fn state_dir(
    xdg_state_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let xdg = xdg_state_home
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = match xdg {
        Some(dir) => dir,
        None => PathBuf::from(home?).join(".local").join("state"),
    };
    Some(base.join("b2p"))
}

/// Path to `config.toml`.
pub fn config_path(
    xdg_config_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    config_dir(xdg_config_home, home).map(|d| d.join(CONFIG_FILE))
}

/// Load configuration from `path` (if it exists) and merge environment.
pub fn load_from(path: Option<&Path>) -> Result<ResolvedConfig> {
    let config = if let Some(path) = path
        && path.exists()
    {
        check_permissions(path);
        let content = std::fs::read_to_string(path)
            .wrap_err_with(|| format!("cannot read {}", path.display()))?;
        toml::from_str::<Config>(&content)
            .wrap_err_with(|| format!("invalid TOML in {}", path.display()))?
    } else {
        Config::default()
    };

    let bz_cfg = config.tracker.bsc.unwrap_or_default();

    // Environment variables take precedence over config file.
    let email = std::env::var("B2P_EMAIL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or(config.email);

    let bz_api_key = std::env::var("B2P_BZ_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or(bz_cfg.api_key)
        .or(config.api_key);

    let mut cache_policy = b2p_app::CachePolicy::default();
    if let Some(s) = config.cache.bug_ttl {
        cache_policy.bug_ttl = std::time::Duration::from_secs(s);
    }
    if let Some(s) = config.cache.search_ttl {
        cache_policy.search_ttl = std::time::Duration::from_secs(s);
    }
    if let Some(s) = config.cache.build_ttl {
        cache_policy.build_ttl = std::time::Duration::from_secs(s);
    }
    if let Some(s) = config.cache.package_ttl {
        cache_policy.package_ttl = std::time::Duration::from_secs(s);
    }
    if let Some(persist) = config.cache.persist_bugs {
        cache_policy.persist_bugs = persist;
    }
    if let Some(persist_priv) = config.cache.persist_private_bugs {
        cache_policy.persist_private_bugs = persist_priv;
    }

    let cache_storage = match config.cache.storage.as_deref() {
        Some(s) if s.eq_ignore_ascii_case("disk") => CacheStorage::Disk,
        _ => CacheStorage::Memory,
    };

    let cache_path =
        cache_dir(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("cache.db");

    let annotations_path =
        data_dir(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("annotations.db");

    let drafts_dir =
        state_dir(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("drafts");

    let mut saved_searches = Vec::new();
    if let Some(ref user_email) = email {
        saved_searches.push(SavedSearch::new(
            "Assigned to me",
            SearchQuery::Role {
                role: Role::Assignee,
                email: user_email.clone(),
                status: None,
            },
        ));
        saved_searches.push(SavedSearch::new(
            "Needinfo on me",
            SearchQuery::Role {
                role: Role::Needinfo,
                email: user_email.clone(),
                status: None,
            },
        ));
        saved_searches.push(SavedSearch::new(
            "Reported by me",
            SearchQuery::Role {
                role: Role::Reporter,
                email: user_email.clone(),
                status: None,
            },
        ));
        saved_searches.push(SavedSearch::new(
            "CC'd",
            SearchQuery::Role {
                role: Role::Cc,
                email: user_email.clone(),
                status: None,
            },
        ));
    }

    let search_default_role = std::env::var("B2P_SEARCH_DEFAULT_ROLE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or(config.search_default_role)
        .as_deref()
        .and_then(parse_role);

    let mut groups = Vec::new();
    let mut group_errors = Vec::new();

    for s in config.saved_search {
        let name = s.name.trim();
        if name.is_empty() {
            let msg = "Saved search: name cannot be empty".to_string();
            tracing::warn!("{msg}");
            group_errors.push(msg);
            continue;
        }

        let classified = SearchQuery::classify(&s.query, Tracker::Bugzilla);
        let Some(classified) = classified else {
            let msg = format!("Saved search \"{name}\": query cannot be empty");
            tracing::warn!("{msg}");
            group_errors.push(msg);
            continue;
        };

        let role = if let Some(ref r) = s.role {
            let r_trimmed = r.trim();
            let parsed = parse_role(r_trimmed);
            if parsed.is_none() && !r_trimmed.eq_ignore_ascii_case("all") {
                let msg = format!(
                    "Saved search \"{name}\": unknown role \"{r}\" \
                     (expected assignee, reporter, cc, needinfo, all)"
                );
                tracing::warn!("{msg}");
                group_errors.push(msg);
            }
            parsed
        } else {
            None
        };

        let status = if let Some(ref st) = s.status {
            let st_trimmed = st.trim();
            let parsed = parse_status(st_trimmed);
            if parsed.is_none() {
                let msg = format!(
                    "Saved search \"{name}\": unknown status \"{st}\" \
                     (expected all, open, closed)"
                );
                tracing::warn!("{msg}");
                group_errors.push(msg);
            }
            parsed
        } else {
            None
        };

        if role.is_some() && !matches!(classified, SearchQuery::Email(_)) {
            let msg = format!(
                "Saved search \"{name}\": role filter is only supported \
                 for email queries"
            );
            tracing::warn!("{msg}");
            group_errors.push(msg);
        }

        let query = match (classified, role) {
            (SearchQuery::Email(email), Some(role)) => SearchQuery::Role {
                role,
                email,
                status: status.filter(|st| *st != StatusFilter::All),
            },
            (SearchQuery::Email(email), None) => {
                if status.is_some_and(|st| st != StatusFilter::All) {
                    let msg = format!(
                        "Saved search \"{name}\": status filter for email \
                         queries requires role to be set"
                    );
                    tracing::warn!("{msg}");
                    group_errors.push(msg);
                }
                SearchQuery::Email(email)
            }
            (classified, _) => {
                if status.is_some_and(|st| st != StatusFilter::All) {
                    let msg = format!(
                        "Saved search \"{name}\": status filter requires \
                         an email query with role"
                    );
                    tracing::warn!("{msg}");
                    group_errors.push(msg);
                }
                classified
            }
        };

        saved_searches.push(SavedSearch::new(s.name, query));
    }

    for g in config.group {
        match g.rule.parse::<Rule>() {
            Ok(rule) => {
                groups.push(Group {
                    name: g.name,
                    rule,
                    from: g.from,
                });
            }
            Err(e) => {
                let msg = format!("Group \"{}\": {e}", g.name);
                tracing::warn!("{msg}");
                group_errors.push(msg);
            }
        }
    }

    let build_services = if config.build_service.is_empty() {
        vec![BuildServiceConfig {
            name: "obs".to_string(),
            api: Some(b2p_obs::DEFAULT_OBS_URL.to_string()),
            codestreams: vec!["openSUSE:Factory".to_string()],
        }]
    } else {
        config.build_service
    };

    Ok(ResolvedConfig {
        email,
        bz_api_key,
        bz_url: bz_cfg.url,
        cache_storage,
        cache_policy,
        cache_path,
        annotations_path,
        drafts_dir,
        search_default_role,
        saved_searches,
        groups,
        group_errors,
        build_services,
        config_path: path.map(Path::to_path_buf),
    })
}

/// Parse a configured role filter string. "all" (or invalid) maps to `None`.
fn parse_role(s: &str) -> Option<Role> {
    match s.trim().to_lowercase().as_str() {
        "assignee" => Some(Role::Assignee),
        "reporter" => Some(Role::Reporter),
        "cc" => Some(Role::Cc),
        "needinfo" => Some(Role::Needinfo),
        _ => None,
    }
}

/// Parse a configured status filter string.
fn parse_status(s: &str) -> Option<StatusFilter> {
    match s.trim().to_lowercase().as_str() {
        "open" => Some(StatusFilter::Open),
        "closed" => Some(StatusFilter::Closed),
        "all" => Some(StatusFilter::All),
        _ => None,
    }
}

/// Load the application configuration from the standard XDG path.
pub fn load() -> Result<ResolvedConfig> {
    let path = config_path(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    );
    load_from(path.as_deref())
}

#[cfg(unix)]
fn check_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = path.metadata() {
        let mode = meta.permissions().mode();
        if mode & 0o077 != 0 {
            tracing::warn!(
                "config file {} is readable by others ({:04o}); \
                 consider `chmod 600`",
                path.display(),
                mode & 0o777
            );
        }
    }
}

#[cfg(not(unix))]
fn check_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> Option<OsString> {
        Some(s.into())
    }

    #[test]
    fn config_path_respects_xdg() {
        assert_eq!(
            config_path(os("/etc/xdg"), os("/home/user")),
            Some(PathBuf::from("/etc/xdg/b2p/config.toml"))
        );
        assert_eq!(
            config_path(None, os("/home/user")),
            Some(PathBuf::from("/home/user/.config/b2p/config.toml"))
        );
    }

    #[test]
    fn loads_empty_when_missing() {
        let res = load_from(None).unwrap();
        assert_eq!(res.email, None);
        assert!(res.is_anonymous());
    }

    #[test]
    fn parses_config_values() {
        let toml_str = r#"
            email = "dev@example.com"
            [tracker.bsc]
            api_key = "secret-key"
            url = "https://custom.bugzilla.test/rest"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_config.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.email.as_deref(), Some("dev@example.com"));
        assert_eq!(cfg.bz_api_key.as_deref(), Some("secret-key"));
        assert_eq!(
            cfg.bz_url.as_deref(),
            Some("https://custom.bugzilla.test/rest")
        );
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn parses_cache_policy_overrides() {
        let toml_str = r#"
            [cache]
            bug_ttl = 120
            search_ttl = 60
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_cache_config.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(
            cfg.cache_policy.bug_ttl,
            std::time::Duration::from_secs(120)
        );
        assert_eq!(
            cfg.cache_policy.search_ttl,
            std::time::Duration::from_secs(60)
        );
        assert_eq!(
            cfg.cache_policy.build_ttl,
            std::time::Duration::from_secs(1200)
        );
        assert_eq!(cfg.cache_storage, CacheStorage::Memory);
        assert!(!cfg.cache_policy.persist_bugs);
        assert!(!cfg.cache_policy.persist_private_bugs);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn parses_cache_storage_and_privacy_options() {
        let toml_str = r#"
            [cache]
            storage = "disk"
            persist_bugs = true
            persist_private_bugs = true
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_cache_privacy.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.cache_storage, CacheStorage::Disk);
        assert!(cfg.cache_policy.persist_bugs);
        assert!(cfg.cache_policy.persist_private_bugs);
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn data_dir_respects_xdg() {
        assert_eq!(
            data_dir(os("/data"), os("/home/user")),
            Some(PathBuf::from("/data/b2p"))
        );
        assert_eq!(
            data_dir(None, os("/home/user")),
            Some(PathBuf::from("/home/user/.local/share/b2p"))
        );
    }

    #[test]
    fn built_in_saved_searches_appear_with_email() {
        let toml_str = r#"
            email = "dev@example.com"
            [[saved_search]]
            name = "custom kernel"
            query = "kernel"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_saved_search.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.saved_searches.len(), 5);
        assert_eq!(cfg.saved_searches[0].name, "Assigned to me");
        assert_eq!(cfg.saved_searches[1].name, "Needinfo on me");
        assert_eq!(cfg.saved_searches[2].name, "Reported by me");
        assert_eq!(cfg.saved_searches[3].name, "CC'd");
        assert_eq!(cfg.saved_searches[4].name, "custom kernel");
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn built_in_saved_searches_omitted_without_email() {
        let toml_str = r#"
            [[saved_search]]
            name = "custom query"
            query = "crash"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_no_email_saved.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.saved_searches.len(), 1);
        assert_eq!(cfg.saved_searches[0].name, "custom query");
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn parses_search_default_role() {
        let toml_str = r#"
            search_default_role = "assignee"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_role_cfg.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.search_default_role, Some(Role::Assignee));
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn default_role_defaults_to_none_when_all_or_omitted() {
        let toml_str = r#"
            search_default_role = "all"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_role_all.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.search_default_role, None);
        let _ = std::fs::remove_file(tmp);

        let default_cfg = load_from(None).unwrap();
        assert_eq!(default_cfg.search_default_role, None);
    }

    #[test]
    fn parses_groups_and_tolerates_rule_syntax_errors() {
        let toml_str = r#"
            [[group]]
            name = "CVE"
            rule = 'summary ~ "^VUL-0: CVE" and open'
            from = ["Assigned to me"]

            [[group]]
            name = "Broken"
            rule = 'summary ~ ('
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_groups.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.groups.len(), 1);
        assert_eq!(cfg.groups[0].name, "CVE");
        assert_eq!(cfg.groups[0].from, Some(vec!["Assigned to me".into()]));
        assert_eq!(cfg.group_errors.len(), 1);
        assert!(cfg.group_errors[0].contains("Group \"Broken\""));
        assert!(cfg.group_errors[0].contains("column"));
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn parses_saved_search_with_role_and_status() {
        let toml_str = r#"
            [[saved_search]]
            name = "Alice Open Assignee"
            query = "alice@example.com"
            role = "assignee"
            status = "open"

            [[saved_search]]
            name = "Alice Closed Needinfo"
            query = "alice@example.com"
            role = "needinfo"
            status = "closed"

            [[saved_search]]
            name = "Alice All Status Reporter"
            query = "alice@example.com"
            role = "reporter"
            status = "all"

            [[saved_search]]
            name = "Alice CC Default Status"
            query = "alice@example.com"
            role = "cc"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_saved_role_status.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.saved_searches.len(), 4);

        assert_eq!(cfg.saved_searches[0].name, "Alice Open Assignee");
        assert_eq!(
            cfg.saved_searches[0].query,
            SearchQuery::Role {
                role: Role::Assignee,
                email: "alice@example.com".into(),
                status: Some(StatusFilter::Open),
            }
        );

        assert_eq!(cfg.saved_searches[1].name, "Alice Closed Needinfo");
        assert_eq!(
            cfg.saved_searches[1].query,
            SearchQuery::Role {
                role: Role::Needinfo,
                email: "alice@example.com".into(),
                status: Some(StatusFilter::Closed),
            }
        );

        assert_eq!(cfg.saved_searches[2].name, "Alice All Status Reporter");
        assert_eq!(
            cfg.saved_searches[2].query,
            SearchQuery::Role {
                role: Role::Reporter,
                email: "alice@example.com".into(),
                status: None,
            }
        );

        assert_eq!(cfg.saved_searches[3].name, "Alice CC Default Status");
        assert_eq!(
            cfg.saved_searches[3].query,
            SearchQuery::Role {
                role: Role::Cc,
                email: "alice@example.com".into(),
                status: None,
            }
        );
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn validates_saved_search_errors() {
        let toml_str = r#"
            [[saved_search]]
            name = "Invalid Role"
            query = "alice@example.com"
            role = "invalid"

            [[saved_search]]
            name = "Invalid Status"
            query = "alice@example.com"
            role = "assignee"
            status = "pending"

            [[saved_search]]
            name = "Role On Keywords"
            query = "curl"
            role = "assignee"

            [[saved_search]]
            name = "Status On Email Without Role"
            query = "alice@example.com"
            status = "open"
        "#;
        let tmp = std::env::temp_dir().join("b2p_test_saved_errors.toml");
        std::fs::write(&tmp, toml_str).unwrap();

        let cfg = load_from(Some(&tmp)).unwrap();
        assert_eq!(cfg.group_errors.len(), 4);
        assert!(cfg.group_errors[0].contains("unknown role"));
        assert!(cfg.group_errors[1].contains("unknown status"));
        assert!(cfg.group_errors[2].contains("only supported for email"));
        assert!(cfg.group_errors[3].contains("requires role to be set"));
        let _ = std::fs::remove_file(tmp);
    }
}

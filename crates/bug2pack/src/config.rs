//! Configuration loading for bug2pack (`~/.config/b2p/config.toml`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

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
}

/// Cache settings in `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CacheConfig {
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
    /// Cache policy with resolved TTLs.
    pub cache_policy: b2p_app::CachePolicy,
    /// Path to cache.db.
    pub cache_path: PathBuf,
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

    let cache_path =
        cache_dir(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("cache.db");

    Ok(ResolvedConfig {
        email,
        bz_api_key,
        bz_url: bz_cfg.url,
        cache_policy,
        cache_path,
    })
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
                "config file {} is readable by others ({:04o}); consider `chmod 600`",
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
        let _ = std::fs::remove_file(tmp);
    }
}

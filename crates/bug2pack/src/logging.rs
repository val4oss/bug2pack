//! Logging to `$XDG_STATE_HOME/b2p/b2p.log`. Stdout belongs to the TUI, so
//! nothing is ever printed there. Secrets are redacted so they never appear
//! in log output.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use color_eyre::eyre::{Result, WrapErr, eyre};
use regex::Regex;
use tracing_appender::non_blocking::{NonBlocking, WorkerGuard};
use tracing_subscriber::EnvFilter;

/// Name of the log file inside the state directory.
const LOG_FILE: &str = "b2p.log";

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static HEADER_KEY_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(X-BUGZILLA-API-KEY\s*[:=]\s*)([^\s,;]+)")
        .expect("valid regex")
});

#[allow(clippy::expect_used, reason = "constant pattern, tested")]
static QUERY_KEY_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(api_key=)([^&\s]+)").expect("valid regex")
});

/// Redact known secrets and sensitive patterns from text.
pub fn redact_text(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if !secret.trim().is_empty() {
            out = out.replace(secret, "[REDACTED]");
        }
    }
    out = HEADER_KEY_REGEX
        .replace_all(&out, "${1}[REDACTED]")
        .into_owned();
    out = QUERY_KEY_REGEX
        .replace_all(&out, "${1}[REDACTED]")
        .into_owned();
    out
}

/// A [`tracing_subscriber::fmt::MakeWriter`] that redacts secrets.
#[derive(Clone)]
pub struct RedactingMakeWriter {
    inner: NonBlocking,
    secrets: Arc<Vec<String>>,
}

/// A writer wrapper executing the redaction on each write.
pub struct RedactingWriter {
    inner: NonBlocking,
    secrets: Arc<Vec<String>>,
}

impl Write for RedactingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let redacted = redact_text(&text, &self.secrets);
        self.inner.write_all(redacted.as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RedactingMakeWriter {
    type Writer = RedactingWriter;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter {
            inner: self.inner.clone(),
            secrets: Arc::clone(&self.secrets),
        }
    }
}

/// The directory holding b2p's state (log, drafts): `$XDG_STATE_HOME/b2p`,
/// or `~/.local/state/b2p` when that variable is unset, empty or relative.
pub fn state_dir(
    xdg_state_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let xdg = xdg_state_home
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = match xdg {
        Some(dir) => dir,
        None => PathBuf::from(home?).join(".local/state"),
    };
    Some(base.join("b2p"))
}

/// Start logging to the log file, redacting any provided secrets.
pub fn init(secrets: &[&str]) -> Result<WorkerGuard> {
    let dir =
        state_dir(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
            .ok_or_else(|| eyre!("cannot find a state directory: set HOME"))?;
    init_in(&dir, secrets)
}

fn init_in(dir: &Path, secrets: &[&str]) -> Result<WorkerGuard> {
    std::fs::create_dir_all(dir)
        .wrap_err_with(|| format!("cannot create {}", dir.display()))?;
    let file = tracing_appender::rolling::never(dir, LOG_FILE);
    let (writer, guard) = tracing_appender::non_blocking(file);
    let make_writer = RedactingMakeWriter {
        inner: writer,
        secrets: Arc::new(secrets.iter().map(|s| (*s).to_string()).collect()),
    };
    let default_filter = concat!(
        "info,",
        "b2p=debug,",
        "b2p_app=debug,",
        "b2p_bugzilla=debug,",
        "b2p_tui=debug,",
        "b2p_store=debug,",
        "bug2pack=debug",
    );
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(default_filter));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(make_writer)
        .with_ansi(false)
        .try_init()
        .map_err(|e| eyre!("cannot start logging: {e}"))?;
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> Option<OsString> {
        Some(s.into())
    }

    #[test]
    fn xdg_state_home_wins() {
        assert_eq!(
            state_dir(os("/data/state"), os("/home/me")),
            Some(PathBuf::from("/data/state/b2p"))
        );
    }

    #[test]
    fn falls_back_to_the_home_directory() {
        assert_eq!(
            state_dir(None, os("/home/me")),
            Some(PathBuf::from("/home/me/.local/state/b2p"))
        );
    }

    #[test]
    fn empty_or_relative_xdg_is_ignored() {
        for bad in ["", "relative/dir"] {
            assert_eq!(
                state_dir(os(bad), os("/home/me")),
                Some(PathBuf::from("/home/me/.local/state/b2p"))
            );
        }
    }

    #[test]
    fn no_home_and_no_xdg_gives_nothing() {
        assert_eq!(state_dir(None, None), None);
    }

    #[test]
    fn redacts_explicit_secrets_and_header_and_query() {
        let secrets = vec!["super-secret-bz-key".to_string()];
        let raw_bare = "Configured key is super-secret-bz-key for tracker";
        assert_eq!(
            redact_text(raw_bare, &secrets),
            "Configured key is [REDACTED] for tracker"
        );

        let raw = concat!(
            "Sending request to https://bugzilla/rest/bug?",
            "api_key=query_secret with header ",
            "X-BUGZILLA-API-KEY: other_secret"
        );
        let redacted = redact_text(raw, &secrets);

        assert!(!redacted.contains("query_secret"));
        assert!(!redacted.contains("other_secret"));
        assert!(redacted.contains("api_key=[REDACTED]"));
        assert!(redacted.contains("X-BUGZILLA-API-KEY: [REDACTED]"));
    }
}

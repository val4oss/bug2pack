//! Logging to `$XDG_STATE_HOME/b2p/b2p.log`. Stdout belongs to the TUI, so
//! nothing is ever printed there.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr, eyre};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

/// Name of the log file inside the state directory.
const LOG_FILE: &str = "b2p.log";

/// The directory holding b2p's state (log, drafts): `$XDG_STATE_HOME/b2p`,
/// or `~/.local/state/b2p` when that variable is unset, empty or relative
/// (the XDG specification says to ignore relative paths).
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

/// Start logging to the log file. Keep the returned guard alive until the
/// program ends: dropping it flushes and stops the background writer.
///
/// The level comes from `RUST_LOG`, `info` by default.
pub fn init() -> Result<WorkerGuard> {
    let dir =
        state_dir(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
            .ok_or_else(|| eyre!("cannot find a state directory: set HOME"))?;
    init_in(&dir)
}

fn init_in(dir: &Path) -> Result<WorkerGuard> {
    std::fs::create_dir_all(dir)
        .wrap_err_with(|| format!("cannot create {}", dir.display()))?;
    let file = tracing_appender::rolling::never(dir, LOG_FILE);
    let (writer, guard) = tracing_appender::non_blocking(file);
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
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
}

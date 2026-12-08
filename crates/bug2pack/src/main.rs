//! Binary `b2p`: configuration and wiring of the adapters.

mod config;
mod group_store;
mod logging;
mod wiring;

use b2p_app::AppHandle;
use clap::Parser;
use color_eyre::eyre::Result;

/// A terminal interface to follow Bugs and the Packages they affect.
#[derive(Debug, Parser)]
#[command(name = "b2p", version, about)]
struct Cli {
    /// Use fake data instead of the real Bug Trackers (no network).
    #[arg(long)]
    mock: bool,
    /// Persist cached data to disk (default is in-memory ephemeral cache).
    #[arg(long, conflicts_with = "ephemeral")]
    disk_cache: bool,
    /// Keep cached data in memory only (default).
    #[arg(long)]
    ephemeral: bool,
    /// Clear the on-disk cache (cache.db) and exit.
    #[arg(long)]
    clear_cache: bool,
}

fn clear_disk_cache(path: &std::path::Path) {
    let mut cleared = false;
    if path.exists() {
        if let Err(e) = std::fs::remove_file(path) {
            tracing::warn!(
                error = %e,
                path = %path.display(),
                "failed to remove cache"
            );
        } else {
            cleared = true;
        }
    }
    let wal = path.with_extension("db-wal");
    if wal.exists() {
        let _ = std::fs::remove_file(wal);
    }
    let shm = path.with_extension("db-shm");
    if shm.exists() {
        let _ = std::fs::remove_file(shm);
    }
    if cleared {
        println!("Cleared cache at {}", path.display());
    } else {
        println!("No cache file found at {}", path.display());
    }
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let cli = Cli::parse();
    let mut cfg = config::load()?;
    if cli.clear_cache {
        clear_disk_cache(&cfg.cache_path);
        return Ok(());
    }
    if cli.disk_cache {
        cfg.cache_storage = config::CacheStorage::Disk;
    }
    if cli.ephemeral {
        cfg.cache_storage = config::CacheStorage::Memory;
    }

    let secrets: Vec<&str> = cfg.bz_api_key.as_deref().into_iter().collect();
    // Keep the guard alive: dropping it stops the background log writer.
    let _log_guard = logging::init(&secrets)?;

    tracing::info!(
        mock = cli.mock,
        cache_storage = ?cfg.cache_storage,
        anonymous = cfg.is_anonymous(),
        email = ?cfg.email,
        "starting b2p"
    );

    let app = wiring::build(cli.mock, &cfg)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    // The application task is spawned on the runtime, so enter it first.
    let handle = {
        let _enter = runtime.enter();
        AppHandle::spawn(app)
    };
    let mut codestreams = Vec::new();
    for bs in &cfg.build_services {
        for cs in &bs.codestreams {
            codestreams.push(b2p_app::domain::Codestream::new(&bs.name, cs));
        }
    }

    b2p_tui::run(
        &runtime,
        handle,
        b2p_tui::Settings {
            mock: cli.mock,
            anonymous: cfg.is_anonymous(),
            saved_searches: cfg.saved_searches,
            search_default_role: cfg.search_default_role,
            groups: cfg.groups,
            codestreams,
            config_errors: cfg.group_errors,
        },
    )?;

    // Prune expired cache entries on exit when using disk storage.
    if !cli.mock && cfg.cache_storage == config::CacheStorage::Disk {
        let max_age = jiff::Span::new().hours(24);
        if let Ok(cutoff) = jiff::Timestamp::now().checked_sub(max_age)
            && let Ok(cache) = b2p_store::SqliteCache::open(&cfg.cache_path)
        {
            use b2p_app::Cache;
            let _ = runtime.block_on(cache.prune(cutoff));
        }
    }

    tracing::info!("b2p stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_disk_cache_removes_files_when_they_exist() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("b2p_test_clear_{unique}.db"));
        std::fs::write(&path, b"cache data").unwrap();
        let wal = path.with_extension("db-wal");
        std::fs::write(&wal, b"wal data").unwrap();

        assert!(path.exists());
        assert!(wal.exists());

        clear_disk_cache(&path);

        assert!(!path.exists());
        assert!(!wal.exists());

        // Calling again on absent file does not error
        clear_disk_cache(&path);
    }
}

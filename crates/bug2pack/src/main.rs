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
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let cli = Cli::parse();
    let cfg = config::load()?;

    let secrets: Vec<&str> = cfg.bz_api_key.as_deref().into_iter().collect();
    // Keep the guard alive: dropping it stops the background log writer.
    let _log_guard = logging::init(&secrets)?;

    tracing::info!(
        mock = cli.mock,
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
    tracing::info!("b2p stopped");
    Ok(())
}

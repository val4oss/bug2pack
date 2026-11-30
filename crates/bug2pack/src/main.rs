//! Binary `b2p`: configuration and wiring of the adapters.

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
    // Keep the guard alive: dropping it stops the background log writer.
    let _log_guard = logging::init()?;
    tracing::info!(mock = cli.mock, "starting b2p");

    let app = wiring::build(cli.mock)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    // The application task is spawned on the runtime, so enter it first.
    let handle = {
        let _enter = runtime.enter();
        AppHandle::spawn(app)
    };
    b2p_tui::run(&runtime, handle, b2p_tui::Settings { mock: cli.mock })?;
    tracing::info!("b2p stopped");
    Ok(())
}

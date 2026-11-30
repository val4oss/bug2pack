//! Wiring: the only place where adapters are chosen and connected to the
//! application (see ADR 0002).

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{App, TrackerRegistry};
use b2p_fake::FakeBugTracker;
use color_eyre::eyre::{Result, bail};

/// The Bug Tracker a bare number in the search box refers to.
const DEFAULT_TRACKER: Tracker = Tracker::Bugzilla;

/// Build the application. With `mock`, every port is served by the fakes of
/// `b2p-fake`, so nothing touches the network.
pub fn build(mock: bool) -> Result<App> {
    if !mock {
        bail!(
            "the real Bug Trackers are not available yet (planned for \
             Slice 2): run `b2p --mock` to use fake data"
        );
    }
    let registry = TrackerRegistry::new()
        .with(Tracker::Bugzilla, Arc::new(FakeBugTracker::bundled()));
    Ok(App::new(Arc::new(registry), DEFAULT_TRACKER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_trackers_are_refused_until_they_exist() {
        let err = build(false).map(|_| ()).unwrap_err();
        assert!(err.to_string().contains("--mock"), "{err}");
    }

    #[tokio::test]
    async fn mock_mode_builds_an_app_on_fake_data() {
        let app = build(true).unwrap();
        let bug = app
            .get_bug
            .execute(&b2p_app::domain::BugId::Bugzilla(1_000_001))
            .await;
        assert!(bug.is_ok());
    }
}

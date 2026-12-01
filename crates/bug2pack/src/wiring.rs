//! Wiring: the only place where adapters are chosen and connected to the
//! application (see ADR 0002).

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{App, TrackerRegistry};
use b2p_bugzilla::BugzillaAdapter;
use b2p_fake::FakeBugTracker;
use color_eyre::eyre::Result;

use crate::config::ResolvedConfig;

/// The Bug Tracker a bare number in the search box refers to.
const DEFAULT_TRACKER: Tracker = Tracker::Bugzilla;

/// Build the application. With `mock`, every port is served by the fakes of
/// `b2p-fake`, so nothing touches the network.
pub fn build(mock: bool, config: &ResolvedConfig) -> Result<App> {
    let registry = if mock {
        TrackerRegistry::new()
            .with(Tracker::Bugzilla, Arc::new(FakeBugTracker::bundled()))
    } else {
        let base_url = config
            .bz_url
            .as_deref()
            .unwrap_or(b2p_bugzilla::DEFAULT_BASE_URL);
        let adapter = BugzillaAdapter::new(base_url, config.bz_api_key.clone());
        TrackerRegistry::new().with(Tracker::Bugzilla, Arc::new(adapter))
    };
    Ok(App::new(Arc::new(registry), DEFAULT_TRACKER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_trackers_are_wired_when_mock_is_false() {
        let cfg = ResolvedConfig {
            email: None,
            bz_api_key: None,
            bz_url: None,
        };
        let app = build(false, &cfg);
        assert!(app.is_ok());
    }

    #[tokio::test]
    async fn mock_mode_builds_an_app_on_fake_data() {
        let cfg = ResolvedConfig {
            email: None,
            bz_api_key: None,
            bz_url: None,
        };
        let app = build(true, &cfg).unwrap();
        let bug = app
            .get_bug
            .execute(&b2p_app::domain::BugId::Bugzilla(1_000_001))
            .await;
        assert!(bug.is_ok());
    }
}

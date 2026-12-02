//! Wiring: the only place where adapters are chosen and connected to the
//! application (see ADR 0002).

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{
    AnnotationStore, App, Cache, CachingBugTracker, DraftStore, TrackerRegistry,
};
use b2p_bugzilla::BugzillaAdapter;
use b2p_fake::{
    FakeBugTracker, InMemoryAnnotationStore, InMemoryCache, InMemoryDraftStore,
};
use b2p_store::{FileDraftStore, SqliteAnnotationStore, SqliteCache};
use color_eyre::eyre::Result;

use crate::config::ResolvedConfig;
use crate::group_store::ConfigGroupStore;

/// The Bug Tracker a bare number in the search box refers to.
const DEFAULT_TRACKER: Tracker = Tracker::Bugzilla;

/// Build the application. With `mock`, every port is served by the fakes of
/// `b2p-fake`, so nothing touches the network.
pub fn build(mock: bool, config: &ResolvedConfig) -> Result<App> {
    let cache: Arc<dyn Cache> = if mock {
        Arc::new(InMemoryCache::new())
    } else {
        Arc::new(SqliteCache::open(&config.cache_path)?)
    };

    let annotations: Arc<dyn AnnotationStore> = if mock {
        Arc::new(InMemoryAnnotationStore::new())
    } else {
        Arc::new(SqliteAnnotationStore::open(&config.annotations_path)?)
    };

    let registry = if mock {
        let fake = Arc::new(FakeBugTracker::bundled());
        let caching = Arc::new(CachingBugTracker::new(
            fake,
            Arc::clone(&cache),
            config.cache_policy.clone(),
        ));
        TrackerRegistry::new().with(Tracker::Bugzilla, caching)
    } else {
        let base_url = config
            .bz_url
            .as_deref()
            .unwrap_or(b2p_bugzilla::DEFAULT_BASE_URL);
        let adapter =
            Arc::new(BugzillaAdapter::new(base_url, config.bz_api_key.clone()));
        let caching = Arc::new(CachingBugTracker::new(
            adapter,
            Arc::clone(&cache),
            config.cache_policy.clone(),
        ));
        TrackerRegistry::new().with(Tracker::Bugzilla, caching)
    };
    let drafts: Arc<dyn DraftStore> = if mock {
        Arc::new(InMemoryDraftStore::new())
    } else {
        Arc::new(FileDraftStore::new(&config.drafts_dir))
    };
    let app = App::new(Arc::new(registry), annotations, DEFAULT_TRACKER)
        .with_draft_store(drafts);
    Ok(match &config.config_path {
        Some(path) => {
            app.with_group_store(Arc::new(ConfigGroupStore::new(path.clone())))
        }
        None => app,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> ResolvedConfig {
        ResolvedConfig {
            email: None,
            bz_api_key: None,
            bz_url: None,
            cache_policy: b2p_app::CachePolicy::default(),
            cache_path: std::env::temp_dir().join("b2p_test_wiring.db"),
            annotations_path: std::env::temp_dir()
                .join("b2p_test_wiring_ann.db"),
            drafts_dir: std::env::temp_dir().join("b2p_test_wiring_drafts"),
            search_default_role: None,
            saved_searches: Vec::new(),
            groups: Vec::new(),
            group_errors: Vec::new(),
            config_path: None,
        }
    }

    #[test]
    fn real_trackers_are_wired_when_mock_is_false() {
        let cfg = test_config();
        let app = build(false, &cfg);
        assert!(app.is_ok());
    }

    #[tokio::test]
    async fn mock_mode_builds_an_app_on_fake_data() {
        let cfg = test_config();
        let app = build(true, &cfg).unwrap();
        let bug = app
            .get_bug
            .execute(&b2p_app::domain::BugId::Bugzilla(1_000_001))
            .await;
        assert!(bug.is_ok());
    }
}

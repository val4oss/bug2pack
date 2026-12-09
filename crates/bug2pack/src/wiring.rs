//! Wiring: the only place where adapters are chosen and connected to the
//! application (see ADR 0002).

use std::sync::Arc;

use b2p_app::domain::Tracker;
use b2p_app::{
    AnnotationStore, App, BuildServiceRegistry, Cache, CachingBugTracker,
    CachingBuildService, DraftStore, TrackerRegistry,
};
use b2p_bugzilla::BugzillaAdapter;
use b2p_fake::{
    FakeBugTracker, FakeBuildService, InMemoryAnnotationStore, InMemoryCache,
    InMemoryDraftStore,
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
    let cache: Arc<dyn Cache> = if mock
        || config.cache_storage == crate::config::CacheStorage::Memory
    {
        Arc::new(InMemoryCache::new())
    } else {
        Arc::new(SqliteCache::open(&config.cache_path)?)
    };

    let annotations: Arc<dyn AnnotationStore> = if mock {
        Arc::new(InMemoryAnnotationStore::new())
    } else {
        Arc::new(SqliteAnnotationStore::open(&config.annotations_path)?)
    };

    let bug_cache: Arc<dyn Cache> = if mock
        || config.cache_storage == crate::config::CacheStorage::Memory
        || !config.cache_policy.persist_bugs
    {
        Arc::new(InMemoryCache::new())
    } else {
        Arc::clone(&cache)
    };

    let registry = if mock {
        let fake = Arc::new(FakeBugTracker::bundled());
        let caching = Arc::new(CachingBugTracker::new(
            fake,
            Arc::clone(&bug_cache),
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
            Arc::clone(&bug_cache),
            config.cache_policy.clone(),
        ));
        TrackerRegistry::new().with(Tracker::Bugzilla, caching)
    };
    let drafts: Arc<dyn DraftStore> = if mock {
        Arc::new(InMemoryDraftStore::new())
    } else {
        Arc::new(FileDraftStore::new(&config.drafts_dir))
    };

    let build_services = if mock {
        let obs_fake = Arc::new(FakeBuildService::bundled("obs"));
        let ibs_fake = Arc::new(FakeBuildService::bundled("ibs"));
        let obs_caching = Arc::new(CachingBuildService::new(
            obs_fake,
            Arc::clone(&cache),
            config.cache_policy.clone(),
        ));
        let ibs_caching = Arc::new(CachingBuildService::new(
            ibs_fake,
            Arc::clone(&cache),
            config.cache_policy.clone(),
        ));
        BuildServiceRegistry::new()
            .with("obs", obs_caching)
            .with("ibs", ibs_caching)
    } else {
        let mut reg = BuildServiceRegistry::new();
        let runner = Arc::new(b2p_obs::ProcessOscRunner::new());
        for bs in &config.build_services {
            let api = bs.api.as_deref().unwrap_or(b2p_obs::DEFAULT_OBS_URL);
            let adapter = Arc::new(b2p_obs::ObsAdapter::new(
                &bs.name,
                api,
                Arc::clone(&runner) as Arc<dyn b2p_obs::OscRunner>,
            ));
            let caching = Arc::new(CachingBuildService::new(
                adapter,
                Arc::clone(&cache),
                config.cache_policy.clone(),
            ));
            reg = reg.with(&bs.name, caching);
        }
        reg
    };

    let app = App::new(Arc::new(registry), annotations, DEFAULT_TRACKER)
        .with_draft_store(drafts)
        .with_build_services(Arc::new(build_services));
    Ok(match &config.config_path {
        Some(path) => {
            app.with_group_store(Arc::new(ConfigGroupStore::new(path.clone())))
        }
        None => app,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new() -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let pid = std::process::id();
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("b2p_test_wiring_{pid}_{unique}_{id}"));
            let _ = std::fs::create_dir_all(&path);
            Self { path }
        }

        fn path(&self) -> &std::path::Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn test_config(dir: &TestDir) -> ResolvedConfig {
        ResolvedConfig {
            email: None,
            bz_api_key: None,
            bz_url: None,
            cache_storage: crate::config::CacheStorage::Memory,
            cache_policy: b2p_app::CachePolicy::default(),
            cache_path: dir.path().join("cache.db"),
            annotations_path: dir.path().join("annotations.db"),
            drafts_dir: dir.path().join("drafts"),
            search_default_role: None,
            saved_searches: Vec::new(),
            groups: Vec::new(),
            group_errors: Vec::new(),
            build_services: Vec::new(),
            config_path: None,
        }
    }

    #[test]
    fn real_trackers_are_wired_when_mock_is_false() {
        let dir = TestDir::new();
        let cfg = test_config(&dir);
        let app = build(false, &cfg);
        assert!(app.is_ok());
    }

    #[test]
    fn memory_cache_storage_builds_without_disk_cache() {
        let dir = TestDir::new();
        let mut cfg = test_config(&dir);
        // Non-existent invalid path would fail if opened with SqliteCache::open
        cfg.cache_path = PathBuf::from("/proc/invalid/cannot_create/cache.db");
        let app = build(false, &cfg);
        assert!(app.is_ok(), "memory cache should not touch disk path");
    }

    #[test]
    fn disk_cache_storage_opens_sqlite_cache() {
        let dir = TestDir::new();
        let mut cfg = test_config(&dir);
        cfg.cache_storage = crate::config::CacheStorage::Disk;
        let app = build(false, &cfg);
        assert!(app.is_ok());
        assert!(cfg.cache_path.exists());
    }

    #[tokio::test]
    async fn mock_mode_builds_an_app_on_fake_data() {
        let dir = TestDir::new();
        let cfg = test_config(&dir);
        let app = build(true, &cfg).unwrap();
        let bug = app
            .get_bug
            .execute(&b2p_app::domain::BugId::Bugzilla(1_000_001))
            .await;
        assert!(bug.is_ok());
    }

    #[tokio::test]
    async fn memory_cache_caches_searches_in_ram() {
        use b2p_app::SearchOutcome;

        let dir = TestDir::new();
        let cfg = test_config(&dir);
        let app = build(true, &cfg).unwrap();

        let outcome1 = app.search.execute("curl").await.unwrap();
        let SearchOutcome::Hits(hits1) = outcome1 else {
            panic!("expected hits");
        };
        assert!(!hits1.hits.is_empty());

        let outcome2 = app.search.execute("curl").await.unwrap();
        let SearchOutcome::Hits(hits2) = outcome2 else {
            panic!("expected hits");
        };
        assert_eq!(hits1.hits.len(), hits2.hits.len());
    }
}

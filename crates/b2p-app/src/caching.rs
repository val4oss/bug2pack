//! Caching decorators for [`BugTracker`] and [`BuildService`] ports.
//!
//! Stored entries are validated against a [`CachePolicy`] time-to-live.
//! Expired data is refreshed from upstream when possible; when upstream is
//! unreachable, expired data is served marked as stale.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use b2p_domain::{Bug, BugId, Codestream, Package};
use jiff::{Span, Timestamp};

use crate::AppError;
use crate::ports::{
    BugTracker, BuildService, Cache, CacheEntry, CacheKind, PackageInfo,
    SearchHit, TrackerQuery,
};

/// Time-to-live settings for each kind of cached data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachePolicy {
    /// TTL for Bug details and Comments.
    pub bug_ttl: Duration,
    /// TTL for search results.
    pub search_ttl: Duration,
    /// TTL for Package build status.
    pub build_ttl: Duration,
    /// TTL for Package versions and changelogs.
    pub package_ttl: Duration,
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self {
            bug_ttl: Duration::from_secs(600), // 10 minutes
            search_ttl: Duration::from_secs(240), // 4 minutes
            build_ttl: Duration::from_secs(1200), // 20 minutes
            package_ttl: Duration::from_secs(3600), // 1 hour
        }
    }
}

fn is_fresh(fetched_at: Timestamp, ttl: Duration, now: Timestamp) -> bool {
    let secs = i64::try_from(ttl.as_secs()).unwrap_or(i64::MAX);
    let span = Span::new().seconds(secs);
    fetched_at.checked_add(span).is_ok_and(|exp| now <= exp)
}

/// A [`BugTracker`] decorator that caches results in a [`Cache`].
pub struct CachingBugTracker {
    inner: Arc<dyn BugTracker>,
    cache: Arc<dyn Cache>,
    policy: CachePolicy,
}

impl CachingBugTracker {
    /// Wrap `inner` with `cache` using the given `policy`.
    #[must_use]
    pub fn new(
        inner: Arc<dyn BugTracker>,
        cache: Arc<dyn Cache>,
        policy: CachePolicy,
    ) -> Self {
        Self {
            inner,
            cache,
            policy,
        }
    }

    /// Wrap `inner` with `cache` using the default [`CachePolicy`].
    #[must_use]
    pub fn with_default_policy(
        inner: Arc<dyn BugTracker>,
        cache: Arc<dyn Cache>,
    ) -> Self {
        Self::new(inner, cache, CachePolicy::default())
    }

    async fn get_bug_internal(
        &self,
        id: &BugId,
        bypass_cache: bool,
    ) -> Result<Bug, AppError> {
        let key = id.to_string();
        let cached = self.cache.get(CacheKind::Bug, &key).await.ok().flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.bug_ttl, now)
            && let Ok(mut bug) = serde_json::from_slice::<Bug>(&entry.payload)
        {
            tracing::debug!(id = %id, "CachingBugTracker: bug cache hit");
            bug.stale = false;
            return Ok(bug);
        }

        tracing::debug!(
            id = %id,
            bypass_cache = bypass_cache,
            "CachingBugTracker: fetching fresh bug from tracker"
        );
        match self.inner.get_bug(id).await {
            Ok(mut fresh_bug) => {
                fresh_bug.stale = false;
                if let Ok(payload) = serde_json::to_vec(&fresh_bug) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::Bug,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                tracing::debug!(
                    id = %id,
                    "CachingBugTracker: cached fresh bug"
                );
                Ok(fresh_bug)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(mut stale_bug) =
                        serde_json::from_slice::<Bug>(&entry.payload)
                {
                    tracing::debug!(
                        id = %id,
                        error = %err,
                        "CachingBugTracker: returning stale bug on error"
                    );
                    stale_bug.stale = true;
                    return Ok(stale_bug);
                }
                Err(err)
            }
        }
    }

    async fn search_internal(
        &self,
        query: &TrackerQuery,
        bypass_cache: bool,
    ) -> Result<Vec<SearchHit>, AppError> {
        let key = match query {
            TrackerQuery::Email(email) => format!("email:{email}"),
            TrackerQuery::Role { role, email } => {
                format!("email:{email}:role:{role:?}")
            }
            TrackerQuery::Keywords(kw) => format!("keywords:{kw}"),
        };
        let cached =
            self.cache.get(CacheKind::Search, &key).await.ok().flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.search_ttl, now)
            && let Ok(mut hits) =
                serde_json::from_slice::<Vec<SearchHit>>(&entry.payload)
        {
            tracing::debug!(
                key = %key,
                hits = hits.len(),
                "CachingBugTracker: search cache hit"
            );
            for hit in &mut hits {
                hit.bug.stale = false;
            }
            return Ok(hits);
        }

        tracing::debug!(
            key = %key,
            bypass_cache = bypass_cache,
            "CachingBugTracker: search cache miss, querying tracker"
        );
        match self.inner.search(query).await {
            Ok(mut fresh_hits) => {
                for hit in &mut fresh_hits {
                    hit.bug.stale = false;
                }
                if let Ok(payload) = serde_json::to_vec(&fresh_hits) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::Search,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                tracing::debug!(
                    key = %key,
                    hits = fresh_hits.len(),
                    "CachingBugTracker: cached fresh search hits"
                );
                Ok(fresh_hits)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(mut stale_hits) =
                        serde_json::from_slice::<Vec<SearchHit>>(&entry.payload)
                {
                    tracing::debug!(
                        key = %key,
                        error = %err,
                        hits = stale_hits.len(),
                        "CachingBugTracker: returning stale search hits on error"
                    );
                    for hit in &mut stale_hits {
                        hit.bug.stale = true;
                    }
                    return Ok(stale_hits);
                }
                Err(err)
            }
        }
    }
}

#[async_trait]
impl BugTracker for CachingBugTracker {
    fn name(&self) -> &str {
        self.inner.name()
    }

    async fn search(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        self.search_internal(query, false).await
    }

    async fn search_fresh(
        &self,
        query: &TrackerQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        self.search_internal(query, true).await
    }

    async fn get_bug(&self, id: &BugId) -> Result<Bug, AppError> {
        self.get_bug_internal(id, false).await
    }

    async fn get_bug_fresh(&self, id: &BugId) -> Result<Bug, AppError> {
        self.get_bug_internal(id, true).await
    }

    async fn update_bug(
        &self,
        update: &b2p_domain::BugUpdate,
    ) -> Result<(), AppError> {
        self.inner.update_bug(update).await
    }

    async fn find_user(&self, email: &str) -> Result<bool, AppError> {
        self.inner.find_user(email).await
    }
}

/// A [`BuildService`] decorator that caches results in a [`Cache`].
pub struct CachingBuildService {
    inner: Arc<dyn BuildService>,
    cache: Arc<dyn Cache>,
    policy: CachePolicy,
}

impl CachingBuildService {
    /// Wrap `inner` with `cache` using the given `policy`.
    #[must_use]
    pub fn new(
        inner: Arc<dyn BuildService>,
        cache: Arc<dyn Cache>,
        policy: CachePolicy,
    ) -> Self {
        Self {
            inner,
            cache,
            policy,
        }
    }

    /// Wrap `inner` with `cache` using the default [`CachePolicy`].
    #[must_use]
    pub fn with_default_policy(
        inner: Arc<dyn BuildService>,
        cache: Arc<dyn Cache>,
    ) -> Self {
        Self::new(inner, cache, CachePolicy::default())
    }

    async fn package_info_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<PackageInfo, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::PackageInfo, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
            && let Ok(info) =
                serde_json::from_slice::<PackageInfo>(&entry.payload)
        {
            return Ok(info);
        }

        match self.inner.package_info(package, codestream).await {
            Ok(fresh_info) => {
                if let Ok(payload) = serde_json::to_vec(&fresh_info) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::PackageInfo,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_info)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(stale_info) =
                        serde_json::from_slice::<PackageInfo>(&entry.payload)
                {
                    return Ok(stale_info);
                }
                Err(err)
            }
        }
    }
}

#[async_trait]
impl BuildService for CachingBuildService {
    fn name(&self) -> &str {
        self.inner.name()
    }

    async fn package_info(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        self.package_info_internal(package, codestream, false).await
    }

    async fn package_info_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        self.package_info_internal(package, codestream, true).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use b2p_domain::{Openness, Status};
    use jiff::ToSpan;

    use super::*;

    #[derive(Default)]
    struct MockCache {
        entries: Mutex<HashMap<(CacheKind, String), CacheEntry>>,
    }

    #[async_trait]
    impl Cache for MockCache {
        async fn get(
            &self,
            kind: CacheKind,
            key: &str,
        ) -> Result<Option<CacheEntry>, AppError> {
            let entries = self.entries.lock().unwrap();
            Ok(entries.get(&(kind, key.to_string())).cloned())
        }

        async fn put(
            &self,
            kind: CacheKind,
            key: &str,
            entry: CacheEntry,
        ) -> Result<(), AppError> {
            self.entries
                .lock()
                .unwrap()
                .insert((kind, key.to_string()), entry);
            Ok(())
        }
    }

    struct MockTracker {
        bug: Mutex<Result<Bug, AppError>>,
        hits: Mutex<Result<Vec<SearchHit>, AppError>>,
        calls: Mutex<usize>,
    }

    impl MockTracker {
        fn new(bug: Bug) -> Self {
            Self {
                bug: Mutex::new(Ok(bug)),
                hits: Mutex::new(Ok(Vec::new())),
                calls: Mutex::new(0),
            }
        }

        fn fail(reason: &str) -> Self {
            Self {
                bug: Mutex::new(Err(AppError::Unreachable {
                    service: "mock".into(),
                    reason: reason.into(),
                })),
                hits: Mutex::new(Err(AppError::Unreachable {
                    service: "mock".into(),
                    reason: reason.into(),
                })),
                calls: Mutex::new(0),
            }
        }
    }

    #[async_trait]
    impl BugTracker for MockTracker {
        fn name(&self) -> &str {
            "mock"
        }

        async fn search(
            &self,
            _query: &TrackerQuery,
        ) -> Result<Vec<SearchHit>, AppError> {
            *self.calls.lock().unwrap() += 1;
            self.hits.lock().unwrap().clone()
        }

        async fn get_bug(&self, _id: &BugId) -> Result<Bug, AppError> {
            *self.calls.lock().unwrap() += 1;
            self.bug.lock().unwrap().clone()
        }
    }

    fn sample_bug() -> Bug {
        Bug::new(
            BugId::Bugzilla(1),
            "crash in curl",
            Status::new("NEW", Openness::Open),
        )
    }

    #[tokio::test]
    async fn fresh_hit_returns_cached_without_calling_source() {
        let bug = sample_bug();
        let tracker = Arc::new(MockTracker::new(bug.clone()));
        let cache = Arc::new(MockCache::default());

        let payload = serde_json::to_vec(&bug).unwrap();
        cache
            .put(
                CacheKind::Bug,
                "bsc#1",
                CacheEntry {
                    payload,
                    fetched_at: Timestamp::now(),
                },
            )
            .await
            .unwrap();

        let caching =
            CachingBugTracker::with_default_policy(tracker.clone(), cache);
        let res = caching.get_bug(&BugId::Bugzilla(1)).await.unwrap();

        assert_eq!(res.summary, "crash in curl");
        assert!(!res.stale);
        assert_eq!(*tracker.calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn expired_hit_with_source_up_refreshes_cache() {
        let mut old_bug = sample_bug();
        old_bug.summary = "old summary".into();
        let mut new_bug = sample_bug();
        new_bug.summary = "fresh summary".into();

        let tracker = Arc::new(MockTracker::new(new_bug));
        let cache = Arc::new(MockCache::default());

        let old_time = Timestamp::now().checked_sub(1.hours()).unwrap();
        cache
            .put(
                CacheKind::Bug,
                "bsc#1",
                CacheEntry {
                    payload: serde_json::to_vec(&old_bug).unwrap(),
                    fetched_at: old_time,
                },
            )
            .await
            .unwrap();

        let caching = CachingBugTracker::with_default_policy(
            tracker.clone(),
            cache.clone(),
        );
        let res = caching.get_bug(&BugId::Bugzilla(1)).await.unwrap();

        assert_eq!(res.summary, "fresh summary");
        assert!(!res.stale);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);

        // Cached entry was updated
        let cached = cache.get(CacheKind::Bug, "bsc#1").await.unwrap().unwrap();
        let stored: Bug = serde_json::from_slice(&cached.payload).unwrap();
        assert_eq!(stored.summary, "fresh summary");
    }

    #[tokio::test]
    async fn expired_hit_with_source_down_returns_stale() {
        let bug = sample_bug();
        let tracker = Arc::new(MockTracker::fail("network outage"));
        let cache = Arc::new(MockCache::default());

        let old_time = Timestamp::now().checked_sub(1.hours()).unwrap();
        cache
            .put(
                CacheKind::Bug,
                "bsc#1",
                CacheEntry {
                    payload: serde_json::to_vec(&bug).unwrap(),
                    fetched_at: old_time,
                },
            )
            .await
            .unwrap();

        let caching =
            CachingBugTracker::with_default_policy(tracker.clone(), cache);
        let res = caching.get_bug(&BugId::Bugzilla(1)).await.unwrap();

        assert_eq!(res.summary, "crash in curl");
        assert!(res.stale, "must be marked stale when source is down");
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn miss_with_source_down_returns_error() {
        let tracker = Arc::new(MockTracker::fail("network outage"));
        let cache = Arc::new(MockCache::default());

        let caching =
            CachingBugTracker::with_default_policy(tracker.clone(), cache);
        let err = caching.get_bug(&BugId::Bugzilla(1)).await.unwrap_err();

        assert!(matches!(err, AppError::Unreachable { .. }));
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn fresh_call_bypasses_fresh_cache() {
        let mut cached_bug = sample_bug();
        cached_bug.summary = "cached version".into();
        let mut fresh_bug = sample_bug();
        fresh_bug.summary = "upstream version".into();

        let tracker = Arc::new(MockTracker::new(fresh_bug));
        let cache = Arc::new(MockCache::default());

        cache
            .put(
                CacheKind::Bug,
                "bsc#1",
                CacheEntry {
                    payload: serde_json::to_vec(&cached_bug).unwrap(),
                    fetched_at: Timestamp::now(),
                },
            )
            .await
            .unwrap();

        let caching =
            CachingBugTracker::with_default_policy(tracker.clone(), cache);
        let res = caching.get_bug_fresh(&BugId::Bugzilla(1)).await.unwrap();

        assert_eq!(res.summary, "upstream version");
        assert!(!res.stale);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }
}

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
    BugTracker, BuildService, BuildStatus, Cache, CacheEntry, CacheKind,
    ChangelogEntry, OpenRequest, PackageDetails, PackageInfo, PackageSource,
    PackageVersion, SearchHit, TrackerQuery,
};

/// Time-to-live settings for each kind of cached data and privacy rules.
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
    /// Whether to persist Bug details and Comments to the cache.
    pub persist_bugs: bool,
    /// Whether to persist Bugs containing private comments to the cache.
    pub persist_private_bugs: bool,
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self {
            bug_ttl: Duration::from_secs(600), // 10 minutes
            search_ttl: Duration::from_secs(240), // 4 minutes
            build_ttl: Duration::from_secs(1200), // 20 minutes
            package_ttl: Duration::from_secs(3600), // 1 hour
            persist_bugs: false,
            persist_private_bugs: false,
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
                let should_cache = self.policy.persist_private_bugs
                    || !fresh_bug.has_private_comments();
                if should_cache
                    && let Ok(payload) = serde_json::to_vec(&fresh_bug)
                {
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
                    cached = should_cache,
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
            TrackerQuery::Role {
                role,
                email,
                status,
            } => {
                let status_part = match status {
                    Some(s) => format!(":status:{s:?}"),
                    None => String::new(),
                };
                format!("email:{email}:role:{role:?}{status_part}")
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
                    tracing::debug!(
                        key = %key,
                        hits = fresh_hits.len(),
                        "CachingBugTracker: cached fresh search hits"
                    );
                }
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
                        "CachingBugTracker: \
                         returning stale search hits on error"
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

    async fn package_source_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<PackageSource, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::PackageSource, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
        {
            if let Ok(opt) =
                serde_json::from_slice::<Option<PackageSource>>(&entry.payload)
            {
                match opt {
                    Some(source) => return Ok(source),
                    None => {
                        return Err(AppError::NotFound(format!(
                            "Package not found: {}/{}",
                            codestream.project, package
                        )));
                    }
                }
            } else if let Ok(source) =
                serde_json::from_slice::<PackageSource>(&entry.payload)
            {
                return Ok(source);
            }
        }

        match self.inner.package_source(package, codestream).await {
            Ok(fresh_source) => {
                if let Ok(payload) = serde_json::to_vec(&Some(&fresh_source)) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::PackageSource,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_source)
            }
            Err(err) => {
                if let AppError::NotFound(ref msg) = err {
                    let lower = msg.to_ascii_lowercase();
                    if !lower.contains("project not found")
                        && let Ok(payload) =
                            serde_json::to_vec(&Option::<PackageSource>::None)
                    {
                        let _ = self
                            .cache
                            .put(
                                CacheKind::PackageSource,
                                &key,
                                CacheEntry {
                                    payload,
                                    fetched_at: now,
                                },
                            )
                            .await;
                    }
                } else if let Some(entry) = cached {
                    if let Ok(Some(stale)) =
                        serde_json::from_slice::<Option<PackageSource>>(
                            &entry.payload,
                        )
                    {
                        return Ok(stale);
                    } else if let Ok(stale) =
                        serde_json::from_slice::<PackageSource>(&entry.payload)
                    {
                        return Ok(stale);
                    }
                }
                Err(err)
            }
        }
    }

    async fn build_status_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<Vec<BuildStatus>, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::BuildStatus, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.build_ttl, now)
            && let Ok(status) =
                serde_json::from_slice::<Vec<BuildStatus>>(&entry.payload)
        {
            return Ok(status);
        }

        match self.inner.build_status(package, codestream).await {
            Ok(fresh_status) => {
                if let Ok(payload) = serde_json::to_vec(&fresh_status) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::BuildStatus,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_status)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(stale_status) =
                        serde_json::from_slice::<Vec<BuildStatus>>(
                            &entry.payload,
                        )
                {
                    return Ok(stale_status);
                }
                Err(err)
            }
        }
    }

    async fn open_requests_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<Vec<OpenRequest>, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::OpenRequests, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.build_ttl, now)
            && let Ok(requests) =
                serde_json::from_slice::<Vec<OpenRequest>>(&entry.payload)
        {
            return Ok(requests);
        }

        match self.inner.open_requests(package, codestream).await {
            Ok(fresh_requests) => {
                if let Ok(payload) = serde_json::to_vec(&fresh_requests) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::OpenRequests,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_requests)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(stale_requests) =
                        serde_json::from_slice::<Vec<OpenRequest>>(
                            &entry.payload,
                        )
                {
                    return Ok(stale_requests);
                }
                Err(err)
            }
        }
    }

    async fn package_version_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<PackageVersion, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::PackageVersion, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
        {
            if let Ok(opt) =
                serde_json::from_slice::<Option<PackageVersion>>(&entry.payload)
            {
                match opt {
                    Some(ver) => return Ok(ver),
                    None => {
                        return Err(AppError::NotFound(format!(
                            "Package not found: {}/{}",
                            codestream.project, package
                        )));
                    }
                }
            } else if let Ok(ver) =
                serde_json::from_slice::<PackageVersion>(&entry.payload)
            {
                return Ok(ver);
            }
        }

        let cached_source = self
            .cache
            .get(CacheKind::PackageSource, &key)
            .await
            .ok()
            .flatten();
        if !bypass_cache
            && let Some(entry) = &cached_source
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
        {
            if let Ok(Some(src)) =
                serde_json::from_slice::<Option<PackageSource>>(&entry.payload)
            {
                return Ok(PackageVersion {
                    package: src.package,
                    codestream: src.codestream,
                    version: src.version,
                    devel_project: src.devel_project,
                });
            } else if let Ok(src) =
                serde_json::from_slice::<PackageSource>(&entry.payload)
            {
                return Ok(PackageVersion {
                    package: src.package,
                    codestream: src.codestream,
                    version: src.version,
                    devel_project: src.devel_project,
                });
            }
        }

        match self.inner.package_version(package, codestream).await {
            Ok(fresh_version) => {
                if let Ok(payload) = serde_json::to_vec(&Some(&fresh_version)) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::PackageVersion,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_version)
            }
            Err(err) => {
                if let AppError::NotFound(ref msg) = err {
                    let lower = msg.to_ascii_lowercase();
                    if !lower.contains("project not found")
                        && let Ok(payload) =
                            serde_json::to_vec(&Option::<PackageVersion>::None)
                    {
                        let _ = self
                            .cache
                            .put(
                                CacheKind::PackageVersion,
                                &key,
                                CacheEntry {
                                    payload,
                                    fetched_at: now,
                                },
                            )
                            .await;
                    }
                } else if let Some(entry) = cached {
                    if let Ok(Some(stale)) =
                        serde_json::from_slice::<Option<PackageVersion>>(
                            &entry.payload,
                        )
                    {
                        return Ok(stale);
                    } else if let Ok(stale) =
                        serde_json::from_slice::<PackageVersion>(&entry.payload)
                    {
                        return Ok(stale);
                    }
                }
                Err(err)
            }
        }
    }

    async fn package_changelog_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<Vec<ChangelogEntry>, AppError> {
        let key = format!(
            "{}:{}:{}",
            self.inner.name(),
            package.as_str(),
            codestream.project
        );
        let cached = self
            .cache
            .get(CacheKind::PackageChangelog, &key)
            .await
            .ok()
            .flatten();
        let now = Timestamp::now();

        if !bypass_cache
            && let Some(entry) = &cached
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
            && let Ok(changelog) =
                serde_json::from_slice::<Vec<ChangelogEntry>>(&entry.payload)
        {
            return Ok(changelog);
        }

        let cached_source = self
            .cache
            .get(CacheKind::PackageSource, &key)
            .await
            .ok()
            .flatten();
        if !bypass_cache
            && let Some(entry) = &cached_source
            && is_fresh(entry.fetched_at, self.policy.package_ttl, now)
        {
            if let Ok(Some(src)) =
                serde_json::from_slice::<Option<PackageSource>>(&entry.payload)
            {
                return Ok(src.changelog);
            } else if let Ok(src) =
                serde_json::from_slice::<PackageSource>(&entry.payload)
            {
                return Ok(src.changelog);
            }
        }

        match self.inner.package_changelog(package, codestream).await {
            Ok(fresh_changelog) => {
                if let Ok(payload) = serde_json::to_vec(&fresh_changelog) {
                    let _ = self
                        .cache
                        .put(
                            CacheKind::PackageChangelog,
                            &key,
                            CacheEntry {
                                payload,
                                fetched_at: now,
                            },
                        )
                        .await;
                }
                Ok(fresh_changelog)
            }
            Err(err) => {
                if let Some(entry) = cached
                    && let Ok(stale) = serde_json::from_slice::<
                        Vec<ChangelogEntry>,
                    >(&entry.payload)
                {
                    return Ok(stale);
                }
                Err(err)
            }
        }
    }

    async fn package_details_internal(
        &self,
        package: &Package,
        codestream: &Codestream,
        bypass_cache: bool,
    ) -> Result<PackageDetails, AppError> {
        let (source, (build_status, open_requests)) = tokio::try_join!(
            self.package_source_internal(package, codestream, bypass_cache),
            async {
                tokio::try_join!(
                    self.build_status_internal(
                        package,
                        codestream,
                        bypass_cache
                    ),
                    self.open_requests_internal(
                        package,
                        codestream,
                        bypass_cache
                    ),
                )
            }
        )?;
        Ok(PackageDetails::new(
            package.clone(),
            codestream.clone(),
            source.changelog,
            build_status,
            open_requests,
            source.patches,
        ))
    }
}

#[async_trait]
impl BuildService for CachingBuildService {
    fn name(&self) -> &str {
        self.inner.name()
    }

    async fn package_version(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        self.package_version_internal(package, codestream, false)
            .await
    }

    async fn package_version_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageVersion, AppError> {
        self.package_version_internal(package, codestream, true)
            .await
    }

    async fn package_changelog(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<ChangelogEntry>, AppError> {
        self.package_changelog_internal(package, codestream, false)
            .await
    }

    async fn package_source(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageSource, AppError> {
        self.package_source_internal(package, codestream, false)
            .await
    }

    async fn build_status(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<BuildStatus>, AppError> {
        self.build_status_internal(package, codestream, false).await
    }

    async fn open_requests(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<Vec<OpenRequest>, AppError> {
        self.open_requests_internal(package, codestream, false)
            .await
    }

    async fn package_details(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageDetails, AppError> {
        self.package_details_internal(package, codestream, false)
            .await
    }

    async fn package_details_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageDetails, AppError> {
        self.package_details_internal(package, codestream, true)
            .await
    }

    async fn package_info(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        let source = self.package_source(package, codestream).await?;
        let (status, requests) = tokio::try_join!(
            self.build_status(package, codestream),
            self.open_requests(package, codestream),
        )?;
        Ok(PackageInfo::new(source, status, requests))
    }

    async fn package_info_fresh(
        &self,
        package: &Package,
        codestream: &Codestream,
    ) -> Result<PackageInfo, AppError> {
        let source = self
            .package_source_internal(package, codestream, true)
            .await?;
        let (status, requests) = tokio::try_join!(
            self.build_status_internal(package, codestream, true),
            self.open_requests_internal(package, codestream, true),
        )?;
        Ok(PackageInfo::new(source, status, requests))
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

    fn caching_policy() -> CachePolicy {
        CachePolicy {
            persist_bugs: true,
            ..Default::default()
        }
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
            CachingBugTracker::new(tracker.clone(), cache, caching_policy());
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

        let caching = CachingBugTracker::new(
            tracker.clone(),
            cache.clone(),
            caching_policy(),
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
            CachingBugTracker::new(tracker.clone(), cache, caching_policy());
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
            CachingBugTracker::new(tracker.clone(), cache, caching_policy());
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
            CachingBugTracker::new(tracker.clone(), cache, caching_policy());
        let res = caching.get_bug_fresh(&BugId::Bugzilla(1)).await.unwrap();

        assert_eq!(res.summary, "upstream version");
        assert!(!res.stale);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }

    struct MockBuildService {
        source_calls: Mutex<usize>,
        status_calls: Mutex<usize>,
        request_calls: Mutex<usize>,
    }

    #[async_trait]
    impl BuildService for MockBuildService {
        fn name(&self) -> &str {
            "obs"
        }

        async fn package_source(
            &self,
            pkg: &Package,
            cs: &Codestream,
        ) -> Result<PackageSource, AppError> {
            *self.source_calls.lock().unwrap() += 1;
            Ok(PackageSource {
                package: pkg.clone(),
                codestream: cs.clone(),
                version: "1.0.0".into(),
                devel_project: None,
                changelog: Vec::new(),
                patches: vec!["curl-fix.patch".into()],
            })
        }

        async fn build_status(
            &self,
            _pkg: &Package,
            _cs: &Codestream,
        ) -> Result<Vec<BuildStatus>, AppError> {
            *self.status_calls.lock().unwrap() += 1;
            Ok(vec![BuildStatus {
                repository: "standard".into(),
                arch: "x86_64".into(),
                state: "succeeded".into(),
            }])
        }

        async fn open_requests(
            &self,
            _pkg: &Package,
            _cs: &Codestream,
        ) -> Result<Vec<OpenRequest>, AppError> {
            *self.request_calls.lock().unwrap() += 1;
            Ok(vec![OpenRequest::new("1001", "Update to 1.0.1")])
        }
    }

    #[tokio::test]
    async fn caching_build_service_caches_calls_independently() {
        let service = Arc::new(MockBuildService {
            source_calls: Mutex::new(0),
            status_calls: Mutex::new(0),
            request_calls: Mutex::new(0),
        });
        let cache = Arc::new(MockCache::default());
        let caching =
            CachingBuildService::with_default_policy(service.clone(), cache);
        let pkg: Package = "curl".parse().unwrap();
        let cs = Codestream::new("obs", "openSUSE:Factory");

        // First call populates cache
        let info = caching.package_info(&pkg, &cs).await.unwrap();
        assert_eq!(info.version, "1.0.0");
        assert_eq!(*service.source_calls.lock().unwrap(), 1);
        assert_eq!(*service.status_calls.lock().unwrap(), 1);
        assert_eq!(*service.request_calls.lock().unwrap(), 1);

        // Second call hits cache for all three
        let info2 = caching.package_info(&pkg, &cs).await.unwrap();
        assert_eq!(info2.version, "1.0.0");
        assert_eq!(*service.source_calls.lock().unwrap(), 1);
        assert_eq!(*service.status_calls.lock().unwrap(), 1);
        assert_eq!(*service.request_calls.lock().unwrap(), 1);

        // Fresh call bypasses cache
        let info3 = caching.package_info_fresh(&pkg, &cs).await.unwrap();
        assert_eq!(info3.version, "1.0.0");
        assert_eq!(*service.source_calls.lock().unwrap(), 2);
        assert_eq!(*service.status_calls.lock().unwrap(), 2);
        assert_eq!(*service.request_calls.lock().unwrap(), 2);

        // package_version hits cached source without extra calls
        let ver = caching.package_version(&pkg, &cs).await.unwrap();
        assert_eq!(ver.version, "1.0.0");
        assert_eq!(*service.source_calls.lock().unwrap(), 2);

        // package_details hits cached changelog, status, and requests
        let details = caching.package_details(&pkg, &cs).await.unwrap();
        assert_eq!(details.build_status.len(), 1);
        assert_eq!(details.open_requests[0].id, "1001");
        assert_eq!(details.open_requests[0].description, "Update to 1.0.1");
        assert_eq!(details.patches, vec!["curl-fix.patch"]);
        assert_eq!(*service.source_calls.lock().unwrap(), 2);
        assert_eq!(*service.status_calls.lock().unwrap(), 2);
        assert_eq!(*service.request_calls.lock().unwrap(), 2);
    }

    struct MissingPackageBuildService {
        source_calls: Mutex<usize>,
        status_calls: Mutex<usize>,
        request_calls: Mutex<usize>,
    }

    #[async_trait]
    impl BuildService for MissingPackageBuildService {
        fn name(&self) -> &str {
            "obs"
        }

        async fn package_source(
            &self,
            _pkg: &Package,
            _cs: &Codestream,
        ) -> Result<PackageSource, AppError> {
            *self.source_calls.lock().unwrap() += 1;
            Err(AppError::NotFound(
                "Package not found: openSUSE:Factory/missing".into(),
            ))
        }

        async fn build_status(
            &self,
            _pkg: &Package,
            _cs: &Codestream,
        ) -> Result<Vec<BuildStatus>, AppError> {
            *self.status_calls.lock().unwrap() += 1;
            Ok(Vec::new())
        }

        async fn open_requests(
            &self,
            _pkg: &Package,
            _cs: &Codestream,
        ) -> Result<Vec<OpenRequest>, AppError> {
            *self.request_calls.lock().unwrap() += 1;
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn caching_build_service_negatively_caches_missing_package() {
        let service = Arc::new(MissingPackageBuildService {
            source_calls: Mutex::new(0),
            status_calls: Mutex::new(0),
            request_calls: Mutex::new(0),
        });
        let cache = Arc::new(MockCache::default());
        let caching =
            CachingBuildService::with_default_policy(service.clone(), cache);
        let pkg: Package = "missing".parse().unwrap();
        let cs = Codestream::new("obs", "openSUSE:Factory");

        // First call fails on package_source and short-circuits
        let err = caching.package_info(&pkg, &cs).await.unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));
        assert_eq!(*service.source_calls.lock().unwrap(), 1);
        assert_eq!(*service.status_calls.lock().unwrap(), 0);
        assert_eq!(*service.request_calls.lock().unwrap(), 0);

        // Second call hits negative cache: no new calls to inner service
        let err2 = caching.package_info(&pkg, &cs).await.unwrap_err();
        assert!(matches!(err2, AppError::NotFound(_)));
        assert_eq!(*service.source_calls.lock().unwrap(), 1);
        assert_eq!(*service.status_calls.lock().unwrap(), 0);
        assert_eq!(*service.request_calls.lock().unwrap(), 0);

        // Fresh call bypasses negative cache
        let err3 = caching.package_info_fresh(&pkg, &cs).await.unwrap_err();
        assert!(matches!(err3, AppError::NotFound(_)));
        assert_eq!(*service.source_calls.lock().unwrap(), 2);
        assert_eq!(*service.status_calls.lock().unwrap(), 0);
        assert_eq!(*service.request_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn caching_bug_tracker_caches_in_provided_cache() {
        let bug = Bug::new(
            BugId::Bugzilla(42),
            "crash",
            Status::new("NEW", Openness::Open),
        );
        let tracker = Arc::new(MockTracker::new(bug.clone()));
        let cache = Arc::new(MockCache::default());
        let caching = CachingBugTracker::with_default_policy(
            tracker.clone(),
            cache.clone(),
        );

        let res = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);

        // Cached in provided cache
        let key = bug.id.to_string();
        let cached = cache.get(CacheKind::Bug, &key).await.unwrap();
        assert!(cached.is_some());

        // Next call hits cache
        let res2 = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res2.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn caching_bug_tracker_caches_search_hits() {
        let bug = sample_bug();
        let tracker = Arc::new(MockTracker {
            bug: Mutex::new(Ok(bug.clone())),
            hits: Mutex::new(Ok(vec![SearchHit {
                bug,
                roles: Vec::new(),
            }])),
            calls: Mutex::new(0),
        });
        let cache = Arc::new(MockCache::default());
        let caching = CachingBugTracker::with_default_policy(
            tracker.clone(),
            cache.clone(),
        );

        let query = TrackerQuery::Keywords("curl".into());
        let res1 = caching.search(&query).await.unwrap();
        assert_eq!(res1.len(), 1);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);

        // Second search hits cache
        let res2 = caching.search(&query).await.unwrap();
        assert_eq!(res2.len(), 1);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn caching_bug_tracker_does_not_cache_bugs_with_private_comments() {
        use b2p_domain::Comment;

        let mut bug = Bug::new(
            BugId::Bugzilla(99),
            "confidential",
            Status::new("NEW", Openness::Open),
        );
        bug.comments.push(Comment {
            number: 1,
            author: "dev@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: "secret internal note".into(),
            private: true,
            replies_to: None,
        });

        let tracker = Arc::new(MockTracker::new(bug.clone()));
        let cache = Arc::new(MockCache::default());
        let policy = CachePolicy {
            persist_bugs: true,
            persist_private_bugs: false,
            ..Default::default()
        };
        let caching =
            CachingBugTracker::new(tracker.clone(), cache.clone(), policy);

        let res = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);

        // persist_private_bugs is false, so bug was not cached.
        let key = bug.id.to_string();
        let cached = cache.get(CacheKind::Bug, &key).await.unwrap();
        assert!(cached.is_none());

        // Second call still calls tracker
        let res2 = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res2.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn caching_bug_tracker_caches_private_bugs_when_configured() {
        use b2p_domain::Comment;

        let mut bug = Bug::new(
            BugId::Bugzilla(100),
            "confidential",
            Status::new("NEW", Openness::Open),
        );
        bug.comments.push(Comment {
            number: 1,
            author: "dev@example.com".into(),
            date: Timestamp::UNIX_EPOCH,
            text: "secret internal note".into(),
            private: true,
            replies_to: None,
        });

        let tracker = Arc::new(MockTracker::new(bug.clone()));
        let cache = Arc::new(MockCache::default());
        let policy = CachePolicy {
            persist_bugs: true,
            persist_private_bugs: true,
            ..Default::default()
        };
        let caching =
            CachingBugTracker::new(tracker.clone(), cache.clone(), policy);

        let res = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);

        // Now cached because persist_private_bugs is true
        let key = bug.id.to_string();
        let cached = cache.get(CacheKind::Bug, &key).await.unwrap();
        assert!(cached.is_some());

        // Second call hits cache
        let res2 = caching.get_bug(&bug.id).await.unwrap();
        assert_eq!(res2.id, bug.id);
        assert_eq!(*tracker.calls.lock().unwrap(), 1);
    }
}

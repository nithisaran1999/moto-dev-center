//! API-side project snapshot cache, freshness reporting, and refresh loop.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    CollectorConnectivity, ProjectDiscoverySnapshot, ProjectsStatusResponse, SnapshotFreshness,
};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::collector::CollectorClient;

#[derive(Debug, Default)]
struct ProjectCacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<ProjectDiscoverySnapshot>,
}

/// Shared in-memory cache of the latest collector project snapshot.
#[derive(Debug, Clone)]
pub struct ProjectCache {
    inner: Arc<RwLock<ProjectCacheState>>,
    stale_after: Duration,
}

impl ProjectCache {
    /// Create an empty project cache with the configured stale threshold.
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(ProjectCacheState::default())),
            stale_after,
        }
    }

    /// Return the configured stale threshold.
    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Build the current projects status using the current system time.
    pub async fn status(&self) -> ProjectsStatusResponse {
        self.status_at(SystemTime::now()).await
    }

    /// Build a projects status using an explicit time, for deterministic tests.
    pub async fn status_at(&self, now: SystemTime) -> ProjectsStatusResponse {
        let state = self.inner.read().await;
        let (freshness, snapshot_age_seconds) = match (&state.snapshot, state.last_success_at) {
            (Some(_), Some(last_success)) => {
                let age = now.duration_since(last_success).unwrap_or(Duration::ZERO);
                let freshness = if age <= self.stale_after {
                    SnapshotFreshness::Fresh
                } else {
                    SnapshotFreshness::Stale
                };
                (freshness, Some(age.as_secs()))
            }
            _ => (SnapshotFreshness::Unavailable, None),
        };

        ProjectsStatusResponse {
            collector: CollectorConnectivity {
                connected: state.connected,
                last_attempt_unix_ms: state.last_attempt_at.and_then(unix_ms),
                last_success_unix_ms: state.last_success_at.and_then(unix_ms),
                last_error: state.last_error.clone(),
            },
            freshness,
            snapshot_age_seconds,
            snapshot: state.snapshot.clone(),
        }
    }

    /// Record a successful project refresh using the current system time.
    pub async fn record_success(&self, snapshot: ProjectDiscoverySnapshot) {
        self.record_success_at(snapshot, SystemTime::now()).await;
    }

    /// Record a successful project refresh at an explicit receive time.
    pub async fn record_success_at(&self, snapshot: ProjectDiscoverySnapshot, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
    }

    /// Record a failed project refresh using the current system time.
    pub async fn record_failure(&self, error: impl Into<String>) {
        self.record_failure_at(error, SystemTime::now()).await;
    }

    /// Record a failed project refresh at an explicit attempt time.
    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }
}

/// Perform one project refresh attempt and update the cache and logs.
pub async fn refresh_projects_once(client: &CollectorClient, cache: &ProjectCache) {
    let result = client.fetch_projects().await;
    let now = SystemTime::now();
    match result {
        Ok(snapshot) => {
            tracing::info!(
                environment = ?snapshot.environment,
                projects = snapshot.projects.len(),
                truncated = snapshot.truncated,
                "collector project snapshot refreshed"
            );
            cache.record_success_at(snapshot, now).await;
        }
        Err(error) => {
            let message = error.to_string();
            tracing::warn!(error = %message, "collector project refresh failed");
            cache.record_failure_at(message, now).await;
        }
    }
}

/// Spawn a background project refresh loop that refreshes immediately and then sleeps.
pub fn spawn_project_refresh_task(
    client: CollectorClient,
    cache: ProjectCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_projects_once(&client, &cache).await;
            tokio::time::sleep(interval).await;
        }
    })
}

fn unix_ms(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::{
        CollectionEnvironment, DiscoveredProject, RemoteInfo, RemoteProvider, WorkingTreeStatus,
    };

    fn snapshot() -> ProjectDiscoverySnapshot {
        ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            projects: vec![DiscoveredProject {
                name: "sample".to_owned(),
                path: "/tmp/sample".to_owned(),
                branch: Some("main".to_owned()),
                detached_head: false,
                head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                working_tree: WorkingTreeStatus {
                    clean: true,
                    staged: 0,
                    unstaged: 0,
                    untracked: 0,
                    conflicted: 0,
                    has_conflicts: false,
                },
                remote: RemoteInfo {
                    provider: RemoteProvider::Github,
                    sanitized_url: Some("github.com/example/sample".to_owned()),
                },
                worktrees: Vec::new(),
            }],
            truncated: false,
        }
    }

    fn time_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[tokio::test]
    async fn empty_cache_reports_unavailable() {
        let cache = ProjectCache::new(Duration::from_secs(30));
        let status = cache.status_at(time_at(100)).await;
        assert!(!status.collector.connected);
        assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
        assert_eq!(status.snapshot_age_seconds, None);
        assert_eq!(status.snapshot, None);
        assert_eq!(status.collector.last_attempt_unix_ms, None);
        assert_eq!(status.collector.last_error, None);
    }

    #[tokio::test]
    async fn successful_refresh_is_fresh_at_threshold_boundary() {
        let cache = ProjectCache::new(Duration::from_secs(30));
        cache.record_success_at(snapshot(), time_at(1_000)).await;

        let fresh = cache.status_at(time_at(1_030)).await;
        assert!(fresh.collector.connected);
        assert_eq!(fresh.freshness, SnapshotFreshness::Fresh);
        assert_eq!(fresh.snapshot_age_seconds, Some(30));
        assert_eq!(
            fresh.snapshot.as_ref().map(|value| value.projects.len()),
            Some(1)
        );

        let stale = cache
            .status_at(time_at(1_000) + Duration::from_secs(30) + Duration::from_millis(1))
            .await;
        assert_eq!(stale.freshness, SnapshotFreshness::Stale);
        assert_eq!(stale.snapshot_age_seconds, Some(30));
        assert!(stale.snapshot.is_some());
    }

    #[tokio::test]
    async fn failure_retains_last_snapshot_and_records_error() {
        let cache = ProjectCache::new(Duration::from_secs(30));
        cache.record_success_at(snapshot(), time_at(1_000)).await;
        cache
            .record_failure_at("unsupported method", time_at(1_010))
            .await;

        let status = cache.status_at(time_at(1_020)).await;
        assert!(!status.collector.connected);
        assert_eq!(
            status.collector.last_error.as_deref(),
            Some("unsupported method")
        );
        assert_eq!(status.collector.last_success_unix_ms, Some(1_000_000));
        assert_eq!(status.collector.last_attempt_unix_ms, Some(1_010_000));
        assert_eq!(status.freshness, SnapshotFreshness::Fresh);
        assert_eq!(status.snapshot_age_seconds, Some(20));
        assert!(status.snapshot.is_some());
    }

    #[tokio::test]
    async fn disconnected_snapshot_becomes_stale_after_threshold() {
        let cache = ProjectCache::new(Duration::from_secs(5));
        cache.record_success_at(snapshot(), time_at(100)).await;
        cache.record_failure_at("disconnected", time_at(101)).await;

        let status = cache.status_at(time_at(106)).await;
        assert!(!status.collector.connected);
        assert_eq!(status.freshness, SnapshotFreshness::Stale);
        assert_eq!(status.snapshot_age_seconds, Some(6));
        assert!(status.snapshot.is_some());
    }
}

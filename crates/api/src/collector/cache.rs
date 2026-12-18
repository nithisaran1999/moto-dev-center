//! In-memory collector snapshot cache and freshness calculation.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    CollectorConnectivity, CollectorStatusResponse, HostSnapshot, SnapshotFreshness,
};
use tokio::sync::RwLock;

#[derive(Debug, Default)]
struct CacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<HostSnapshot>,
}

/// Shared in-memory cache of the latest collector snapshot.
#[derive(Debug, Clone)]
pub struct CollectorCache {
    inner: Arc<RwLock<CacheState>>,
    stale_after: Duration,
}

impl CollectorCache {
    /// Create an empty cache with the configured stale threshold.
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(CacheState::default())),
            stale_after,
        }
    }

    /// Return the configured stale threshold.
    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Build the current status response using the current system time.
    pub async fn status(&self) -> CollectorStatusResponse {
        self.status_at(SystemTime::now()).await
    }

    /// Build a status response using an explicit time, for deterministic tests.
    pub async fn status_at(&self, now: SystemTime) -> CollectorStatusResponse {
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

        CollectorStatusResponse {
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

    /// Record a successful refresh using the current system time.
    pub async fn record_success(&self, snapshot: HostSnapshot) {
        self.record_success_at(snapshot, SystemTime::now()).await;
    }

    /// Record a successful refresh at an explicit receive time.
    pub async fn record_success_at(&self, snapshot: HostSnapshot, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
    }

    /// Record a failed refresh using the current system time.
    pub async fn record_failure(&self, error: impl Into<String>) {
        self.record_failure_at(error, SystemTime::now()).await;
    }

    /// Record a failed refresh at an explicit attempt time.
    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }
}

fn unix_ms(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::CollectionEnvironment;

    fn snapshot() -> HostSnapshot {
        HostSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            hostname: "container-test".to_owned(),
            os_name: "Test Linux".to_owned(),
            os_version: Some("1".to_owned()),
            uptime_seconds: 100,
        }
    }

    fn time_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[tokio::test]
    async fn empty_cache_reports_unavailable() {
        let cache = CollectorCache::new(Duration::from_secs(30));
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
        let cache = CollectorCache::new(Duration::from_secs(30));
        cache.record_success_at(snapshot(), time_at(1_000)).await;

        let fresh = cache.status_at(time_at(1_030)).await;
        assert!(fresh.collector.connected);
        assert_eq!(fresh.freshness, SnapshotFreshness::Fresh);
        assert_eq!(fresh.snapshot_age_seconds, Some(30));
        assert_eq!(
            fresh.snapshot.as_ref().map(|value| value.hostname.as_str()),
            Some("container-test")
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
        let cache = CollectorCache::new(Duration::from_secs(30));
        cache.record_success_at(snapshot(), time_at(1_000)).await;
        cache
            .record_failure_at("collector connection refused", time_at(1_010))
            .await;

        let status = cache.status_at(time_at(1_020)).await;
        assert!(!status.collector.connected);
        assert_eq!(
            status.collector.last_error.as_deref(),
            Some("collector connection refused")
        );
        assert_eq!(status.collector.last_success_unix_ms, Some(1_000_000));
        assert_eq!(status.collector.last_attempt_unix_ms, Some(1_010_000));
        assert_eq!(status.freshness, SnapshotFreshness::Fresh);
        assert_eq!(status.snapshot_age_seconds, Some(20));
        assert!(status.snapshot.is_some());
    }

    #[tokio::test]
    async fn disconnected_snapshot_becomes_stale_after_threshold() {
        let cache = CollectorCache::new(Duration::from_secs(5));
        cache.record_success_at(snapshot(), time_at(100)).await;
        cache.record_failure_at("disconnected", time_at(101)).await;

        let status = cache.status_at(time_at(106)).await;
        assert!(!status.collector.connected);
        assert_eq!(status.freshness, SnapshotFreshness::Stale);
        assert_eq!(status.snapshot_age_seconds, Some(6));
        assert!(status.snapshot.is_some());
    }
}

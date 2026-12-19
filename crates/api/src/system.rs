//! API-side system snapshot cache, freshness reporting, and refresh loop.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    CollectorConnectivity, SnapshotFreshness, SystemSnapshot, SystemStatusResponse,
};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::collector::CollectorClient;

#[derive(Debug, Default)]
struct SystemCacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<SystemSnapshot>,
}

/// Shared in-memory cache of the latest collector system snapshot.
#[derive(Debug, Clone)]
pub struct SystemCache {
    inner: Arc<RwLock<SystemCacheState>>,
    stale_after: Duration,
}

impl SystemCache {
    /// Create an empty system cache with the configured stale threshold.
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(SystemCacheState::default())),
            stale_after,
        }
    }

    /// Return the configured stale threshold.
    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Build current system status using the current system time.
    pub async fn status(&self) -> SystemStatusResponse {
        self.status_at(SystemTime::now()).await
    }

    /// Build system status at an explicit time for deterministic tests.
    pub async fn status_at(&self, now: SystemTime) -> SystemStatusResponse {
        let state = self.inner.read().await;
        let (freshness, snapshot_age_seconds) = match (&state.snapshot, state.last_success_at) {
            (Some(_), Some(last_success)) => {
                let age = now.duration_since(last_success).unwrap_or(Duration::ZERO);
                (
                    if age <= self.stale_after {
                        SnapshotFreshness::Fresh
                    } else {
                        SnapshotFreshness::Stale
                    },
                    Some(age.as_secs()),
                )
            }
            _ => (SnapshotFreshness::Unavailable, None),
        };
        SystemStatusResponse {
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

    /// Record a successful system refresh.
    pub async fn record_success(&self, snapshot: SystemSnapshot) {
        self.record_success_at(snapshot, SystemTime::now()).await;
    }

    /// Record a successful system refresh at an explicit receive time.
    pub async fn record_success_at(&self, snapshot: SystemSnapshot, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
    }

    /// Record a failed system refresh.
    pub async fn record_failure(&self, error: impl Into<String>) {
        self.record_failure_at(error, SystemTime::now()).await;
    }

    /// Record a failed system refresh at an explicit attempt time.
    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }
}

/// Perform one system refresh and update cache and logs.
pub async fn refresh_system_once(client: &CollectorClient, cache: &SystemCache) {
    let result = client.fetch_system().await;
    let now = SystemTime::now();
    match result {
        Ok(snapshot) => {
            tracing::info!(
                environment = ?snapshot.host.environment,
                mounts = snapshot.mounts.len(),
                truncated = snapshot.truncated,
                "collector system snapshot refreshed"
            );
            cache.record_success_at(snapshot, now).await;
        }
        Err(error) => {
            let message = error.to_string();
            tracing::warn!(error = %message, "collector system refresh failed");
            cache.record_failure_at(message, now).await;
        }
    }
}

/// Spawn an independent system refresh loop.
pub fn spawn_system_refresh_task(
    client: CollectorClient,
    cache: SystemCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_system_once(&client, &cache).await;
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
        CollectionEnvironment, CpuMetrics, HostSnapshot, LoadAverages, MemoryUsage, MetricStatus,
        MetricValue, SwapUsage,
    };

    fn snapshot() -> SystemSnapshot {
        SystemSnapshot {
            host: HostSnapshot {
                collected_at_unix_ms: 1_700_000_000_000,
                environment: CollectionEnvironment::Container,
                hostname: "container-test".to_owned(),
                os_name: "Test Linux".to_owned(),
                os_version: None,
                uptime_seconds: 42,
            },
            sample_started_at_unix_ms: 1_699_999_999_900,
            sample_completed_at_unix_ms: 1_700_000_000_000,
            cpu: CpuMetrics {
                model: None,
                logical_cores: MetricValue::available(2),
                usage_percent: MetricValue::available(10.0),
                load_averages: MetricValue::available(LoadAverages {
                    one: 0.0,
                    five: 0.0,
                    fifteen: 0.0,
                }),
            },
            memory: MetricValue::available(MemoryUsage {
                total_bytes: 100,
                available_bytes: 25,
                used_bytes: 75,
                used_percent: 75.0,
            }),
            swap: MetricValue::available(SwapUsage {
                total_bytes: 0,
                free_bytes: 0,
                used_bytes: 0,
                used_percent: MetricValue::unavailable(MetricStatus::NotApplicable, "no swap"),
            }),
            temperature_celsius: MetricValue::unavailable(MetricStatus::Unsupported, "unsupported"),
            mounts: Vec::new(),
            truncated: false,
        }
    }

    fn time_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[tokio::test]
    async fn cache_reports_fresh_stale_unavailable_and_cached_failures() {
        let cache = SystemCache::new(Duration::from_secs(30));
        let empty = cache.status_at(time_at(100)).await;
        assert_eq!(empty.freshness, SnapshotFreshness::Unavailable);
        assert!(empty.snapshot.is_none());

        cache.record_success_at(snapshot(), time_at(1_000)).await;
        let fresh = cache.status_at(time_at(1_030)).await;
        assert!(fresh.collector.connected);
        assert_eq!(fresh.freshness, SnapshotFreshness::Fresh);
        assert_eq!(fresh.snapshot_age_seconds, Some(30));
        assert_eq!(
            fresh
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.sample_completed_at_unix_ms),
            Some(1_700_000_000_000)
        );

        cache
            .record_failure_at("collector disconnected", time_at(1_005))
            .await;
        let retained = cache.status_at(time_at(1_006)).await;
        assert!(!retained.collector.connected);
        assert_eq!(retained.freshness, SnapshotFreshness::Fresh);
        assert!(retained.snapshot.is_some());

        let stale = cache
            .status_at(time_at(1_031) + Duration::from_millis(1))
            .await;
        assert_eq!(stale.freshness, SnapshotFreshness::Stale);
        assert!(stale.snapshot.is_some());
    }
}

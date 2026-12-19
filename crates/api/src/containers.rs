//! API-side container snapshot cache, freshness reporting, and refresh loop.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    CollectorConnectivity, ContainerSnapshot, ContainersStatusResponse, DockerMetadataStatus,
    SnapshotFreshness,
};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::collector::CollectorClient;

#[derive(Debug, Default)]
struct ContainerCacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<ContainerSnapshot>,
    docker_metadata: Option<DockerMetadataStatus>,
}

/// Shared in-memory cache of the latest collector container snapshot.
#[derive(Debug, Clone)]
pub struct ContainerCache {
    inner: Arc<RwLock<ContainerCacheState>>,
    stale_after: Duration,
}

impl ContainerCache {
    /// Create an empty container cache with the configured stale threshold.
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(ContainerCacheState::default())),
            stale_after,
        }
    }

    /// Return the configured stale threshold.
    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Build current containers status using the current system time.
    pub async fn status(&self) -> ContainersStatusResponse {
        self.status_at(SystemTime::now()).await
    }

    /// Build containers status at an explicit time for deterministic tests.
    pub async fn status_at(&self, now: SystemTime) -> ContainersStatusResponse {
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
        ContainersStatusResponse {
            collector: CollectorConnectivity {
                connected: state.connected,
                last_attempt_unix_ms: state.last_attempt_at.and_then(unix_ms),
                last_success_unix_ms: state.last_success_at.and_then(unix_ms),
                last_error: state.last_error.clone(),
            },
            freshness,
            snapshot_age_seconds,
            snapshot: state.snapshot.clone(),
            docker_metadata: state.docker_metadata.clone(),
        }
    }

    /// Record a successful collector refresh, including Docker degraded states.
    pub async fn record_success(&self, snapshot: ContainerSnapshot) {
        self.record_success_with_metadata_at(snapshot, None, SystemTime::now())
            .await;
    }

    /// Record a successful collector refresh at an explicit receive time.
    pub async fn record_success_at(&self, snapshot: ContainerSnapshot, now: SystemTime) {
        self.record_success_with_metadata_at(snapshot, None, now)
            .await;
    }

    /// Record a successful collector refresh with additive Docker metadata status.
    pub async fn record_success_with_metadata_at(
        &self,
        snapshot: ContainerSnapshot,
        docker_metadata: Option<DockerMetadataStatus>,
        now: SystemTime,
    ) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
        state.docker_metadata = docker_metadata;
    }

    /// Record a failed container protocol refresh.
    pub async fn record_failure(&self, error: impl Into<String>) {
        self.record_failure_at(error, SystemTime::now()).await;
    }

    /// Record a failed container protocol refresh at an explicit attempt time.
    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }
}

/// Perform one container refresh and update cache and logs.
pub async fn refresh_containers_once(client: &CollectorClient, cache: &ContainerCache) {
    let result = client.fetch_containers_with_status().await;
    let now = SystemTime::now();
    match result {
        Ok(response) => {
            let Some(snapshot) = response.snapshot else {
                let message = "collector response omitted container snapshot".to_owned();
                tracing::warn!(error = %message, "collector container refresh failed");
                cache.record_failure_at(message, now).await;
                return;
            };
            tracing::info!(
                environment = ?snapshot.environment,
                docker = ?snapshot.docker.status,
                containers = snapshot.containers.len(),
                running = ?snapshot.running_count,
                stopped = ?snapshot.stopped_count,
                truncated = snapshot.truncated,
                metadata = ?response.docker_metadata.as_ref().map(|value| value.freshness),
                "collector container snapshot refreshed"
            );
            cache
                .record_success_with_metadata_at(snapshot, response.docker_metadata, now)
                .await;
        }
        Err(error) => {
            let message = error.to_string();
            tracing::warn!(error = %message, "collector container refresh failed");
            cache.record_failure_at(message, now).await;
        }
    }
}

/// Spawn an independent container refresh loop.
pub fn spawn_container_refresh_task(
    client: CollectorClient,
    cache: ContainerCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_containers_once(&client, &cache).await;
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
    use moto_dev_center_core::{CollectionEnvironment, DockerAvailability, DockerStatus};

    fn snapshot(status: DockerStatus) -> ContainerSnapshot {
        ContainerSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Host,
            docker: DockerAvailability {
                status,
                reason: Some("fixture state".to_owned()),
            },
            containers: Vec::new(),
            running_count: None,
            stopped_count: None,
            truncated: false,
        }
    }

    fn time_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[tokio::test]
    async fn docker_states_are_successful_and_protocol_failures_retain_cache() {
        let cache = ContainerCache::new(Duration::from_secs(30));
        assert_eq!(
            cache.status_at(time_at(100)).await.freshness,
            SnapshotFreshness::Unavailable
        );
        for status in [
            DockerStatus::Disabled,
            DockerStatus::Unsupported,
            DockerStatus::Unavailable,
        ] {
            cache
                .record_success_at(snapshot(status), time_at(1_000))
                .await;
            let response = cache.status_at(time_at(1_001)).await;
            assert!(response.collector.connected);
            assert_eq!(response.freshness, SnapshotFreshness::Fresh);
            assert_eq!(response.snapshot.unwrap().docker.status, status);
        }
        cache
            .record_failure_at("collector disconnected", time_at(1_002))
            .await;
        let retained = cache.status_at(time_at(1_003)).await;
        assert!(!retained.collector.connected);
        assert_eq!(
            retained.snapshot.unwrap().docker.status,
            DockerStatus::Unavailable
        );
        let stale = cache.status_at(time_at(1_031)).await;
        assert_eq!(stale.freshness, SnapshotFreshness::Stale);
        assert!(stale.snapshot.is_some());
    }
}

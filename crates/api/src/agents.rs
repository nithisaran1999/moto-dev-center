//! API-side agent snapshot cache, freshness reporting, and refresh loop.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    AgentMonitoringSnapshot, AgentsStatusResponse, CollectorConnectivity, SnapshotFreshness,
    WorkspaceMetadataStatus,
};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::collector::CollectorClient;

#[derive(Debug, Default)]
struct AgentCacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<AgentMonitoringSnapshot>,
    workspace_metadata: Option<WorkspaceMetadataStatus>,
}

/// Shared in-memory cache of the latest collector agent snapshot.
#[derive(Debug, Clone)]
pub struct AgentCache {
    inner: Arc<RwLock<AgentCacheState>>,
    stale_after: Duration,
}

impl AgentCache {
    /// Create an empty agent cache with the configured stale threshold.
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(AgentCacheState::default())),
            stale_after,
        }
    }

    /// Return the configured stale threshold.
    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    /// Build the current agents status using the current system time.
    pub async fn status(&self) -> AgentsStatusResponse {
        self.status_at(SystemTime::now()).await
    }

    /// Build an agents status using an explicit time, for deterministic tests.
    pub async fn status_at(&self, now: SystemTime) -> AgentsStatusResponse {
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

        AgentsStatusResponse {
            collector: CollectorConnectivity {
                connected: state.connected,
                last_attempt_unix_ms: state.last_attempt_at.and_then(unix_ms),
                last_success_unix_ms: state.last_success_at.and_then(unix_ms),
                last_error: state.last_error.clone(),
            },
            freshness,
            snapshot_age_seconds,
            snapshot: state.snapshot.clone(),
            workspace_metadata: state.workspace_metadata.clone(),
        }
    }

    /// Record a successful agent refresh using the current system time.
    pub async fn record_success(&self, snapshot: AgentMonitoringSnapshot) {
        self.record_success_at(snapshot, SystemTime::now()).await;
    }

    /// Record a successful agent refresh at an explicit receive time.
    pub async fn record_success_at(&self, snapshot: AgentMonitoringSnapshot, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
        state.workspace_metadata = None;
    }

    /// Record a successful refresh with additive workspace publisher status.
    pub async fn record_success_with_status_at(
        &self,
        snapshot: AgentMonitoringSnapshot,
        workspace_metadata: Option<WorkspaceMetadataStatus>,
        now: SystemTime,
    ) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = Some(snapshot);
        state.workspace_metadata = workspace_metadata;
    }

    /// Record a connected collector reporting workspace metadata unavailable.
    pub async fn record_metadata_unavailable_at(
        &self,
        workspace_metadata: WorkspaceMetadataStatus,
        now: SystemTime,
    ) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_error = None;
        state.workspace_metadata = Some(workspace_metadata);
    }

    /// Record a failed agent refresh using the current system time.
    pub async fn record_failure(&self, error: impl Into<String>) {
        self.record_failure_at(error, SystemTime::now()).await;
    }

    /// Record a failed agent refresh at an explicit attempt time.
    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }
}

/// Perform one agent refresh attempt and update the cache and logs.
pub async fn refresh_agents_once(client: &CollectorClient, cache: &AgentCache) {
    let result = client.fetch_agents_with_status().await;
    let now = SystemTime::now();
    match result {
        Ok(domain) => {
            let Some(snapshot) = domain.snapshot else {
                if let Some(workspace_metadata) = domain.workspace_metadata {
                    cache
                        .record_metadata_unavailable_at(workspace_metadata, now)
                        .await;
                    return;
                }
                cache
                    .record_failure_at("workspace metadata unavailable", now)
                    .await;
                return;
            };
            let pi_status = snapshot
                .integrations
                .first()
                .map(|integration| integration.status);
            tracing::info!(
                environment = ?snapshot.environment,
                agents = snapshot.agents.len(),
                integrations = snapshot.integrations.len(),
                pi_bridge = ?pi_status,
                truncated = snapshot.truncated,
                "collector agent snapshot refreshed"
            );
            cache
                .record_success_with_status_at(snapshot, domain.workspace_metadata, now)
                .await;
        }
        Err(error) => {
            let message = error.to_string();
            tracing::warn!(error = %message, "collector agent refresh failed");
            cache.record_failure_at(message, now).await;
        }
    }
}

/// Spawn a background agent refresh loop that refreshes immediately and then sleeps.
pub fn spawn_agent_refresh_task(
    client: CollectorClient,
    cache: AgentCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_agents_once(&client, &cache).await;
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
        AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentRecord, AgentState,
        AgentWorkspaceAssociation, AgentWorkspaceMatch, CollectionEnvironment,
    };

    fn snapshot() -> AgentMonitoringSnapshot {
        AgentMonitoringSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            stale_after_seconds: 30,
            retention_seconds: 3600,
            integrations: vec![
                AgentIntegration {
                    kind: AgentIntegrationKind::PiProjectStatusBridge,
                    status: AgentIntegrationStatus::Active,
                },
                AgentIntegration {
                    kind: AgentIntegrationKind::WorkmuxNativeStatus,
                    status: AgentIntegrationStatus::Unsupported,
                },
            ],
            agents: vec![AgentRecord {
                agent_type: "pi".to_owned(),
                session_id: "session-1".to_owned(),
                reported_state: AgentState::Idle,
                state: AgentState::Idle,
                status_updated_at_unix_ms: 1_700_000_000_000,
                heartbeat_unix_ms: 1_700_000_000_000,
                workspace: AgentWorkspaceAssociation {
                    workspace_path: "/tmp/sample".to_owned(),
                    match_kind: AgentWorkspaceMatch::Project,
                    project_name: Some("sample".to_owned()),
                    project_path: Some("/tmp/sample".to_owned()),
                    worktree_path: None,
                    branch: Some("main".to_owned()),
                },
            }],
            truncated: false,
        }
    }

    fn time_at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[tokio::test]
    async fn empty_cache_reports_unavailable() {
        let cache = AgentCache::new(Duration::from_secs(30));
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
        let cache = AgentCache::new(Duration::from_secs(30));
        cache.record_success_at(snapshot(), time_at(1_000)).await;

        let fresh = cache.status_at(time_at(1_030)).await;
        assert!(fresh.collector.connected);
        assert_eq!(fresh.freshness, SnapshotFreshness::Fresh);
        assert_eq!(fresh.snapshot_age_seconds, Some(30));
        assert_eq!(
            fresh.snapshot.as_ref().map(|value| value.agents.len()),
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
        let cache = AgentCache::new(Duration::from_secs(30));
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
        let cache = AgentCache::new(Duration::from_secs(5));
        cache.record_success_at(snapshot(), time_at(100)).await;
        cache.record_failure_at("disconnected", time_at(101)).await;

        let status = cache.status_at(time_at(106)).await;
        assert!(!status.collector.connected);
        assert_eq!(status.freshness, SnapshotFreshness::Stale);
        assert_eq!(status.snapshot_age_seconds, Some(6));
        assert!(status.snapshot.is_some());
    }
}

#[cfg(test)]
mod additive_workspace_metadata_tests {
    use super::*;
    use moto_dev_center_core::{
        CollectionEnvironment, SnapshotFreshness, WorkspaceDomainName, WorkspaceDomainState,
        WorkspaceDomainStatus, WorkspaceMetadataSource, WorkspaceMetadataStatus,
    };
    use std::time::{Duration, UNIX_EPOCH};

    fn sample() -> AgentMonitoringSnapshot {
        AgentMonitoringSnapshot {
            collected_at_unix_ms: 1_000,
            environment: CollectionEnvironment::Host,
            stale_after_seconds: 30,
            retention_seconds: 3600,
            integrations: Vec::new(),
            agents: Vec::new(),
            truncated: false,
        }
    }

    fn status(freshness: SnapshotFreshness, error: Option<&str>) -> WorkspaceMetadataStatus {
        WorkspaceMetadataStatus {
            source: WorkspaceMetadataSource::Bridge,
            freshness,
            published_at_unix_ms: Some(1_000),
            snapshot_age_seconds: Some(1),
            sequence: Some(1),
            publisher_version: Some("0.1.0".to_owned()),
            partial: false,
            truncated: false,
            error: error.map(str::to_owned),
            domains: vec![WorkspaceDomainState {
                domain: WorkspaceDomainName::Projects,
                status: WorkspaceDomainStatus::Available,
                truncated: false,
                error: None,
            }],
        }
    }

    #[tokio::test]
    async fn preserves_additive_status_and_unavailable_without_replacing_snapshot() {
        let cache = AgentCache::new(Duration::from_secs(30));
        let now = UNIX_EPOCH + Duration::from_secs(1_000);
        let healthy = status(SnapshotFreshness::Fresh, None);
        cache
            .record_success_with_status_at(sample(), Some(healthy.clone()), now)
            .await;
        let response = cache.status_at(now).await;
        assert_eq!(response.workspace_metadata, Some(healthy));
        assert!(response.snapshot.is_some());

        let unavailable = status(
            SnapshotFreshness::Unavailable,
            Some("publisher unavailable"),
        );
        cache
            .record_metadata_unavailable_at(unavailable.clone(), now + Duration::from_secs(1))
            .await;
        let response = cache.status_at(now + Duration::from_secs(2)).await;
        assert!(response.collector.connected);
        assert!(response.snapshot.is_some());
        assert_eq!(response.workspace_metadata, Some(unavailable));
        let _: Option<AgentMonitoringSnapshot> = response.snapshot;
        let _: AgentsStatusResponse = response;
    }
}

//! Shared domain contracts and metadata for Moto Dev Center.
//!
//! This crate is the single source of truth for data shared between the API,
//! future collectors, and other workspace members.

use serde::{Deserialize, Serialize};

pub mod collector;
pub mod workspace;

pub use collector::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch, AgentsStatusResponse,
    CollectionEnvironment, CollectorConnectivity, CollectorStatusResponse, ContainerHealth,
    ContainerRecord, ContainerSnapshot, ContainerState, ContainerStatistics,
    ContainersStatusResponse, CpuMetrics, DiscoveredProject, DiskUsage, DockerAvailability,
    DockerStatus, HostSnapshot, LoadAverages, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, MemoryUsage,
    MetricStatus, MetricValue, MountMetrics, OpenSpecArtifactAvailability, OpenSpecChange,
    OpenSpecChangeState, OpenSpecSnapshot, OpenSpecStatusResponse, OpenSpecWorkspaceAssociation,
    OpenSpecWorkspaceKind, PROTOCOL_VERSION, ProjectDiscoverySnapshot, ProjectWorktree,
    ProjectsStatusResponse, ProtocolErrorCode, ProtocolMethod, ProtocolRequest, ProtocolResponse,
    ProtocolResult, RemoteInfo, RemoteProvider, SharedServiceKind, SnapshotFreshness, SwapUsage,
    SystemSnapshot, SystemStatusResponse, WorkingTreeStatus,
};
pub use workspace::{
    DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES, DEFAULT_WORKSPACE_METADATA_STALE_AFTER_SECS,
    DEFAULT_WORKSPACE_PUBLISH_INTERVAL_SECS, MAX_WORKSPACE_METADATA_MAX_FILE_BYTES,
    MAX_WORKSPACE_PUBLISH_INTERVAL_SECS, MIN_WORKSPACE_PUBLISH_INTERVAL_SECS,
    WORKSPACE_METADATA_SCHEMA_VERSION, WorkspaceDomainName, WorkspaceDomainSnapshot,
    WorkspaceDomainState, WorkspaceDomainStatus, WorkspaceMetadataDomains, WorkspaceMetadataFile,
    WorkspaceMetadataSource, WorkspaceMetadataStatus, sanitize_reason,
};

/// Canonical service name reported by the API.
pub const SERVICE_NAME: &str = "moto-dev-center";

/// Application version reported by the API.
pub const SERVICE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Response body for `GET /api/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    /// Current health status, `"ok"` when the service is serving requests.
    pub status: String,
    /// Service identifier.
    pub service: String,
}

impl HealthResponse {
    /// Build the healthy response payload.
    #[must_use]
    pub fn ok() -> Self {
        Self {
            status: "ok".to_owned(),
            service: SERVICE_NAME.to_owned(),
        }
    }
}

/// Response body for `GET /api/version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionResponse {
    /// Service identifier.
    pub name: String,
    /// Application version.
    pub version: String,
}

impl VersionResponse {
    /// Build the current version payload.
    #[must_use]
    pub fn current() -> Self {
        Self {
            name: SERVICE_NAME.to_owned(),
            version: SERVICE_VERSION.to_owned(),
        }
    }
}

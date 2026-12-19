//! Shared read-only workspace metadata collection for Moto Dev Center.
//!
//! Used by both the production collector and the workspace publisher so that
//! repository discovery, Git inspection, OpenSpec metadata parsing, and Pi
//! agent status validation have one implementation.

pub mod agents;
pub mod bridge;
pub mod discovery;
pub mod environment;
pub mod limits;
pub mod openspec;

/// Collection result with a whether sub-items were skipped/truncated indicator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionOutcome<T> {
    /// Collected snapshot.
    pub snapshot: T,
    /// Whether collection was partial or truncated.
    pub partial: bool,
}

/// Re-export shared configuration and collection entry points.
pub use agents::{
    AgentMonitoringConfig, AgentMonitoringError, collect_agents, collect_agents_at,
    collect_agents_outcome, collect_agents_outcome_at,
};
pub use bridge::{
    BridgeAccess, BridgeError, SNAPSHOT_FILE_NAME, build_workspace_status, read_validated_snapshot,
    validate_publisher_directory, write_snapshot_atomic,
};
pub use discovery::{
    DiscoveryError, ProjectDiscoveryConfig, classify_remote_url, collect_projects,
    collect_projects_outcome, collect_projects_outcome_at,
};
pub use environment::{detect_current_environment, detect_environment};
pub use limits::DiscoveryLimits;
pub use openspec::{
    OpenSpecCollectionConfig, OpenSpecCollectionError, collect_openspec, collect_openspec_at,
    collect_openspec_outcome, collect_openspec_outcome_at,
};

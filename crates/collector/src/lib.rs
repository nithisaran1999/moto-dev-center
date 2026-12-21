//! Read-only host collector for Moto Dev Center.
//!
//! The collector runs as its own process, reads a small fixed set of local
//! system files, and serves snapshots over a Unix domain socket using the
//! shared versioned JSON protocol from `moto-dev-center-core`.
//!
//! Safety boundaries for this crate:
//! - No arbitrary shell command execution or external process invocation.
//! - No Docker socket or host tmux socket access.
//! - No Workmux/tmux/Docker monitoring and no Pi transcript, prompt, credential,
//!   or model-output reads; agent monitoring reads only validated direct
//!   metadata files from an explicitly configured restricted bridge directory.

pub mod agents;
pub mod config;
pub mod discovery;
pub mod docker;
pub mod host;
pub mod logging;
pub mod openspec;
pub mod protocol;
pub mod server;
pub mod system;

pub use agents::{
    AgentMonitoringConfig, AgentMonitoringError, collect_agents, collect_agents_at,
    collect_agents_outcome, collect_agents_outcome_at,
};
pub use config::{
    Config, ConfigError, DiscoveryLimits, DockerConfig, SharedServiceMapping, SocketAccessConfig,
    SystemConfig, SystemSourcePaths, WorkspaceMetadataConfig,
};
pub use discovery::{
    DiscoveryError, IntegrationBranchOverride, ProjectDiscoveryConfig, classify_remote_url,
    collect_projects, collect_projects_outcome, collect_projects_outcome_at,
    parse_integration_branch_overrides,
};
pub use docker::{collect_containers, collect_containers_at};
pub use host::{
    CollectionError, collect_snapshot, detect_current_environment, detect_environment,
    parse_os_release, parse_uptime,
};
pub use logging::init_tracing;
pub use openspec::{
    OpenSpecCollectionConfig, OpenSpecCollectionError, collect_openspec, collect_openspec_at,
    collect_openspec_outcome, collect_openspec_outcome_at,
};
pub use server::{CollectorServer, ServerConfig, ServerError};
pub use system::collect_system;

/// Indicates that the read-only basic host collector is implemented.
pub const COLLECTION_IMPLEMENTED: bool = true;

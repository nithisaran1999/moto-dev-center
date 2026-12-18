//! Read-only host collector for Moto Dev Center.
//!
//! The collector runs as its own process, reads a small fixed set of local
//! system files, and serves snapshots over a Unix domain socket using the
//! shared versioned JSON protocol from `moto-dev-center-core`.
//!
//! Safety boundaries for this crate:
//! - No arbitrary shell command execution or external process invocation.
//! - No Docker socket or host tmux socket access.
//! - No Workmux, Docker, or Pi monitoring.

pub mod config;
pub mod discovery;
pub mod host;
pub mod logging;
pub mod protocol;
pub mod server;

pub use config::{Config, ConfigError, DiscoveryLimits};
pub use discovery::{
    DiscoveryError, ProjectDiscoveryConfig, classify_remote_url, collect_projects,
};
pub use host::{
    CollectionError, collect_snapshot, detect_current_environment, detect_environment,
    parse_os_release, parse_uptime,
};
pub use logging::init_tracing;
pub use server::{CollectorServer, ServerConfig, ServerError};

/// Indicates that the read-only basic host collector is implemented.
pub const COLLECTION_IMPLEMENTED: bool = true;

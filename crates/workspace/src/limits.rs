//! Shared collection bounds and defaults.

use std::time::Duration;

/// Default maximum directory traversal depth below each configured root.
pub const DEFAULT_DISCOVERY_MAX_DEPTH: usize = 4;
/// Default maximum number of visited filesystem entries per discovery run.
pub const DEFAULT_DISCOVERY_MAX_ENTRIES: usize = 2000;
/// Default maximum number of reported projects.
pub const DEFAULT_DISCOVERY_MAX_PROJECTS: usize = 100;
/// Default discovery time budget, kept below the default API request timeout.
pub const DEFAULT_DISCOVERY_TIMEOUT_MS: u64 = 750;
/// Default heartbeat age after which active agents become stale.
pub const DEFAULT_AGENT_STALE_AFTER_SECS: u64 = 30;
/// Default age after which agent records are omitted.
pub const DEFAULT_AGENT_RETENTION_SECS: u64 = 3600;
/// Default maximum number of agent metadata files processed per request.
pub const DEFAULT_AGENT_MAX_RECORDS: usize = 200;
/// Default maximum agent metadata file size in bytes.
pub const DEFAULT_AGENT_MAX_FILE_BYTES: usize = 4096;
/// Default agent collection time budget in milliseconds.
pub const DEFAULT_AGENT_TIMEOUT_MS: u64 = 250;
/// Default maximum number of OpenSpec changes processed per snapshot.
pub const DEFAULT_OPENSPEC_MAX_CHANGES: usize = 200;
/// Default maximum OpenSpec task file bytes read per change.
pub const DEFAULT_OPENSPEC_MAX_FILE_BYTES: usize = 32_768;
/// Default OpenSpec collection time budget in milliseconds.
pub const DEFAULT_OPENSPEC_TIMEOUT_MS: u64 = 750;

/// Bounded discovery limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryLimits {
    /// Maximum directory depth below each configured root.
    pub max_depth: usize,
    /// Maximum number of filesystem entries visited.
    pub max_entries: usize,
    /// Maximum number of projects reported.
    pub max_projects: usize,
    /// Total discovery time budget.
    pub timeout: Duration,
}

impl Default for DiscoveryLimits {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_DISCOVERY_MAX_DEPTH,
            max_entries: DEFAULT_DISCOVERY_MAX_ENTRIES,
            max_projects: DEFAULT_DISCOVERY_MAX_PROJECTS,
            timeout: Duration::from_millis(DEFAULT_DISCOVERY_TIMEOUT_MS),
        }
    }
}

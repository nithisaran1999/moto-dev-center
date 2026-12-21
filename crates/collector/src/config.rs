//! Environment-driven collector configuration.

use std::env;
use std::ffi::CString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use moto_dev_center_docker::SharedServiceMapping;

/// Environment variable controlling the Unix domain socket path.
pub const SOCKET_ENV: &str = "MOTO_COLLECTOR_SOCKET";
/// Default Unix domain socket path shared by the collector and API.
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moto-dev-center-collector.sock";
/// Environment variable configuring an optional restricted production socket group.
pub const SOCKET_GROUP_ENV: &str = "MOTO_COLLECTOR_SOCKET_GROUP";
/// Environment variable configuring an optional restricted production socket mode.
pub const SOCKET_MODE_ENV: &str = "MOTO_COLLECTOR_SOCKET_MODE";
/// Default development socket mode.
pub const DEFAULT_SOCKET_MODE: u32 = 0o600;
/// Only accepted production restricted group socket mode.
pub const PRODUCTION_SOCKET_MODE: u32 = 0o660;
/// Only accepted production restricted runtime directory mode.
pub const PRODUCTION_SOCKET_DIR_MODE: u32 = 0o750;
/// Environment variable listing explicitly configured project discovery roots.
pub const PROJECT_ROOTS_ENV: &str = "MOTO_PROJECT_ROOTS";
/// Environment variable listing additional self-hosted GitLab hosts.
pub const GITLAB_HOSTS_ENV: &str = "MOTO_GITLAB_HOSTS";
/// Environment variable listing explicit `<absolute-project-path>=<branch>` integration overrides.
pub const INTEGRATION_BRANCHES_ENV: &str = "MOTO_PROJECT_INTEGRATION_BRANCHES";
/// Environment variable overriding maximum discovery directory depth.
pub const DISCOVERY_MAX_DEPTH_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_DEPTH";
/// Environment variable overriding maximum visited discovery entries.
pub const DISCOVERY_MAX_ENTRIES_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_ENTRIES";
/// Environment variable overriding maximum discovered projects.
pub const DISCOVERY_MAX_PROJECTS_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_PROJECTS";
/// Environment variable overriding the total discovery time budget in milliseconds.
pub const DISCOVERY_TIMEOUT_MS_ENV: &str = "MOTO_PROJECT_DISCOVERY_TIMEOUT_MS";
/// Environment variable configuring the restricted agent status bridge directory.
pub const AGENT_STATUS_DIR_ENV: &str = "MOTO_AGENT_STATUS_DIR";
/// Environment variable configuring an optional restricted production bridge group.
pub const AGENT_STATUS_GROUP_ENV: &str = "MOTO_AGENT_STATUS_GROUP";
/// Environment variable configuring the agent heartbeat stale threshold in seconds.
pub const AGENT_STALE_AFTER_SECS_ENV: &str = "MOTO_AGENT_STALE_AFTER_SECS";
/// Environment variable configuring agent record retention in seconds.
pub const AGENT_RETENTION_SECS_ENV: &str = "MOTO_AGENT_RETENTION_SECS";
/// Environment variable overriding maximum processed agent records.
pub const AGENT_MAX_RECORDS_ENV: &str = "MOTO_AGENT_MAX_RECORDS";
/// Environment variable overriding maximum agent metadata file bytes.
pub const AGENT_MAX_FILE_BYTES_ENV: &str = "MOTO_AGENT_MAX_FILE_BYTES";
/// Environment variable overriding the agent collection time budget in milliseconds.
pub const AGENT_TIMEOUT_MS_ENV: &str = "MOTO_AGENT_TIMEOUT_MS";
/// Environment variable overriding maximum processed OpenSpec changes.
pub const OPENSPEC_MAX_CHANGES_ENV: &str = "MOTO_OPENSPEC_MAX_CHANGES";
/// Environment variable overriding maximum bytes read from an OpenSpec task file.
pub const OPENSPEC_MAX_FILE_BYTES_ENV: &str = "MOTO_OPENSPEC_MAX_FILE_BYTES";
/// Environment variable overriding the OpenSpec collection time budget in milliseconds.
pub const OPENSPEC_TIMEOUT_MS_ENV: &str = "MOTO_OPENSPEC_TIMEOUT_MS";
/// Environment variable listing absolute mount paths for disk usage.
pub const SYSTEM_MOUNTS_ENV: &str = "MOTO_SYSTEM_MOUNTS";
/// Environment variable overriding the CPU counter sampling interval.
pub const SYSTEM_SAMPLE_INTERVAL_MS_ENV: &str = "MOTO_SYSTEM_SAMPLE_INTERVAL_MS";
/// Environment variable explicitly enabling native-host Docker monitoring.
pub const DOCKER_ENABLED_ENV: &str = "MOTO_DOCKER_ENABLED";
/// Environment variable mapping exact container names to shared-service kinds.
pub const DOCKER_SHARED_SERVICES_ENV: &str = "MOTO_DOCKER_SHARED_SERVICES";
/// Environment variable overriding the total Docker collection deadline.
pub const DOCKER_TIMEOUT_MS_ENV: &str = "MOTO_DOCKER_TIMEOUT_MS";
/// Environment variable configuring the restricted Docker metadata bridge directory.
pub const DOCKER_METADATA_DIR_ENV: &str = "MOTO_DOCKER_METADATA_DIR";
/// Environment variable configuring the optional Docker metadata bridge group.
pub const DOCKER_METADATA_GROUP_ENV: &str = "MOTO_DOCKER_METADATA_GROUP";
/// Environment variable configuring the expected Docker publisher owner UID.
pub const DOCKER_METADATA_OWNER_UID_ENV: &str = "MOTO_DOCKER_METADATA_OWNER_UID";
/// Environment variable configuring Docker metadata snapshot stale threshold in seconds.
pub const DOCKER_METADATA_STALE_AFTER_SECS_ENV: &str = "MOTO_DOCKER_METADATA_STALE_AFTER_SECS";
/// Environment variable overriding maximum Docker metadata snapshot bytes.
pub const DOCKER_METADATA_MAX_FILE_BYTES_ENV: &str = "MOTO_DOCKER_METADATA_MAX_FILE_BYTES";
/// Environment variable configuring the restricted workspace metadata bridge directory.
pub const WORKSPACE_METADATA_DIR_ENV: &str = "MOTO_WORKSPACE_METADATA_DIR";
/// Environment variable configuring the optional workspace bridge group GID/name.
pub const WORKSPACE_METADATA_GROUP_ENV: &str = "MOTO_WORKSPACE_METADATA_GROUP";
/// Environment variable configuring the expected publisher owner UID in group mode.
pub const WORKSPACE_METADATA_OWNER_UID_ENV: &str = "MOTO_WORKSPACE_METADATA_OWNER_UID";
/// Environment variable configuring publisher snapshot stale threshold in seconds.
pub const WORKSPACE_METADATA_STALE_AFTER_SECS_ENV: &str =
    "MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS";
/// Environment variable overriding maximum publisher snapshot bytes.
pub const WORKSPACE_METADATA_MAX_FILE_BYTES_ENV: &str = "MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES";
/// Environment variable configuring the dedicated AI usage metadata bridge directory.
pub const AI_USAGE_METADATA_DIR_ENV: &str = "MOTO_AI_USAGE_METADATA_DIR";
/// Environment variable configuring the optional AI usage bridge group GID/name.
pub const AI_USAGE_METADATA_GROUP_ENV: &str = "MOTO_AI_USAGE_METADATA_GROUP";
/// Environment variable configuring the expected AI usage publisher owner UID.
pub const AI_USAGE_METADATA_OWNER_UID_ENV: &str = "MOTO_AI_USAGE_METADATA_OWNER_UID";
/// Environment variable configuring AI usage snapshot stale threshold in seconds.
pub const AI_USAGE_METADATA_STALE_AFTER_SECS_ENV: &str = "MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS";
/// Environment variable overriding maximum AI usage snapshot bytes.
pub const AI_USAGE_METADATA_MAX_FILE_BYTES_ENV: &str = "MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES";

/// Default CPU counter sampling interval in milliseconds.
pub const DEFAULT_SYSTEM_SAMPLE_INTERVAL_MS: u64 = 100;
/// Maximum CPU counter sampling interval, kept below the API request timeout.
pub const MAX_SYSTEM_SAMPLE_INTERVAL_MS: u64 = 750;
/// Default total Docker collection deadline in milliseconds.
pub const DEFAULT_DOCKER_TIMEOUT_MS: u64 = 750;
/// Maximum total Docker collection deadline in milliseconds.
pub const MAX_DOCKER_TIMEOUT_MS: u64 = 1500;
/// Fixed production Docker API socket; no environment override is supported.
pub const DOCKER_SOCKET_PATH: &str = "/var/run/docker.sock";

pub use moto_dev_center_workspace::discovery::{
    IntegrationBranchOverride, parse_integration_branch_overrides,
};
pub use moto_dev_center_workspace::limits::{
    DEFAULT_AGENT_MAX_FILE_BYTES, DEFAULT_AGENT_MAX_RECORDS, DEFAULT_AGENT_RETENTION_SECS,
    DEFAULT_AGENT_STALE_AFTER_SECS, DEFAULT_AGENT_TIMEOUT_MS, DEFAULT_DISCOVERY_MAX_DEPTH,
    DEFAULT_DISCOVERY_MAX_ENTRIES, DEFAULT_DISCOVERY_MAX_PROJECTS, DEFAULT_DISCOVERY_TIMEOUT_MS,
    DEFAULT_OPENSPEC_MAX_CHANGES, DEFAULT_OPENSPEC_MAX_FILE_BYTES, DEFAULT_OPENSPEC_TIMEOUT_MS,
    DiscoveryLimits,
};

/// Restricted Unix socket access configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketAccessConfig {
    /// Restricted group GID for production mode; `None` keeps user-only development mode.
    pub group_gid: Option<u32>,
    /// Socket permission mode; `0600` by default, `0660` only with an explicit group.
    pub mode: u32,
}

impl Default for SocketAccessConfig {
    fn default() -> Self {
        Self {
            group_gid: None,
            mode: DEFAULT_SOCKET_MODE,
        }
    }
}

impl SocketAccessConfig {
    /// Build socket access settings from optional raw group and mode values.
    pub fn from_values(group: Option<&str>, mode: Option<&str>) -> Result<Self, ConfigError> {
        let group_value = group.map(str::trim).filter(|value| !value.is_empty());
        let mode_value = mode.map(str::trim).filter(|value| !value.is_empty());

        let Some(group_value) = group_value else {
            if mode_value.is_some() {
                return Err(ConfigError::new(format!(
                    "{SOCKET_MODE_ENV} requires {SOCKET_GROUP_ENV} to be configured"
                )));
            }
            return Ok(Self::default());
        };

        let group_gid = resolve_group_gid_for_env(group_value, SOCKET_GROUP_ENV)?;
        let mode = match mode_value {
            None => PRODUCTION_SOCKET_MODE,
            Some(value) => parse_octal_mode(value)?,
        };
        if mode != PRODUCTION_SOCKET_MODE {
            return Err(ConfigError::new(format!(
                "{SOCKET_MODE_ENV} in production group mode must be 0660, got {mode:04o}"
            )));
        }
        Ok(Self {
            group_gid: Some(group_gid),
            mode,
        })
    }

    /// Return whether this configuration enables restricted production group access.
    #[must_use]
    pub fn is_production_group_mode(&self) -> bool {
        self.group_gid.is_some()
    }
}

/// Restricted publisher bridge configuration for workspace metadata reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMetadataConfig {
    /// Optional bridge directory; None keeps direct development mode.
    pub directory: Option<PathBuf>,
    /// Optional restricted bridge group GID/name.
    pub group_gid: Option<u32>,
    /// Expected publisher owner UID when group mode is configured.
    pub owner_uid: Option<u32>,
    /// Publisher snapshot stale threshold in seconds.
    pub stale_after: Duration,
    /// Maximum accepted snapshot file bytes.
    pub max_file_bytes: usize,
}

impl Default for WorkspaceMetadataConfig {
    fn default() -> Self {
        Self {
            directory: None,
            group_gid: None,
            owner_uid: None,
            stale_after: Duration::from_secs(
                moto_dev_center_core::DEFAULT_WORKSPACE_METADATA_STALE_AFTER_SECS,
            ),
            max_file_bytes: moto_dev_center_core::DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES,
        }
    }
}

impl WorkspaceMetadataConfig {
    /// Return whether bridge mode is configured.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.directory.is_some()
    }
}

/// Dedicated AI usage metadata bridge configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiUsageMetadataConfig {
    /// Optional dedicated bridge directory; None disables AI usage reads.
    pub directory: Option<PathBuf>,
    /// Optional restricted bridge group GID.
    pub group_gid: Option<u32>,
    /// Expected publisher owner UID in group mode.
    pub owner_uid: Option<u32>,
    /// Publisher snapshot stale threshold.
    pub stale_after: Duration,
    /// Maximum accepted snapshot bytes.
    pub max_file_bytes: usize,
}

impl Default for AiUsageMetadataConfig {
    fn default() -> Self {
        Self {
            directory: None,
            group_gid: None,
            owner_uid: None,
            stale_after: Duration::from_secs(30),
            max_file_bytes: moto_dev_center_core::DEFAULT_AI_USAGE_MAX_FILE_BYTES,
        }
    }
}

/// Collector process configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Unix domain socket path to listen on.
    pub socket_path: PathBuf,
    /// Optional production restricted socket access settings.
    pub socket_access: SocketAccessConfig,
    /// Explicitly configured project discovery roots.
    pub project_roots: Vec<PathBuf>,
    /// Additional self-hosted GitLab host identifiers, normalized lowercase.
    pub gitlab_hosts: Vec<String>,
    /// Explicit validated per-project integration branch overrides.
    pub integration_branches: Vec<IntegrationBranchOverride>,
    /// Bounds applied to project discovery.
    pub discovery_limits: DiscoveryLimits,
    /// Optional restricted agent status bridge directory.
    pub agent_status_dir: Option<PathBuf>,
    /// Optional restricted production bridge group GID.
    pub agent_status_group_gid: Option<u32>,
    /// Heartbeat age after which active agents become stale.
    pub agent_stale_after: Duration,
    /// Age after which agent records are omitted.
    pub agent_retention: Duration,
    /// Maximum processed agent metadata files per request.
    pub agent_max_records: usize,
    /// Maximum agent metadata file size in bytes.
    pub agent_max_file_bytes: usize,
    /// Agent collection time budget.
    pub agent_timeout: Duration,
    /// Maximum OpenSpec changes processed per snapshot.
    pub openspec_max_changes: usize,
    /// Maximum OpenSpec task file bytes read per change.
    pub openspec_max_file_bytes: usize,
    /// OpenSpec collection time budget.
    pub openspec_timeout: Duration,
    /// System resource collection settings.
    pub system: SystemConfig,
    /// Docker inventory collection settings.
    pub docker: DockerConfig,
    /// Workspace metadata bridge collection settings.
    pub workspace_metadata: WorkspaceMetadataConfig,
    /// Dedicated AI usage metadata bridge settings.
    pub ai_usage_metadata: AiUsageMetadataConfig,
}

/// Docker collection and bridge configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerConfig {
    /// Whether native-host direct Docker monitoring was explicitly enabled.
    pub enabled: bool,
    /// Exact shared-service mappings.
    pub shared_services: Vec<SharedServiceMapping>,
    /// Total collection deadline.
    pub timeout: Duration,
    /// Fixed production path or a directly injected mock path for tests.
    pub socket_path: PathBuf,
    /// Optional restricted Docker metadata bridge directory.
    pub bridge_directory: Option<PathBuf>,
    /// Optional restricted bridge group GID.
    pub bridge_group_gid: Option<u32>,
    /// Expected publisher owner UID in group mode.
    pub bridge_owner_uid: Option<u32>,
    /// Bridge snapshot stale threshold.
    pub bridge_stale_after: Duration,
    /// Maximum accepted bridge snapshot bytes.
    pub bridge_max_file_bytes: usize,
}

impl Default for DockerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shared_services: Vec::new(),
            timeout: Duration::from_millis(DEFAULT_DOCKER_TIMEOUT_MS),
            socket_path: PathBuf::from(DOCKER_SOCKET_PATH),
            bridge_directory: None,
            bridge_group_gid: None,
            bridge_owner_uid: None,
            bridge_stale_after: Duration::from_secs(
                moto_dev_center_core::DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS,
            ),
            bridge_max_file_bytes: moto_dev_center_core::DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES,
        }
    }
}

impl DockerConfig {
    /// Build Docker settings from optional environment values.
    pub fn from_values(
        enabled: Option<&str>,
        shared_services: Option<&str>,
        timeout_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        let enabled = match enabled.map(str::trim) {
            None | Some("") | Some("false") => false,
            Some("true") => true,
            Some(value) => {
                return Err(ConfigError::new(format!(
                    "{DOCKER_ENABLED_ENV} must be true or false, got {value:?}"
                )));
            }
        };
        let timeout_ms =
            parse_positive_u64(timeout_ms, DOCKER_TIMEOUT_MS_ENV, DEFAULT_DOCKER_TIMEOUT_MS)?;
        if timeout_ms > MAX_DOCKER_TIMEOUT_MS {
            return Err(ConfigError::new(format!(
                "{DOCKER_TIMEOUT_MS_ENV} must not exceed {MAX_DOCKER_TIMEOUT_MS}"
            )));
        }
        Ok(Self {
            enabled,
            shared_services: parse_shared_services(shared_services)?,
            timeout: Duration::from_millis(timeout_ms),
            ..Self::default()
        })
    }

    /// Return whether the Docker metadata bridge is configured.
    #[must_use]
    pub fn is_bridge_enabled(&self) -> bool {
        self.bridge_directory.is_some()
    }

    /// Convert collector settings to shared Docker collection settings.
    #[must_use]
    pub fn to_settings(&self) -> moto_dev_center_docker::DockerCollectSettings {
        moto_dev_center_docker::DockerCollectSettings {
            enabled: self.enabled,
            shared_services: self.shared_services.clone(),
            timeout: self.timeout,
            socket_path: self.socket_path.clone(),
        }
    }
}

/// Fixed local source paths, injectable for deterministic system tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemSourcePaths {
    /// Aggregate and per-CPU counters.
    pub cpu_stat: PathBuf,
    /// CPU model and logical processor metadata.
    pub cpu_info: PathBuf,
    /// System load averages.
    pub load_average: PathBuf,
    /// Memory and swap counters.
    pub memory: PathBuf,
    /// Thermal zone parent directory.
    pub thermal_root: PathBuf,
    /// Kernel hostname source.
    pub hostname: PathBuf,
    /// OS release metadata source.
    pub os_release: PathBuf,
    /// System uptime source.
    pub uptime: PathBuf,
}

impl Default for SystemSourcePaths {
    fn default() -> Self {
        Self {
            cpu_stat: PathBuf::from("/proc/stat"),
            cpu_info: PathBuf::from("/proc/cpuinfo"),
            load_average: PathBuf::from("/proc/loadavg"),
            memory: PathBuf::from("/proc/meminfo"),
            thermal_root: PathBuf::from("/sys/class/thermal"),
            hostname: PathBuf::from("/proc/sys/kernel/hostname"),
            os_release: PathBuf::from("/etc/os-release"),
            uptime: PathBuf::from("/proc/uptime"),
        }
    }
}

/// System resource collection configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemConfig {
    /// Absolute mount paths in deterministic configured order.
    pub mounts: Vec<PathBuf>,
    /// Delay between aggregate CPU counter samples.
    pub sample_interval: Duration,
    /// Fixed or test-injected local source paths.
    pub sources: SystemSourcePaths,
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            mounts: vec![PathBuf::from("/")],
            sample_interval: Duration::from_millis(DEFAULT_SYSTEM_SAMPLE_INTERVAL_MS),
            sources: SystemSourcePaths::default(),
        }
    }
}

impl SystemConfig {
    /// Build system settings from optional environment values.
    pub fn from_values(mounts: Option<&str>, sample_ms: Option<&str>) -> Result<Self, ConfigError> {
        let mounts = parse_system_mounts(mounts)?;
        let sample_ms = parse_positive_u64(
            sample_ms,
            SYSTEM_SAMPLE_INTERVAL_MS_ENV,
            DEFAULT_SYSTEM_SAMPLE_INTERVAL_MS,
        )?;
        if sample_ms > MAX_SYSTEM_SAMPLE_INTERVAL_MS {
            return Err(ConfigError::new(format!(
                "{SYSTEM_SAMPLE_INTERVAL_MS_ENV} must not exceed {MAX_SYSTEM_SAMPLE_INTERVAL_MS}"
            )));
        }
        Ok(Self {
            mounts,
            sample_interval: Duration::from_millis(sample_ms),
            sources: SystemSourcePaths::default(),
        })
    }
}

/// Error returned when collector configuration is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    message: String,
}

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Load configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        let socket = env::var(SOCKET_ENV).ok();
        let socket_group = env::var(SOCKET_GROUP_ENV).ok();
        let socket_mode = env::var(SOCKET_MODE_ENV).ok();
        let roots = env::var(PROJECT_ROOTS_ENV).ok();
        let gitlab_hosts = env::var(GITLAB_HOSTS_ENV).ok();
        let max_depth = env::var(DISCOVERY_MAX_DEPTH_ENV).ok();
        let max_entries = env::var(DISCOVERY_MAX_ENTRIES_ENV).ok();
        let max_projects = env::var(DISCOVERY_MAX_PROJECTS_ENV).ok();
        let timeout_ms = env::var(DISCOVERY_TIMEOUT_MS_ENV).ok();
        let workspace_metadata_dir = env::var(WORKSPACE_METADATA_DIR_ENV).ok();
        let workspace_metadata_group = env::var(WORKSPACE_METADATA_GROUP_ENV).ok();
        let workspace_metadata_owner_uid = env::var(WORKSPACE_METADATA_OWNER_UID_ENV).ok();
        let workspace_metadata_stale = env::var(WORKSPACE_METADATA_STALE_AFTER_SECS_ENV).ok();
        let workspace_metadata_max = env::var(WORKSPACE_METADATA_MAX_FILE_BYTES_ENV).ok();
        let agent_status_dir = env::var(AGENT_STATUS_DIR_ENV).ok();
        let agent_status_group = env::var(AGENT_STATUS_GROUP_ENV).ok();
        let agent_stale_after = env::var(AGENT_STALE_AFTER_SECS_ENV).ok();
        let agent_retention = env::var(AGENT_RETENTION_SECS_ENV).ok();
        let agent_max_records = env::var(AGENT_MAX_RECORDS_ENV).ok();
        let agent_max_file_bytes = env::var(AGENT_MAX_FILE_BYTES_ENV).ok();
        let agent_timeout_ms = env::var(AGENT_TIMEOUT_MS_ENV).ok();
        let openspec_max_changes = env::var(OPENSPEC_MAX_CHANGES_ENV).ok();
        let openspec_max_file_bytes = env::var(OPENSPEC_MAX_FILE_BYTES_ENV).ok();
        let openspec_timeout_ms = env::var(OPENSPEC_TIMEOUT_MS_ENV).ok();
        let mut config = Self::from_complete_values(
            socket.as_deref(),
            roots.as_deref(),
            gitlab_hosts.as_deref(),
            max_depth.as_deref(),
            max_entries.as_deref(),
            max_projects.as_deref(),
            timeout_ms.as_deref(),
            agent_status_dir.as_deref(),
            agent_stale_after.as_deref(),
            agent_retention.as_deref(),
            agent_max_records.as_deref(),
            agent_max_file_bytes.as_deref(),
            agent_timeout_ms.as_deref(),
            openspec_max_changes.as_deref(),
            openspec_max_file_bytes.as_deref(),
            openspec_timeout_ms.as_deref(),
        )?;
        config.integration_branches =
            parse_integration_branch_overrides(env::var(INTEGRATION_BRANCHES_ENV).ok().as_deref())
                .map_err(|message| {
                    ConfigError::new(format!("{INTEGRATION_BRANCHES_ENV}: {message}"))
                })?;
        config.socket_access =
            SocketAccessConfig::from_values(socket_group.as_deref(), socket_mode.as_deref())?;
        config.agent_status_group_gid = match agent_status_group
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            None => None,
            Some(value) => Some(resolve_group_gid_for_env(value, AGENT_STATUS_GROUP_ENV)?),
        };
        config.system = SystemConfig::from_values(
            env::var(SYSTEM_MOUNTS_ENV).ok().as_deref(),
            env::var(SYSTEM_SAMPLE_INTERVAL_MS_ENV).ok().as_deref(),
        )?;
        config.docker = DockerConfig::from_values(
            env::var(DOCKER_ENABLED_ENV).ok().as_deref(),
            env::var(DOCKER_SHARED_SERVICES_ENV).ok().as_deref(),
            env::var(DOCKER_TIMEOUT_MS_ENV).ok().as_deref(),
        )?;
        apply_docker_bridge_config(
            &mut config.docker,
            env::var(DOCKER_METADATA_DIR_ENV).ok().as_deref(),
            env::var(DOCKER_METADATA_GROUP_ENV).ok().as_deref(),
            env::var(DOCKER_METADATA_OWNER_UID_ENV).ok().as_deref(),
            env::var(DOCKER_METADATA_STALE_AFTER_SECS_ENV)
                .ok()
                .as_deref(),
            env::var(DOCKER_METADATA_MAX_FILE_BYTES_ENV).ok().as_deref(),
        )?;
        let directory = parse_workspace_bridge_dir(workspace_metadata_dir.as_deref())?;
        let group_gid = parse_ws_group(workspace_metadata_group.as_deref())?;
        let owner_uid = parse_ws_owner_uid(workspace_metadata_owner_uid.as_deref())?;
        if group_gid.is_some() && owner_uid.is_none() {
            return Err(ConfigError::new(format!(
                "{WORKSPACE_METADATA_GROUP_ENV} requires {WORKSPACE_METADATA_OWNER_UID_ENV}"
            )));
        }
        validate_workspace_bridge_sources(
            directory.as_deref(),
            &config.project_roots,
            config.agent_status_dir.as_deref(),
        )?;
        let stale_after_secs = match workspace_metadata_stale.as_deref() {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<u64>().map_err(|_| {
                ConfigError::new(format!(
                    "{WORKSPACE_METADATA_STALE_AFTER_SECS_ENV} must be a positive integer"
                ))
            })?,
            _ => moto_dev_center_core::DEFAULT_WORKSPACE_METADATA_STALE_AFTER_SECS,
        };
        if stale_after_secs == 0 {
            return Err(ConfigError::new(format!(
                "{WORKSPACE_METADATA_STALE_AFTER_SECS_ENV} must be greater than zero"
            )));
        }
        let max_file_bytes = match workspace_metadata_max.as_deref() {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<usize>().map_err(|_| {
                ConfigError::new(format!(
                    "{WORKSPACE_METADATA_MAX_FILE_BYTES_ENV} must be a positive integer"
                ))
            })?,
            _ => moto_dev_center_core::DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES,
        };
        if max_file_bytes == 0
            || max_file_bytes > moto_dev_center_core::MAX_WORKSPACE_METADATA_MAX_FILE_BYTES
        {
            return Err(ConfigError::new(format!(
                "{WORKSPACE_METADATA_MAX_FILE_BYTES_ENV} must be between 1 and {}",
                moto_dev_center_core::MAX_WORKSPACE_METADATA_MAX_FILE_BYTES
            )));
        }
        config.workspace_metadata = WorkspaceMetadataConfig {
            directory,
            group_gid,
            owner_uid,
            stale_after: Duration::from_secs(stale_after_secs),
            max_file_bytes,
        };
        let ai_dir =
            parse_workspace_bridge_dir(env::var(AI_USAGE_METADATA_DIR_ENV).ok().as_deref())?;
        let ai_group = parse_ws_group(env::var(AI_USAGE_METADATA_GROUP_ENV).ok().as_deref())?;
        let ai_owner =
            parse_ws_owner_uid(env::var(AI_USAGE_METADATA_OWNER_UID_ENV).ok().as_deref())?;
        if ai_group.is_some() && ai_owner.is_none() {
            return Err(ConfigError::new(format!(
                "{AI_USAGE_METADATA_GROUP_ENV} requires {AI_USAGE_METADATA_OWNER_UID_ENV}"
            )));
        }
        let ai_stale = match env::var(AI_USAGE_METADATA_STALE_AFTER_SECS_ENV)
            .ok()
            .as_deref()
        {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<u64>().map_err(|_| {
                ConfigError::new(format!(
                    "{AI_USAGE_METADATA_STALE_AFTER_SECS_ENV} must be a positive integer"
                ))
            })?,
            _ => 30,
        };
        if ai_stale == 0 {
            return Err(ConfigError::new(format!(
                "{AI_USAGE_METADATA_STALE_AFTER_SECS_ENV} must be greater than zero"
            )));
        }
        let ai_max = match env::var(AI_USAGE_METADATA_MAX_FILE_BYTES_ENV)
            .ok()
            .as_deref()
        {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<usize>().map_err(|_| {
                ConfigError::new(format!(
                    "{AI_USAGE_METADATA_MAX_FILE_BYTES_ENV} must be a positive integer"
                ))
            })?,
            _ => moto_dev_center_core::DEFAULT_AI_USAGE_MAX_FILE_BYTES,
        };
        if ai_max == 0 || ai_max > moto_dev_center_core::MAX_AI_USAGE_MAX_FILE_BYTES {
            return Err(ConfigError::new(format!(
                "{AI_USAGE_METADATA_MAX_FILE_BYTES_ENV} must be between 1 and {}",
                moto_dev_center_core::MAX_AI_USAGE_MAX_FILE_BYTES
            )));
        }
        config.ai_usage_metadata = AiUsageMetadataConfig {
            directory: ai_dir,
            group_gid: ai_group,
            owner_uid: ai_owner,
            stale_after: Duration::from_secs(ai_stale),
            max_file_bytes: ai_max,
        };
        Ok(config)
    }

    /// Build configuration from an optional raw socket path value with default discovery settings.
    pub fn from_values(socket_path: Option<&str>) -> Result<Self, ConfigError> {
        Self::from_all_values(socket_path, None, None, None, None, None, None)
    }

    /// Build configuration from optional raw discovery values with default agent settings.
    #[allow(clippy::too_many_arguments)]
    pub fn from_all_values(
        socket_path: Option<&str>,
        project_roots: Option<&str>,
        gitlab_hosts: Option<&str>,
        max_depth: Option<&str>,
        max_entries: Option<&str>,
        max_projects: Option<&str>,
        timeout_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        Self::from_full_values(
            socket_path,
            project_roots,
            gitlab_hosts,
            max_depth,
            max_entries,
            max_projects,
            timeout_ms,
            None,
            None,
            None,
            None,
            None,
            None,
        )
    }

    /// Build configuration from optional raw environment values including agent monitoring.
    #[allow(clippy::too_many_arguments)]
    pub fn from_full_values(
        socket_path: Option<&str>,
        project_roots: Option<&str>,
        gitlab_hosts: Option<&str>,
        max_depth: Option<&str>,
        max_entries: Option<&str>,
        max_projects: Option<&str>,
        timeout_ms: Option<&str>,
        agent_status_dir: Option<&str>,
        agent_stale_after_secs: Option<&str>,
        agent_retention_secs: Option<&str>,
        agent_max_records: Option<&str>,
        agent_max_file_bytes: Option<&str>,
        agent_timeout_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        Self::from_complete_values(
            socket_path,
            project_roots,
            gitlab_hosts,
            max_depth,
            max_entries,
            max_projects,
            timeout_ms,
            agent_status_dir,
            agent_stale_after_secs,
            agent_retention_secs,
            agent_max_records,
            agent_max_file_bytes,
            agent_timeout_ms,
            None,
            None,
            None,
        )
    }

    /// Build configuration from optional raw environment values including OpenSpec bounds.
    #[allow(clippy::too_many_arguments)]
    pub fn from_complete_values(
        socket_path: Option<&str>,
        project_roots: Option<&str>,
        gitlab_hosts: Option<&str>,
        max_depth: Option<&str>,
        max_entries: Option<&str>,
        max_projects: Option<&str>,
        timeout_ms: Option<&str>,
        agent_status_dir: Option<&str>,
        agent_stale_after_secs: Option<&str>,
        agent_retention_secs: Option<&str>,
        agent_max_records: Option<&str>,
        agent_max_file_bytes: Option<&str>,
        agent_timeout_ms: Option<&str>,
        openspec_max_changes: Option<&str>,
        openspec_max_file_bytes: Option<&str>,
        openspec_timeout_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        let socket_path = match socket_path {
            Some(value) if value.trim().is_empty() => {
                return Err(ConfigError::new(format!("{SOCKET_ENV} must not be empty")));
            }
            Some(value) if value.contains('\0') => {
                return Err(ConfigError::new(format!(
                    "{SOCKET_ENV} must not contain NUL characters"
                )));
            }
            Some(value) => PathBuf::from(value.trim()),
            None => PathBuf::from(DEFAULT_SOCKET_PATH),
        };

        let project_roots = parse_project_roots(project_roots)?;
        let gitlab_hosts = parse_gitlab_hosts(gitlab_hosts)?;
        let agent_status_dir = parse_agent_status_dir(agent_status_dir)?;
        let agent_stale_after = Duration::from_secs(parse_positive_u64(
            agent_stale_after_secs,
            AGENT_STALE_AFTER_SECS_ENV,
            DEFAULT_AGENT_STALE_AFTER_SECS,
        )?);
        let agent_retention = Duration::from_secs(parse_positive_u64(
            agent_retention_secs,
            AGENT_RETENTION_SECS_ENV,
            DEFAULT_AGENT_RETENTION_SECS,
        )?);
        let agent_max_records = parse_positive_usize(
            agent_max_records,
            AGENT_MAX_RECORDS_ENV,
            DEFAULT_AGENT_MAX_RECORDS,
        )?;
        let agent_max_file_bytes = parse_positive_usize(
            agent_max_file_bytes,
            AGENT_MAX_FILE_BYTES_ENV,
            DEFAULT_AGENT_MAX_FILE_BYTES,
        )?;
        let agent_timeout = Duration::from_millis(parse_positive_u64(
            agent_timeout_ms,
            AGENT_TIMEOUT_MS_ENV,
            DEFAULT_AGENT_TIMEOUT_MS,
        )?);
        let limits = DiscoveryLimits {
            max_depth: parse_positive_usize(
                max_depth,
                DISCOVERY_MAX_DEPTH_ENV,
                DEFAULT_DISCOVERY_MAX_DEPTH,
            )?,
            max_entries: parse_positive_usize(
                max_entries,
                DISCOVERY_MAX_ENTRIES_ENV,
                DEFAULT_DISCOVERY_MAX_ENTRIES,
            )?,
            max_projects: parse_positive_usize(
                max_projects,
                DISCOVERY_MAX_PROJECTS_ENV,
                DEFAULT_DISCOVERY_MAX_PROJECTS,
            )?,
            timeout: Duration::from_millis(parse_positive_u64(
                timeout_ms,
                DISCOVERY_TIMEOUT_MS_ENV,
                DEFAULT_DISCOVERY_TIMEOUT_MS,
            )?),
        };
        let openspec_max_changes = parse_positive_usize(
            openspec_max_changes,
            OPENSPEC_MAX_CHANGES_ENV,
            DEFAULT_OPENSPEC_MAX_CHANGES,
        )?;
        let openspec_max_file_bytes = parse_positive_usize(
            openspec_max_file_bytes,
            OPENSPEC_MAX_FILE_BYTES_ENV,
            DEFAULT_OPENSPEC_MAX_FILE_BYTES,
        )?;
        let openspec_timeout = Duration::from_millis(parse_positive_u64(
            openspec_timeout_ms,
            OPENSPEC_TIMEOUT_MS_ENV,
            DEFAULT_OPENSPEC_TIMEOUT_MS,
        )?);

        Ok(Self {
            socket_path,
            socket_access: SocketAccessConfig::default(),
            project_roots,
            gitlab_hosts,
            integration_branches: Vec::new(),
            discovery_limits: limits,
            agent_status_dir,
            agent_status_group_gid: None,
            agent_stale_after,
            agent_retention,
            agent_max_records,
            agent_max_file_bytes,
            agent_timeout,
            openspec_max_changes,
            openspec_max_file_bytes,
            openspec_timeout,
            system: SystemConfig::default(),
            docker: DockerConfig::default(),
            workspace_metadata: WorkspaceMetadataConfig::default(),
            ai_usage_metadata: AiUsageMetadataConfig::default(),
        })
    }

    /// Return the configured socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

fn validate_workspace_bridge_sources(
    directory: Option<&Path>,
    project_roots: &[PathBuf],
    agent_status_dir: Option<&Path>,
) -> Result<(), ConfigError> {
    if directory.is_some() && (!project_roots.is_empty() || agent_status_dir.is_some()) {
        return Err(ConfigError::new(format!(
            "{WORKSPACE_METADATA_DIR_ENV} cannot be combined with direct MOTO_PROJECT_ROOTS or MOTO_AGENT_STATUS_DIR"
        )));
    }
    Ok(())
}

fn parse_optional_absolute_env(
    value: Option<&str>,
    env_name: &str,
) -> Result<Option<PathBuf>, ConfigError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.contains('\0') {
        return Err(ConfigError::new(format!(
            "{env_name} must not contain NUL characters"
        )));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(ConfigError::new(format!(
            "{env_name} must be an absolute path"
        )));
    }
    Ok(Some(path))
}

fn parse_workspace_bridge_dir(value: Option<&str>) -> Result<Option<PathBuf>, ConfigError> {
    parse_optional_absolute_env(value, WORKSPACE_METADATA_DIR_ENV)
}

fn parse_ws_group(value: Option<&str>) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    resolve_group_gid_for_env(raw, WORKSPACE_METADATA_GROUP_ENV).map(Some)
}

fn parse_ws_owner_uid(value: Option<&str>) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let uid = raw.parse::<u32>().map_err(|_| {
        ConfigError::new(format!(
            "{WORKSPACE_METADATA_OWNER_UID_ENV} must be a positive numeric UID"
        ))
    })?;
    if uid == 0 {
        return Err(ConfigError::new(format!(
            "{WORKSPACE_METADATA_OWNER_UID_ENV} must not be root UID 0"
        )));
    }
    Ok(Some(uid))
}

fn apply_docker_bridge_config(
    docker: &mut DockerConfig,
    directory: Option<&str>,
    group: Option<&str>,
    owner_uid: Option<&str>,
    stale_after_secs: Option<&str>,
    max_file_bytes: Option<&str>,
) -> Result<(), ConfigError> {
    let bridge_directory = parse_optional_absolute_env(directory, DOCKER_METADATA_DIR_ENV)?;
    let bridge_group_gid = parse_docker_group(group)?;
    let bridge_owner_uid = parse_docker_owner_uid(owner_uid)?;
    if bridge_group_gid.is_some() && bridge_owner_uid.is_none() {
        return Err(ConfigError::new(format!(
            "{DOCKER_METADATA_GROUP_ENV} requires {DOCKER_METADATA_OWNER_UID_ENV}"
        )));
    }
    if bridge_directory.is_some() && docker.enabled {
        return Err(ConfigError::new(format!(
            "{DOCKER_METADATA_DIR_ENV} cannot be combined with {DOCKER_ENABLED_ENV}=true"
        )));
    }
    let stale_after_secs = match stale_after_secs {
        Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<u64>().map_err(|_| {
            ConfigError::new(format!(
                "{DOCKER_METADATA_STALE_AFTER_SECS_ENV} must be a positive integer"
            ))
        })?,
        _ => moto_dev_center_core::DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS,
    };
    if stale_after_secs == 0 {
        return Err(ConfigError::new(format!(
            "{DOCKER_METADATA_STALE_AFTER_SECS_ENV} must be greater than zero"
        )));
    }
    let max_file_bytes = match max_file_bytes {
        Some(raw) if !raw.trim().is_empty() => raw.trim().parse::<usize>().map_err(|_| {
            ConfigError::new(format!(
                "{DOCKER_METADATA_MAX_FILE_BYTES_ENV} must be a positive integer"
            ))
        })?,
        _ => moto_dev_center_core::DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES,
    };
    if max_file_bytes == 0
        || max_file_bytes > moto_dev_center_core::MAX_DOCKER_METADATA_MAX_FILE_BYTES
    {
        return Err(ConfigError::new(format!(
            "{DOCKER_METADATA_MAX_FILE_BYTES_ENV} must be between 1 and {}",
            moto_dev_center_core::MAX_DOCKER_METADATA_MAX_FILE_BYTES
        )));
    }
    docker.bridge_directory = bridge_directory;
    docker.bridge_group_gid = bridge_group_gid;
    docker.bridge_owner_uid = bridge_owner_uid;
    docker.bridge_stale_after = Duration::from_secs(stale_after_secs);
    docker.bridge_max_file_bytes = max_file_bytes;
    Ok(())
}

fn parse_docker_group(value: Option<&str>) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    resolve_group_gid_for_env(raw, DOCKER_METADATA_GROUP_ENV).map(Some)
}

fn parse_docker_owner_uid(value: Option<&str>) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let uid = raw.parse::<u32>().map_err(|_| {
        ConfigError::new(format!(
            "{DOCKER_METADATA_OWNER_UID_ENV} must be a positive numeric UID"
        ))
    })?;
    if uid == 0 {
        return Err(ConfigError::new(format!(
            "{DOCKER_METADATA_OWNER_UID_ENV} must not be root UID 0"
        )));
    }
    Ok(Some(uid))
}

fn parse_octal_mode(value: &str) -> Result<u32, ConfigError> {
    let trimmed = value.trim().strip_prefix("0o").unwrap_or(value.trim());
    let parsed = u32::from_str_radix(trimmed, 8).map_err(|_| {
        ConfigError::new(format!(
            "{SOCKET_MODE_ENV} must be an octal permission mode, got {value:?}"
        ))
    })?;
    if parsed > 0o777 {
        return Err(ConfigError::new(format!(
            "{SOCKET_MODE_ENV} must be between 0000 and 0777, got {value:?}"
        )));
    }
    Ok(parsed)
}

fn resolve_group_gid_for_env(value: &str, env_name: &str) -> Result<u32, ConfigError> {
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{env_name} must not contain NUL characters"
        )));
    }
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        let gid = value
            .parse::<u32>()
            .map_err(|_| ConfigError::new(format!("{env_name} contains invalid GID {value:?}")))?;
        if gid == 0 {
            return Err(ConfigError::new(format!(
                "{env_name} must not use privileged group GID 0"
            )));
        }
        return Ok(gid);
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(ConfigError::new(format!(
            "{env_name} contains invalid group name {value:?}"
        )));
    }
    let c_name = CString::new(value)
        .map_err(|_| ConfigError::new(format!("{env_name} is not a valid group name")))?;
    // SAFETY: `getgrnam` reads a valid NUL-terminated string and returns a
    // process-owned passwd entry pointer that we only read during this call.
    let gid = unsafe {
        let entry = libc::getgrnam(c_name.as_ptr());
        if entry.is_null() {
            None
        } else {
            Some((*entry).gr_gid)
        }
    };
    let Some(gid) = gid else {
        return Err(ConfigError::new(format!(
            "{env_name} references unknown group {value:?}"
        )));
    };
    if gid == 0 {
        return Err(ConfigError::new(format!(
            "{env_name} must not use privileged group GID 0"
        )));
    }
    Ok(gid)
}

fn parse_shared_services(value: Option<&str>) -> Result<Vec<SharedServiceMapping>, ConfigError> {
    moto_dev_center_docker::parse_shared_services(value, DOCKER_SHARED_SERVICES_ENV)
        .map_err(ConfigError::new)
}

fn parse_system_mounts(value: Option<&str>) -> Result<Vec<PathBuf>, ConfigError> {
    let Some(value) = value else {
        return Ok(vec![PathBuf::from("/")]);
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{SYSTEM_MOUNTS_ENV} must not contain NUL characters"
        )));
    }

    let mut mounts = Vec::new();
    for raw in value.split(':') {
        let entry = raw.trim();
        if entry.is_empty() {
            return Err(ConfigError::new(format!(
                "{SYSTEM_MOUNTS_ENV} must not contain empty entries"
            )));
        }
        let path = PathBuf::from(entry);
        if !path.is_absolute() {
            return Err(ConfigError::new(format!(
                "{SYSTEM_MOUNTS_ENV} entries must be absolute paths, got {entry:?}"
            )));
        }
        if !mounts.contains(&path) {
            mounts.push(path);
        }
    }
    Ok(mounts)
}

fn parse_project_roots(value: Option<&str>) -> Result<Vec<PathBuf>, ConfigError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{PROJECT_ROOTS_ENV} must not contain NUL characters"
        )));
    }

    let mut roots = Vec::new();
    for raw in value.split(':') {
        let entry = raw.trim();
        if entry.is_empty() {
            return Err(ConfigError::new(format!(
                "{PROJECT_ROOTS_ENV} must not contain empty entries"
            )));
        }
        let path = PathBuf::from(entry);
        if !path.is_absolute() {
            return Err(ConfigError::new(format!(
                "{PROJECT_ROOTS_ENV} entries must be absolute paths, got {entry:?}"
            )));
        }
        if !roots.contains(&path) {
            roots.push(path);
        }
    }
    Ok(roots)
}

fn parse_agent_status_dir(value: Option<&str>) -> Result<Option<PathBuf>, ConfigError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.trim().is_empty() {
        return Ok(None);
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{AGENT_STATUS_DIR_ENV} must not contain NUL characters"
        )));
    }
    let path = PathBuf::from(value.trim());
    if !path.is_absolute() {
        return Err(ConfigError::new(format!(
            "{AGENT_STATUS_DIR_ENV} must be an absolute path, got {:?}",
            value.trim()
        )));
    }
    Ok(Some(path))
}

fn parse_gitlab_hosts(value: Option<&str>) -> Result<Vec<String>, ConfigError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{GITLAB_HOSTS_ENV} must not contain NUL characters"
        )));
    }

    let mut hosts = Vec::new();
    for raw in value.split(',') {
        let entry = raw.trim().to_ascii_lowercase();
        if entry.is_empty() {
            return Err(ConfigError::new(format!(
                "{GITLAB_HOSTS_ENV} must not contain empty entries"
            )));
        }
        let invalid_character = !entry
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | ':' | '[' | ']'));
        if entry.contains("://")
            || invalid_character
            || entry.starts_with(['.', '-', ':'])
            || entry.ends_with(['.', '-', ':'])
        {
            return Err(ConfigError::new(format!(
                "{GITLAB_HOSTS_ENV} entries must be host or host:port without scheme or path, got {raw:?}"
            )));
        }
        if !hosts.contains(&entry) {
            hosts.push(entry);
        }
    }
    Ok(hosts)
}

fn parse_positive_usize(
    value: Option<&str>,
    env_name: &str,
    default: usize,
) -> Result<usize, ConfigError> {
    match value {
        Some(raw) => {
            let parsed = raw.trim().parse::<usize>().map_err(|_| {
                ConfigError::new(format!(
                    "{env_name} must be a positive integer, got {raw:?}"
                ))
            })?;
            if parsed == 0 {
                return Err(ConfigError::new(format!(
                    "{env_name} must be greater than zero"
                )));
            }
            Ok(parsed)
        }
        None => Ok(default),
    }
}

fn parse_positive_u64(
    value: Option<&str>,
    env_name: &str,
    default: u64,
) -> Result<u64, ConfigError> {
    match value {
        Some(raw) => {
            let parsed = raw.trim().parse::<u64>().map_err(|_| {
                ConfigError::new(format!(
                    "{env_name} must be a positive integer, got {raw:?}"
                ))
            })?;
            if parsed == 0 {
                return Err(ConfigError::new(format!(
                    "{env_name} must be greater than zero"
                )));
            }
            Ok(parsed)
        }
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::SharedServiceKind;

    #[test]
    fn socket_access_defaults_to_user_only_and_validates_production_settings() {
        let default = SocketAccessConfig::from_values(None, None).expect("defaults valid");
        assert_eq!(default.group_gid, None);
        assert_eq!(default.mode, 0o600);
        assert!(!default.is_production_group_mode());

        for (group, mode) in [
            (Some(""), Some("0660")),
            (Some("root"), None),
            (Some("0"), None),
            (Some("definitely-not-a-group-name"), None),
            (Some("123"), Some("0600")),
            (Some("123"), Some("0666")),
            (Some("123"), Some("not-a-mode")),
        ] {
            let error = SocketAccessConfig::from_values(group, mode)
                .expect_err("unsafe/invalid production socket setting is rejected");
            assert!(
                error.to_string().contains(SOCKET_GROUP_ENV)
                    || error.to_string().contains(SOCKET_MODE_ENV)
            );
        }

        let production = SocketAccessConfig::from_values(Some("2000"), Some("0660"))
            .expect("numeric restricted group with 0660 is accepted");
        assert_eq!(production.group_gid, Some(2000));
        assert_eq!(production.mode, 0o660);
        assert!(production.is_production_group_mode());

        let default_mode =
            SocketAccessConfig::from_values(Some("2000"), None).expect("0660 default with group");
        assert_eq!(default_mode.mode, 0o660);
    }

    #[test]
    fn agent_status_group_is_optional_and_validated() {
        let parsed = resolve_group_gid_for_env("2000", AGENT_STATUS_GROUP_ENV).unwrap();
        assert_eq!(parsed, 2000);
        for invalid in ["0", "root", "unknown-group-xyz", "bad group"] {
            let error = resolve_group_gid_for_env(invalid, AGENT_STATUS_GROUP_ENV)
                .expect_err("invalid bridge group is rejected");
            assert!(error.to_string().contains(AGENT_STATUS_GROUP_ENV));
        }
    }

    #[test]
    fn uses_default_socket_when_unset() {
        let config = Config::from_values(None).expect("default is valid");
        assert_eq!(config.socket_path(), Path::new(DEFAULT_SOCKET_PATH));
        assert_eq!(config.socket_access, SocketAccessConfig::default());
        assert!(config.project_roots.is_empty());
        assert!(config.gitlab_hosts.is_empty());
        assert_eq!(config.discovery_limits, DiscoveryLimits::default());
        assert_eq!(config.agent_status_dir, None);
        assert_eq!(config.agent_status_group_gid, None);
        assert_eq!(
            config.agent_stale_after,
            Duration::from_secs(DEFAULT_AGENT_STALE_AFTER_SECS)
        );
        assert_eq!(
            config.agent_retention,
            Duration::from_secs(DEFAULT_AGENT_RETENTION_SECS)
        );
        assert_eq!(config.agent_max_records, DEFAULT_AGENT_MAX_RECORDS);
        assert_eq!(config.agent_max_file_bytes, DEFAULT_AGENT_MAX_FILE_BYTES);
        assert_eq!(
            config.agent_timeout,
            Duration::from_millis(DEFAULT_AGENT_TIMEOUT_MS)
        );
        assert_eq!(config.openspec_max_changes, DEFAULT_OPENSPEC_MAX_CHANGES);
        assert_eq!(
            config.openspec_max_file_bytes,
            DEFAULT_OPENSPEC_MAX_FILE_BYTES
        );
        assert_eq!(
            config.openspec_timeout,
            Duration::from_millis(DEFAULT_OPENSPEC_TIMEOUT_MS)
        );
    }

    #[test]
    fn docker_configuration_is_opt_in_and_strictly_validated() {
        let defaults = DockerConfig::from_values(None, None, None).expect("defaults are valid");
        assert!(!defaults.enabled);
        assert_eq!(defaults.socket_path, PathBuf::from(DOCKER_SOCKET_PATH));
        assert_eq!(defaults.timeout, Duration::from_millis(750));
        assert!(defaults.shared_services.is_empty());

        let config = DockerConfig::from_values(
            Some("true"),
            Some("shared-postgres=postgresql,cache=redis,other-service=other"),
            Some("500"),
        )
        .expect("valid Docker settings");
        assert!(config.enabled);
        assert_eq!(config.shared_services.len(), 3);
        assert_eq!(
            config.shared_services[0].kind,
            SharedServiceKind::PostgreSql
        );
        assert_eq!(config.shared_services[1].kind, SharedServiceKind::Redis);
        assert_eq!(config.shared_services[2].kind, SharedServiceKind::Other);
        assert_eq!(config.timeout, Duration::from_millis(500));
        assert_eq!(config.socket_path, PathBuf::from(DOCKER_SOCKET_PATH));

        for (enabled, services, timeout, expected) in [
            (Some("yes"), None, None, DOCKER_ENABLED_ENV),
            (None, Some("postgres"), None, DOCKER_SHARED_SERVICES_ENV),
            (
                None,
                Some("/postgres=postgresql"),
                None,
                DOCKER_SHARED_SERVICES_ENV,
            ),
            (
                None,
                Some("postgres=mysql"),
                None,
                DOCKER_SHARED_SERVICES_ENV,
            ),
            (
                None,
                Some("postgres=redis,postgres=other"),
                None,
                DOCKER_SHARED_SERVICES_ENV,
            ),
            (None, None, Some("0"), DOCKER_TIMEOUT_MS_ENV),
            (None, None, Some("1501"), DOCKER_TIMEOUT_MS_ENV),
        ] {
            let error = DockerConfig::from_values(enabled, services, timeout)
                .expect_err("invalid Docker setting is rejected");
            assert!(error.to_string().contains(expected));
        }
    }

    #[test]
    fn docker_bridge_configuration_is_bounded_and_rejects_direct_conflicts() {
        let mut default_docker = DockerConfig::default();
        apply_docker_bridge_config(
            &mut default_docker,
            Some("/run/moto-dev-center-docker"),
            None,
            None,
            None,
            None,
        )
        .expect("bridge config valid");
        assert!(default_docker.is_bridge_enabled());
        assert_eq!(
            default_docker.bridge_directory.as_deref(),
            Some(Path::new("/run/moto-dev-center-docker"))
        );
        assert_eq!(default_docker.bridge_stale_after, Duration::from_secs(30));
        assert_eq!(
            default_docker.bridge_max_file_bytes,
            moto_dev_center_core::DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES
        );

        let mut conflict = DockerConfig::from_values(Some("true"), None, None).unwrap();
        let error = apply_docker_bridge_config(
            &mut conflict,
            Some("/run/moto-dev-center-docker"),
            None,
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(error.to_string().contains(DOCKER_METADATA_DIR_ENV));

        for (dir, group, owner, stale, max, expected) in [
            (
                Some("relative"),
                None,
                None,
                None,
                None,
                DOCKER_METADATA_DIR_ENV,
            ),
            (
                None,
                Some("12"),
                None,
                None,
                None,
                DOCKER_METADATA_OWNER_UID_ENV,
            ),
            (
                None,
                None,
                Some("0"),
                None,
                None,
                DOCKER_METADATA_OWNER_UID_ENV,
            ),
            (
                None,
                None,
                None,
                Some("0"),
                None,
                DOCKER_METADATA_STALE_AFTER_SECS_ENV,
            ),
            (
                None,
                None,
                None,
                None,
                Some("0"),
                DOCKER_METADATA_MAX_FILE_BYTES_ENV,
            ),
            (
                None,
                None,
                None,
                None,
                Some("5000000"),
                DOCKER_METADATA_MAX_FILE_BYTES_ENV,
            ),
        ] {
            let mut docker = DockerConfig::default();
            let error = apply_docker_bridge_config(&mut docker, dir, group, owner, stale, max)
                .expect_err("invalid bridge config rejected");
            assert!(
                error.to_string().contains(expected),
                "unexpected error: {error}"
            );
        }
    }

    #[test]
    fn system_mounts_and_sampling_are_validated() {
        let defaults = SystemConfig::from_values(None, None).expect("defaults are valid");
        assert_eq!(defaults.mounts, vec![PathBuf::from("/")]);
        assert_eq!(defaults.sample_interval, Duration::from_millis(100));
        assert_eq!(defaults.sources, SystemSourcePaths::default());

        let disabled = SystemConfig::from_values(Some("  "), None).expect("blank disables mounts");
        assert!(disabled.mounts.is_empty());

        let config = SystemConfig::from_values(Some("/var:/:/var:/srv"), Some("250"))
            .expect("custom system settings are valid");
        assert_eq!(
            config.mounts,
            vec![
                PathBuf::from("/var"),
                PathBuf::from("/"),
                PathBuf::from("/srv")
            ]
        );
        assert_eq!(config.sample_interval, Duration::from_millis(250));

        for (mounts, sample, expected) in [
            (Some("relative"), None, SYSTEM_MOUNTS_ENV),
            (Some("/valid::/other"), None, SYSTEM_MOUNTS_ENV),
            (None, Some("0"), SYSTEM_SAMPLE_INTERVAL_MS_ENV),
            (None, Some("fast"), SYSTEM_SAMPLE_INTERVAL_MS_ENV),
            (None, Some("751"), SYSTEM_SAMPLE_INTERVAL_MS_ENV),
        ] {
            let error = SystemConfig::from_values(mounts, sample)
                .expect_err("invalid system setting is rejected");
            assert!(error.to_string().contains(expected));
        }
    }

    #[test]
    fn accepts_openspec_overrides_and_rejects_invalid_values() {
        let config = Config::from_complete_values(
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some("50"),
            Some("16384"),
            Some("400"),
        )
        .expect("openspec overrides are valid");
        assert_eq!(config.openspec_max_changes, 50);
        assert_eq!(config.openspec_max_file_bytes, 16384);
        assert_eq!(config.openspec_timeout, Duration::from_millis(400));

        let cases = [
            (Some("0"), None, None, OPENSPEC_MAX_CHANGES_ENV),
            (None, Some("-1"), None, OPENSPEC_MAX_FILE_BYTES_ENV),
            (None, None, Some("many"), OPENSPEC_TIMEOUT_MS_ENV),
        ];
        for (max_changes, max_file_bytes, timeout_ms, env_name) in cases {
            let error = Config::from_complete_values(
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                max_changes,
                max_file_bytes,
                timeout_ms,
            )
            .expect_err("invalid openspec override is rejected");
            assert!(error.to_string().contains(env_name));
        }
    }

    #[test]
    fn agent_status_dir_is_optional_and_validated() {
        for raw in [None, Some(""), Some("   ")] {
            let config = Config::from_full_values(
                None, None, None, None, None, None, None, raw, None, None, None, None, None,
            )
            .expect("blank agent status dir disables monitoring");
            assert_eq!(config.agent_status_dir, None);
        }

        let config = Config::from_full_values(
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(" /run/moto-dev-center/agent-status "),
            None,
            None,
            None,
            None,
            None,
        )
        .expect("absolute agent status dir is valid");
        assert_eq!(
            config.agent_status_dir,
            Some(PathBuf::from("/run/moto-dev-center/agent-status"))
        );

        for raw in ["relative/status", "/bad\0status"] {
            let error = Config::from_full_values(
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(raw),
                None,
                None,
                None,
                None,
                None,
            )
            .expect_err("invalid agent status dir is rejected");
            assert!(error.to_string().contains(AGENT_STATUS_DIR_ENV));
        }
    }

    #[test]
    fn accepts_agent_monitoring_overrides_and_rejects_invalid_values() {
        let config = Config::from_full_values(
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some("45"),
            Some("7200"),
            Some("50"),
            Some("8192"),
            Some("500"),
        )
        .expect("agent overrides are valid");
        assert_eq!(config.agent_stale_after, Duration::from_secs(45));
        assert_eq!(config.agent_retention, Duration::from_secs(7200));
        assert_eq!(config.agent_max_records, 50);
        assert_eq!(config.agent_max_file_bytes, 8192);
        assert_eq!(config.agent_timeout, Duration::from_millis(500));

        let cases = [
            (
                Some("0"),
                None,
                None,
                None,
                None,
                AGENT_STALE_AFTER_SECS_ENV,
            ),
            (None, Some("-1"), None, None, None, AGENT_RETENTION_SECS_ENV),
            (None, None, Some("many"), None, None, AGENT_MAX_RECORDS_ENV),
            (None, None, None, Some("0"), None, AGENT_MAX_FILE_BYTES_ENV),
            (None, None, None, None, Some("0"), AGENT_TIMEOUT_MS_ENV),
        ];
        for (stale, retention, max_records, max_bytes, timeout, env_name) in cases {
            let error = Config::from_full_values(
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                stale,
                retention,
                max_records,
                max_bytes,
                timeout,
            )
            .expect_err("invalid agent override is rejected");
            assert!(error.to_string().contains(env_name));
        }
    }

    #[test]
    fn accepts_socket_override() {
        let config =
            Config::from_values(Some(" /tmp/custom-moto.sock ")).expect("override is valid");
        assert_eq!(config.socket_path(), Path::new("/tmp/custom-moto.sock"));
    }

    #[test]
    fn rejects_empty_socket() {
        let error = Config::from_values(Some("   ")).expect_err("empty path is invalid");
        assert!(error.to_string().contains(SOCKET_ENV));
    }

    #[test]
    fn rejects_nul_socket() {
        let error = Config::from_values(Some("/tmp/bad\0path.sock")).expect_err("NUL is invalid");
        assert!(error.to_string().contains(SOCKET_ENV));
    }

    #[test]
    fn parses_multiple_project_roots_and_deduplicates() {
        let config = Config::from_all_values(
            None,
            Some("/home/moto/projects:/srv/work:/home/moto/projects"),
            None,
            None,
            None,
            None,
            None,
        )
        .expect("roots are valid");
        assert_eq!(
            config.project_roots,
            vec![
                PathBuf::from("/home/moto/projects"),
                PathBuf::from("/srv/work")
            ]
        );
    }

    #[test]
    fn unset_or_blank_project_roots_disable_discovery() {
        for raw in [None, Some(""), Some("   ")] {
            let config = Config::from_all_values(None, raw, None, None, None, None, None)
                .expect("empty config is valid");
            assert!(config.project_roots.is_empty());
        }
    }

    #[test]
    fn rejects_invalid_project_roots() {
        for raw in ["relative/path", "/valid::/other", "/bad\0path"] {
            let error = Config::from_all_values(None, Some(raw), None, None, None, None, None)
                .expect_err("invalid roots are rejected");
            assert!(error.to_string().contains(PROJECT_ROOTS_ENV));
        }
    }

    #[test]
    fn normalizes_and_validates_gitlab_hosts() {
        let config = Config::from_all_values(
            None,
            None,
            Some(" GitLab.Example.com , git.internal:8443 , gitlab.example.com "),
            None,
            None,
            None,
            None,
        )
        .expect("hosts are valid");
        assert_eq!(
            config.gitlab_hosts,
            vec!["gitlab.example.com", "git.internal:8443"]
        );

        for raw in [
            "https://gitlab.example.com",
            "gitlab.example.com/path",
            "gitlab.example.com,,other",
            "bad host",
        ] {
            let error = Config::from_all_values(None, None, Some(raw), None, None, None, None)
                .expect_err("invalid host is rejected");
            assert!(error.to_string().contains(GITLAB_HOSTS_ENV));
        }
    }

    #[test]
    fn accepts_discovery_limit_overrides() {
        let config = Config::from_all_values(
            None,
            None,
            None,
            Some("2"),
            Some("50"),
            Some("10"),
            Some("250"),
        )
        .expect("limits are valid");
        assert_eq!(config.discovery_limits.max_depth, 2);
        assert_eq!(config.discovery_limits.max_entries, 50);
        assert_eq!(config.discovery_limits.max_projects, 10);
        assert_eq!(config.discovery_limits.timeout, Duration::from_millis(250));
    }

    #[test]
    fn rejects_invalid_discovery_limit_overrides() {
        let cases = [
            (Some("0"), None, None, None, DISCOVERY_MAX_DEPTH_ENV),
            (None, Some("-1"), None, None, DISCOVERY_MAX_ENTRIES_ENV),
            (None, None, Some("many"), None, DISCOVERY_MAX_PROJECTS_ENV),
            (None, None, None, Some("0"), DISCOVERY_TIMEOUT_MS_ENV),
        ];
        for (depth, entries, projects, timeout, env_name) in cases {
            let error =
                Config::from_all_values(None, None, None, depth, entries, projects, timeout)
                    .expect_err("invalid limit is rejected");
            assert!(error.to_string().contains(env_name));
        }
    }
}

#[cfg(test)]
mod workspace_bridge_config_tests {
    use super::*;

    #[test]
    fn bridge_mode_validates_modes_and_rejects_direct_source_combinations() {
        let dir = Path::new("/run/moto-dev-center-workspace");
        assert!(validate_workspace_bridge_sources(Some(dir), &[], None).is_ok());
        assert!(
            validate_workspace_bridge_sources(None, &[PathBuf::from("/tmp/projects")], None)
                .is_ok()
        );
        let conflict_roots =
            validate_workspace_bridge_sources(Some(dir), &[PathBuf::from("/tmp/projects")], None)
                .expect_err("bridge and direct roots conflict");
        assert!(
            conflict_roots
                .to_string()
                .contains(WORKSPACE_METADATA_DIR_ENV)
        );
        let conflict_agent =
            validate_workspace_bridge_sources(Some(dir), &[], Some(Path::new("/tmp/agent-status")))
                .expect_err("bridge and direct agent status conflict");
        assert!(
            conflict_agent
                .to_string()
                .contains(WORKSPACE_METADATA_DIR_ENV)
        );

        assert_eq!(parse_ws_owner_uid(Some("1000")).unwrap(), Some(1000));
        assert!(parse_ws_owner_uid(Some("0")).is_err());
        assert!(parse_ws_owner_uid(Some("root")).is_err());
        assert!(parse_workspace_bridge_dir(Some("relative/dir")).is_err());
        assert!(parse_ws_group(Some("0")).is_err());
        assert!(parse_ws_group(Some("root")).is_err());
    }
}

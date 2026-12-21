//! Standalone unprivileged workspace metadata publisher.

use std::env;
use std::ffi::CString;
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES, MAX_WORKSPACE_METADATA_MAX_FILE_BYTES,
    MAX_WORKSPACE_PUBLISH_INTERVAL_SECS, MIN_WORKSPACE_PUBLISH_INTERVAL_SECS,
    WORKSPACE_METADATA_SCHEMA_VERSION, WorkspaceDomainSnapshot, WorkspaceDomainStatus,
    WorkspaceMetadataDomains, WorkspaceMetadataFile, sanitize_reason,
};
use moto_dev_center_workspace::{
    AgentMonitoringConfig, DiscoveryLimits, IntegrationBranchOverride, OpenSpecCollectionConfig,
    ProjectDiscoveryConfig,
    bridge::{effective_uid, write_snapshot_atomic},
    collect_agents_outcome_at, collect_openspec_outcome_at, collect_projects_outcome_at,
    detect_current_environment, parse_integration_branch_overrides,
};

pub mod isolation;
pub mod logging;

/// Environment variable listing explicit project roots.
pub const PROJECT_ROOTS_ENV: &str = "MOTO_PROJECT_ROOTS";
/// Environment variable listing additional self-hosted GitLab hosts.
pub const GITLAB_HOSTS_ENV: &str = "MOTO_GITLAB_HOSTS";
/// Environment variable listing explicit `<absolute-project-path>=<branch>` integration overrides.
pub const INTEGRATION_BRANCHES_ENV: &str = "MOTO_PROJECT_INTEGRATION_BRANCHES";
/// Environment variable configuring the bridge output directory.
pub const WORKSPACE_METADATA_DIR_ENV: &str = "MOTO_WORKSPACE_METADATA_DIR";
/// Environment variable configuring optional bridge group GID/name.
pub const WORKSPACE_METADATA_GROUP_ENV: &str = "MOTO_WORKSPACE_METADATA_GROUP";
/// Environment variable configuring publish refresh interval in seconds.
pub const PUBLISH_INTERVAL_ENV: &str = "MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS";
/// Environment variable overriding maximum snapshot bytes.
pub const MAX_FILE_BYTES_ENV: &str = "MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES";
/// Agent status directory environment variable.
pub const AGENT_STATUS_DIR_ENV: &str = "MOTO_AGENT_STATUS_DIR";
/// Agent status group environment variable.
pub const AGENT_STATUS_GROUP_ENV: &str = "MOTO_AGENT_STATUS_GROUP";
/// Discovery max depth environment variable.
pub const DISCOVERY_MAX_DEPTH_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_DEPTH";
/// Discovery max entries environment variable.
pub const DISCOVERY_MAX_ENTRIES_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_ENTRIES";
/// Discovery max projects environment variable.
pub const DISCOVERY_MAX_PROJECTS_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_PROJECTS";
/// Discovery timeout environment variable.
pub const DISCOVERY_TIMEOUT_MS_ENV: &str = "MOTO_PROJECT_DISCOVERY_TIMEOUT_MS";
/// OpenSpec max changes environment variable.
pub const OPENSPEC_MAX_CHANGES_ENV: &str = "MOTO_OPENSPEC_MAX_CHANGES";
/// OpenSpec max file bytes environment variable.
pub const OPENSPEC_MAX_FILE_BYTES_ENV: &str = "MOTO_OPENSPEC_MAX_FILE_BYTES";
/// OpenSpec timeout environment variable.
pub const OPENSPEC_TIMEOUT_MS_ENV: &str = "MOTO_OPENSPEC_TIMEOUT_MS";
/// Agent stale threshold environment variable.
pub const AGENT_STALE_AFTER_MS_ENV: &str = "MOTO_AGENT_STALE_AFTER_SECS";
/// Agent retention environment variable.
pub const AGENT_RETENTION_SECS_ENV: &str = "MOTO_AGENT_RETENTION_SECS";
/// Agent max records environment variable.
pub const AGENT_MAX_RECORDS_ENV: &str = "MOTO_AGENT_MAX_RECORDS";
/// Agent max file bytes environment variable.
pub const AGENT_MAX_FILE_BYTES_ENV: &str = "MOTO_AGENT_MAX_FILE_BYTES";
/// Agent timeout environment variable.
pub const AGENT_TIMEOUT_MS_ENV: &str = "MOTO_AGENT_TIMEOUT_MS";

/// Environment variable requiring startup least-privilege isolation.
pub const REQUIRE_ISOLATION_ENV: &str = isolation::REQUIRE_ISOLATION_ENV;

/// Publisher configuration error.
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

/// Validated publisher configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublisherConfig {
    /// Explicit project roots.
    pub project_roots: Vec<PathBuf>,
    /// Additional self-hosted GitLab hosts.
    pub gitlab_hosts: Vec<String>,
    /// Explicit validated per-project integration branch overrides.
    pub integration_branches: Vec<IntegrationBranchOverride>,
    /// Discovery limits.
    pub discovery_limits: DiscoveryLimits,
    /// OpenSpec collection bounds.
    pub openspec: OpenSpecCollectionConfig,
    /// Pi agent metadata configuration.
    pub agents: AgentMonitoringConfig,
    /// Bridge output directory.
    pub bridge_dir: PathBuf,
    /// Optional bridge group GID for production group mode.
    pub bridge_group_gid: Option<u32>,
    /// Expected bridge owner UID (current effective UID).
    pub owner_uid: u32,
    /// Publish refresh interval.
    pub publish_interval: Duration,
    /// Maximum snapshot file size.
    pub max_file_bytes: usize,
    /// Whether production startup least-privilege isolation is required.
    pub require_isolation: bool,
}

impl PublisherConfig {
    /// Load and validate publisher configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Load configuration from a lookup callback (used by tests).
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let bridge_dir_raw = lookup(WORKSPACE_METADATA_DIR_ENV)
            .ok_or_else(|| ConfigError::new(format!("{WORKSPACE_METADATA_DIR_ENV} is required")))?;
        let bridge_dir =
            parse_absolute_path(Some(bridge_dir_raw.as_str()), WORKSPACE_METADATA_DIR_ENV)?
                .ok_or_else(|| {
                    ConfigError::new(format!("{WORKSPACE_METADATA_DIR_ENV} is required"))
                })?;
        let project_roots = parse_roots(lookup(PROJECT_ROOTS_ENV).as_deref())?;
        let gitlab_hosts = parse_gitlab_hosts(lookup(GITLAB_HOSTS_ENV).as_deref())?;
        let integration_branches =
            parse_integration_branch_overrides(lookup(INTEGRATION_BRANCHES_ENV).as_deref())
                .map_err(|message| {
                    ConfigError::new(format!("{INTEGRATION_BRANCHES_ENV}: {message}"))
                })?;
        let discovery_limits = DiscoveryLimits {
            max_depth: parse_positive_usize(
                lookup(DISCOVERY_MAX_DEPTH_ENV).as_deref(),
                DISCOVERY_MAX_DEPTH_ENV,
                4,
            )?,
            max_entries: parse_positive_usize(
                lookup(DISCOVERY_MAX_ENTRIES_ENV).as_deref(),
                DISCOVERY_MAX_ENTRIES_ENV,
                2000,
            )?,
            max_projects: parse_positive_usize(
                lookup(DISCOVERY_MAX_PROJECTS_ENV).as_deref(),
                DISCOVERY_MAX_PROJECTS_ENV,
                100,
            )?,
            timeout: Duration::from_millis(parse_positive_u64(
                lookup(DISCOVERY_TIMEOUT_MS_ENV).as_deref(),
                DISCOVERY_TIMEOUT_MS_ENV,
                750,
            )?),
        };
        let openspec = OpenSpecCollectionConfig::new(
            parse_positive_usize(
                lookup(OPENSPEC_MAX_CHANGES_ENV).as_deref(),
                OPENSPEC_MAX_CHANGES_ENV,
                200,
            )?,
            parse_positive_usize(
                lookup(OPENSPEC_MAX_FILE_BYTES_ENV).as_deref(),
                OPENSPEC_MAX_FILE_BYTES_ENV,
                32_768,
            )?,
            Duration::from_millis(parse_positive_u64(
                lookup(OPENSPEC_TIMEOUT_MS_ENV).as_deref(),
                OPENSPEC_TIMEOUT_MS_ENV,
                750,
            )?),
        );
        let agent_status_dir = parse_optional_absolute_path(
            lookup(AGENT_STATUS_DIR_ENV).as_deref(),
            AGENT_STATUS_DIR_ENV,
        )?;
        let agent_group = parse_optional_gid(
            lookup(AGENT_STATUS_GROUP_ENV).as_deref(),
            AGENT_STATUS_GROUP_ENV,
        )?;
        let mut agents = AgentMonitoringConfig::new(
            agent_status_dir,
            Duration::from_secs(parse_positive_u64(
                lookup(AGENT_STALE_AFTER_MS_ENV).as_deref(),
                AGENT_STALE_AFTER_MS_ENV,
                30,
            )?),
            Duration::from_secs(parse_positive_u64(
                lookup(AGENT_RETENTION_SECS_ENV).as_deref(),
                AGENT_RETENTION_SECS_ENV,
                3600,
            )?),
            parse_positive_usize(
                lookup(AGENT_MAX_RECORDS_ENV).as_deref(),
                AGENT_MAX_RECORDS_ENV,
                200,
            )?,
            parse_positive_usize(
                lookup(AGENT_MAX_FILE_BYTES_ENV).as_deref(),
                AGENT_MAX_FILE_BYTES_ENV,
                4096,
            )?,
            Duration::from_millis(parse_positive_u64(
                lookup(AGENT_TIMEOUT_MS_ENV).as_deref(),
                AGENT_TIMEOUT_MS_ENV,
                250,
            )?),
        );
        agents = agents.with_status_group_gid(agent_group);
        let bridge_group_gid = parse_optional_gid(
            lookup(WORKSPACE_METADATA_GROUP_ENV).as_deref(),
            WORKSPACE_METADATA_GROUP_ENV,
        )?;
        let publish_interval_secs = parse_positive_u64(
            lookup(PUBLISH_INTERVAL_ENV).as_deref(),
            PUBLISH_INTERVAL_ENV,
            5,
        )?;
        if !(MIN_WORKSPACE_PUBLISH_INTERVAL_SECS..=MAX_WORKSPACE_PUBLISH_INTERVAL_SECS)
            .contains(&publish_interval_secs)
        {
            return Err(ConfigError::new(format!(
                "{PUBLISH_INTERVAL_ENV} must be between {MIN_WORKSPACE_PUBLISH_INTERVAL_SECS} and {MAX_WORKSPACE_PUBLISH_INTERVAL_SECS}"
            )));
        }
        let require_isolation = parse_bool_flag(
            lookup(REQUIRE_ISOLATION_ENV).as_deref(),
            REQUIRE_ISOLATION_ENV,
        )?;
        let max_file_bytes = match lookup(MAX_FILE_BYTES_ENV).as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                let value = raw.trim().parse::<usize>().map_err(|_| {
                    ConfigError::new(format!(
                        "{MAX_FILE_BYTES_ENV} must be a positive integer, got {raw:?}"
                    ))
                })?;
                if value == 0 {
                    return Err(ConfigError::new(format!(
                        "{MAX_FILE_BYTES_ENV} must be greater than zero"
                    )));
                }
                value
            }
            _ => DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES,
        };
        if max_file_bytes > MAX_WORKSPACE_METADATA_MAX_FILE_BYTES {
            return Err(ConfigError::new(format!(
                "{MAX_FILE_BYTES_ENV} must not exceed {MAX_WORKSPACE_METADATA_MAX_FILE_BYTES}"
            )));
        }
        if project_roots
            .iter()
            .any(|root| bridge_dir == *root || bridge_dir.starts_with(root))
        {
            return Err(ConfigError::new(format!(
                "{WORKSPACE_METADATA_DIR_ENV} must not be inside a configured project root"
            )));
        }
        Ok(Self {
            project_roots,
            gitlab_hosts,
            integration_branches,
            discovery_limits,
            openspec,
            agents,
            bridge_dir,
            bridge_group_gid,
            owner_uid: effective_uid(),
            publish_interval: Duration::from_secs(publish_interval_secs),
            max_file_bytes,
            require_isolation,
        })
    }

    /// Build project discovery configuration from publisher settings.
    #[must_use]
    pub fn project_discovery(&self) -> ProjectDiscoveryConfig {
        ProjectDiscoveryConfig::new(
            self.project_roots.clone(),
            self.gitlab_hosts.clone(),
            self.discovery_limits.clone(),
        )
        .with_integration_branches(self.integration_branches.clone())
    }
}

fn parse_absolute_path(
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
            "{env_name} must be an absolute path, got {trimmed:?}"
        )));
    }
    Ok(Some(path))
}

fn parse_bool_flag(value: Option<&str>, env_name: &str) -> Result<bool, ConfigError> {
    match value.map(str::trim) {
        None | Some("") | Some("false") | Some("0") => Ok(false),
        Some("true") | Some("1") => Ok(true),
        Some(other) => Err(ConfigError::new(format!(
            "{env_name} must be true or false, got {other:?}"
        ))),
    }
}

fn parse_optional_absolute_path(
    value: Option<&str>,
    env_name: &str,
) -> Result<Option<PathBuf>, ConfigError> {
    parse_absolute_path(value, env_name)
}

fn parse_roots(value: Option<&str>) -> Result<Vec<PathBuf>, ConfigError> {
    let Some(raw) = value else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    if raw.contains('\0') {
        return Err(ConfigError::new(format!(
            "{PROJECT_ROOTS_ENV} must not contain NUL characters"
        )));
    }
    let mut roots = Vec::new();
    for entry in raw.split(':') {
        let entry = entry.trim();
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

fn parse_gitlab_hosts(value: Option<&str>) -> Result<Vec<String>, ConfigError> {
    let Some(raw) = value else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    if raw.contains('\0') {
        return Err(ConfigError::new(format!(
            "{GITLAB_HOSTS_ENV} must not contain NUL characters"
        )));
    }
    let mut hosts = Vec::new();
    for entry in raw.split(',') {
        let entry = entry.trim().to_ascii_lowercase();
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
                "{GITLAB_HOSTS_ENV} entry is invalid, got {entry:?}"
            )));
        }
        if !hosts.contains(&entry) {
            hosts.push(entry);
        }
    }
    Ok(hosts)
}

fn parse_optional_gid(value: Option<&str>, env_name: &str) -> Result<Option<u32>, ConfigError> {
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
    if trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        let gid = trimmed
            .parse::<u32>()
            .map_err(|_| ConfigError::new(format!("{env_name} contains invalid GID")))?;
        if gid == 0 {
            return Err(ConfigError::new(format!(
                "{env_name} must not use privileged group GID 0"
            )));
        }
        return Ok(Some(gid));
    }
    if !trimmed
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(ConfigError::new(format!(
            "{env_name} contains invalid group name"
        )));
    }
    let c_name = CString::new(trimmed)
        .map_err(|_| ConfigError::new(format!("{env_name} is not a valid group name")))?;
    // SAFETY: `getgrnam` reads a valid NUL-terminated string.
    let gid = unsafe {
        let entry = libc::getgrnam(c_name.as_ptr());
        if entry.is_null() {
            None
        } else {
            Some((*entry).gr_gid)
        }
    }
    .ok_or_else(|| ConfigError::new(format!("{env_name} references unknown group")))?;
    if gid == 0 {
        return Err(ConfigError::new(format!(
            "{env_name} must not use privileged group GID 0"
        )));
    }
    Ok(Some(gid))
}

fn parse_positive_usize(
    value: Option<&str>,
    env_name: &str,
    default: usize,
) -> Result<usize, ConfigError> {
    match value {
        Some(raw) if !raw.trim().is_empty() => {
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
        _ => Ok(default),
    }
}

fn parse_positive_u64(
    value: Option<&str>,
    env_name: &str,
    default: u64,
) -> Result<u64, ConfigError> {
    match value {
        Some(raw) if !raw.trim().is_empty() => {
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
        _ => Ok(default),
    }
}

/// Collect one bounded snapshot using shared collection logic.
#[must_use]
pub fn collect_snapshot(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
) -> WorkspaceMetadataFile {
    let discovery = config.project_discovery();
    let projects = match collect_projects_outcome_at(&discovery, now_unix_ms) {
        Ok(outcome) => domain_from_outcome(outcome.snapshot, outcome.partial),
        Err(_) => unavailable_domain("project discovery failed"),
    };
    let openspec = match collect_openspec_outcome_at(&config.openspec, &discovery, now_unix_ms) {
        Ok(outcome) => domain_from_outcome(outcome.snapshot, outcome.partial),
        Err(_) => unavailable_domain("OpenSpec collection failed"),
    };
    let agents = match collect_agents_outcome_at(&config.agents, &discovery, now_unix_ms) {
        Ok(outcome) => {
            let mut domain = domain_from_outcome(outcome.snapshot, outcome.partial);
            if let Some(snapshot) = domain.snapshot.as_ref() {
                let pi_status = snapshot
                    .integrations
                    .iter()
                    .find(|integration| {
                        integration.kind
                            == moto_dev_center_core::AgentIntegrationKind::PiProjectStatusBridge
                    })
                    .map(|integration| integration.status);
                match pi_status {
                    Some(moto_dev_center_core::AgentIntegrationStatus::Active) => {}
                    Some(moto_dev_center_core::AgentIntegrationStatus::Disabled) => {
                        domain.status = WorkspaceDomainStatus::Partial;
                        domain.error = Some(sanitize_reason(
                            "Pi status bridge disabled; only opted-in projects can report agents"
                                .to_owned(),
                        ));
                    }
                    Some(moto_dev_center_core::AgentIntegrationStatus::Unavailable) => {
                        domain.status = WorkspaceDomainStatus::Partial;
                        domain.error = Some(sanitize_reason(
                            "Pi status bridge unavailable; opted-in agents are not visible"
                                .to_owned(),
                        ));
                    }
                    Some(moto_dev_center_core::AgentIntegrationStatus::Unsupported) | None => {
                        domain.status = WorkspaceDomainStatus::Partial;
                        domain.error = Some(sanitize_reason(
                            "Pi status bridge not reported; agents cannot be determined".to_owned(),
                        ));
                    }
                }
            }
            domain
        }
        Err(_) => unavailable_domain("agent metadata collection failed"),
    };
    let mut file = WorkspaceMetadataFile {
        schema_version: WORKSPACE_METADATA_SCHEMA_VERSION,
        publisher_version: env!("CARGO_PKG_VERSION").to_owned(),
        sequence,
        published_at_unix_ms: now_unix_ms,
        collected_at_unix_ms: now_unix_ms,
        domains: WorkspaceMetadataDomains {
            projects,
            openspec,
            agents,
        },
    };
    trim_to_max_bytes(&mut file, config.max_file_bytes);
    file
}

fn domain_from_outcome<T>(snapshot: T, partial: bool) -> WorkspaceDomainSnapshot<T> {
    let status = if partial {
        WorkspaceDomainStatus::Partial
    } else {
        WorkspaceDomainStatus::Available
    };
    WorkspaceDomainSnapshot {
        status,
        snapshot: Some(snapshot),
        error: None,
        truncated: partial,
    }
}

fn unavailable_domain<T>(reason: &str) -> WorkspaceDomainSnapshot<T> {
    WorkspaceDomainSnapshot {
        status: WorkspaceDomainStatus::Unavailable,
        snapshot: None,
        error: Some(sanitize_reason(reason.to_owned())),
        truncated: false,
    }
}

fn trim_to_max_bytes(file: &mut WorkspaceMetadataFile, max_file_bytes: usize) {
    if serialized_len(file) <= max_file_bytes {
        return;
    }
    loop {
        if serialized_len(file) <= max_file_bytes {
            break;
        }
        if let Some(snapshot) = file.domains.agents.snapshot.as_mut() {
            if snapshot.agents.pop().is_some() {
                snapshot.truncated = true;
                file.domains.agents.truncated = true;
                file.domains.agents.status = WorkspaceDomainStatus::Partial;
                continue;
            }
        }
        if let Some(snapshot) = file.domains.openspec.snapshot.as_mut() {
            if snapshot.changes.pop().is_some() {
                snapshot.truncated = true;
                file.domains.openspec.truncated = true;
                file.domains.openspec.status = WorkspaceDomainStatus::Partial;
                continue;
            }
        }
        if let Some(snapshot) = file.domains.projects.snapshot.as_mut() {
            let removed_worktree = snapshot
                .projects
                .last_mut()
                .and_then(|project| project.worktrees.pop())
                .is_some();
            if removed_worktree {
                snapshot.truncated = true;
                file.domains.projects.truncated = true;
                file.domains.projects.status = WorkspaceDomainStatus::Partial;
                continue;
            }
            if snapshot.projects.pop().is_some() {
                snapshot.truncated = true;
                file.domains.projects.truncated = true;
                file.domains.projects.status = WorkspaceDomainStatus::Partial;
                continue;
            }
        }
        // Final fallback: publish only the bounded envelope if even minimal
        // domain snapshots exceed a very small configured limit.
        if file.domains.projects.snapshot.is_some() {
            file.domains.projects = unavailable_domain("snapshot size limit exceeded");
            continue;
        }
        if file.domains.openspec.snapshot.is_some() {
            file.domains.openspec = unavailable_domain("snapshot size limit exceeded");
            continue;
        }
        if file.domains.agents.snapshot.is_some() {
            file.domains.agents = unavailable_domain("snapshot size limit exceeded");
            continue;
        }
        break;
    }
}

fn serialized_len(file: &WorkspaceMetadataFile) -> usize {
    serde_json::to_vec(file).map_or(usize::MAX, |bytes| bytes.len())
}

/// Result of one publish cycle used by logs/tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    /// Sequence number published.
    pub sequence: u64,
    /// Environment provenance published.
    pub environment: moto_dev_center_core::CollectionEnvironment,
    /// Whether any domain was partial/truncated.
    pub partial: bool,
    /// Whether any domain was unavailable.
    pub unavailable: bool,
    /// Project count.
    pub projects: usize,
    /// OpenSpec change count.
    pub openspec_changes: usize,
    /// Agent count.
    pub agents: usize,
}

impl PublishOutcome {
    /// Build outcome from a collected file.
    #[must_use]
    pub fn from_file(file: &WorkspaceMetadataFile) -> Self {
        Self {
            sequence: file.sequence,
            environment: detect_current_environment(),
            partial: [
                &file.domains.projects.status,
                &file.domains.openspec.status,
                &file.domains.agents.status,
            ]
            .iter()
            .any(|status| **status != WorkspaceDomainStatus::Available),
            unavailable: [
                &file.domains.projects.status,
                &file.domains.openspec.status,
                &file.domains.agents.status,
            ]
            .iter()
            .any(|status| **status == WorkspaceDomainStatus::Unavailable),
            projects: file
                .domains
                .projects
                .snapshot
                .as_ref()
                .map_or(0, |snapshot| snapshot.projects.len()),
            openspec_changes: file
                .domains
                .openspec
                .snapshot
                .as_ref()
                .map_or(0, |snapshot| snapshot.changes.len()),
            agents: file
                .domains
                .agents
                .snapshot
                .as_ref()
                .map_or(0, |snapshot| snapshot.agents.len()),
        }
    }
}

/// Collect and atomically publish one snapshot, returning metadata for logs.
pub fn publish_once(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
) -> Result<PublishOutcome, String> {
    let file = collect_snapshot(config, sequence, now_unix_ms);
    write_snapshot_atomic(
        &config.bridge_dir,
        &file,
        config.bridge_group_gid,
        config.owner_uid,
    )
    .map_err(|error| error.to_string())?;
    Ok(PublishOutcome::from_file(&file))
}

/// Current time in milliseconds since Unix epoch.
#[must_use]
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "moto-publisher-test-{}-{}-{label}",
                std::process::id(),
                id
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
                .expect("restrict temp dir");
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn run_git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .expect("run git fixture command");
        assert!(status.success(), "git fixture command failed: {args:?}");
    }

    fn init_repo(dir: &Path) {
        fs::create_dir_all(dir).expect("create repo dir");
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["config", "user.email", "fixture@example.invalid"]);
        run_git(dir, &["config", "user.name", "Fixture"]);
        fs::write(dir.join("README.md"), "fixture\n").expect("write readme");
        fs::write(dir.join(".env"), "SECRET_TOKEN=super-secret-value\n").expect("write env");
        run_git(dir, &["add", "README.md", ".env"]);
        run_git(dir, &["commit", "-q", "-m", "init"]);
        run_git(
            dir,
            &[
                "remote",
                "add",
                "origin",
                "https://user:super-secret-token@github.com/example/repo.git",
            ],
        );
        let change = dir.join("openspec/changes/add-demo");
        fs::create_dir_all(&change).expect("create openspec change");
        fs::write(change.join("proposal.md"), "private proposal text\n").expect("proposal");
        fs::write(change.join("tasks.md"), "- [x] one\n- [ ] two\n").expect("tasks");
    }

    fn base_config(root: &Path, bridge: &Path) -> PublisherConfig {
        let mut config = PublisherConfig::from_lookup(|name| match name {
            WORKSPACE_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            PROJECT_ROOTS_ENV => Some(root.to_string_lossy().into_owned()),
            GITLAB_HOSTS_ENV => Some("gitlab.internal:8443".to_owned()),
            _ => None,
        })
        .expect("valid publisher config");
        config.owner_uid = moto_dev_center_workspace::bridge::effective_uid();
        config
    }

    #[test]
    fn config_validates_paths_intervals_and_rejects_bridge_inside_project_root() {
        let root = TempDir::new("config");
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let project = root.path().join("projects");
        fs::create_dir(&project).unwrap();
        let config = PublisherConfig::from_lookup(|name| match name {
            WORKSPACE_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            PROJECT_ROOTS_ENV => Some(project.to_string_lossy().into_owned()),
            PUBLISH_INTERVAL_ENV => Some("5".to_owned()),
            _ => None,
        })
        .expect("valid config");
        assert_eq!(config.project_roots.len(), 1);
        assert_eq!(config.publish_interval, Duration::from_secs(5));
        assert_eq!(
            config.max_file_bytes,
            DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES
        );

        let with_override = PublisherConfig::from_lookup(|name| match name {
            WORKSPACE_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            PROJECT_ROOTS_ENV => Some(project.to_string_lossy().into_owned()),
            INTEGRATION_BRANCHES_ENV => Some(format!(
                "{}=develop",
                project.join("repo").to_string_lossy()
            )),
            _ => None,
        })
        .expect("valid integration override");
        assert_eq!(with_override.integration_branches.len(), 1);
        assert_eq!(with_override.integration_branches[0].branch, "develop");

        for (key, value) in [
            (PROJECT_ROOTS_ENV, "relative/path"),
            (PUBLISH_INTERVAL_ENV, "0"),
            (PUBLISH_INTERVAL_ENV, "999"),
            (MAX_FILE_BYTES_ENV, "5000000"),
            (GITLAB_HOSTS_ENV, "https://gitlab.example"),
            (INTEGRATION_BRANCHES_ENV, "relative/path=develop"),
            (INTEGRATION_BRANCHES_ENV, "/tmp/repo=bad branch"),
        ] {
            let err = PublisherConfig::from_lookup(|name| {
                if name == key {
                    Some(value.to_owned())
                } else if name == WORKSPACE_METADATA_DIR_ENV {
                    Some(bridge.to_string_lossy().into_owned())
                } else if name == PROJECT_ROOTS_ENV {
                    Some(project.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .expect_err("invalid config rejected");
            assert!(err.to_string().contains(key));
        }
        let isolated = PublisherConfig::from_lookup(|name| match name {
            WORKSPACE_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            PROJECT_ROOTS_ENV => Some(project.to_string_lossy().into_owned()),
            REQUIRE_ISOLATION_ENV => Some("true".to_owned()),
            _ => None,
        })
        .expect("isolation flag accepted");
        assert!(isolated.require_isolation);
        assert!(
            PublisherConfig::from_lookup(|name| match name {
                WORKSPACE_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
                REQUIRE_ISOLATION_ENV => Some("maybe".to_owned()),
                _ => None,
            })
            .is_err()
        );
        let inside = project.join("bridge");
        fs::create_dir(&inside).unwrap();
        let err = PublisherConfig::from_lookup(|name| match name {
            WORKSPACE_METADATA_DIR_ENV => Some(inside.to_string_lossy().into_owned()),
            PROJECT_ROOTS_ENV => Some(project.to_string_lossy().into_owned()),
            _ => None,
        })
        .expect_err("bridge inside repo root rejected");
        assert!(err.to_string().contains(WORKSPACE_METADATA_DIR_ENV));
    }

    #[test]
    fn publisher_discovers_projects_worktrees_providers_and_sanitizes_output() {
        let root = TempDir::new("discover");
        let projects = root.path().join("projects");
        let repo = projects.join("repo");
        init_repo(&repo);
        let linked = projects.join("linked");
        run_git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                linked.to_str().unwrap(),
            ],
        );
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let status_dir = root.path().join("agent-status");
        fs::create_dir(&status_dir).unwrap();
        fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o700)).unwrap();
        let canonical_repo = fs::canonicalize(&repo).unwrap();
        let record = serde_json::json!({
            "schema_version": 1,
            "agent_type": "pi",
            "session_id": "session-1",
            "workspace_path": canonical_repo.to_string_lossy(),
            "state": "working",
            "status_updated_at_unix_ms": 1_000,
            "heartbeat_unix_ms": 1_000,
        });
        fs::write(status_dir.join("pi-session.json"), record.to_string()).unwrap();

        let mut config = base_config(&projects, &bridge);
        config.agents.status_dir = Some(status_dir);
        config.publish_interval = Duration::from_secs(5);
        let file = collect_snapshot(&config, 1, 1_000);
        file.validate().expect("snapshot validates");
        assert_eq!(file.schema_version, WORKSPACE_METADATA_SCHEMA_VERSION);
        let serialized = serde_json::to_string(&file).unwrap();
        let projects_snapshot = file
            .domains
            .projects
            .snapshot
            .as_ref()
            .expect("projects present");
        assert_eq!(projects_snapshot.projects.len(), 1);
        let project = &projects_snapshot.projects[0];
        assert_eq!(project.worktrees.len(), 1);
        let lifecycle = project.worktrees[0]
            .lifecycle
            .as_ref()
            .expect("publisher includes additive lifecycle metadata");
        assert_eq!(lifecycle.integration_branch.as_deref(), Some("main"));
        assert_eq!(
            lifecycle.merge_state,
            moto_dev_center_core::WorktreeMergeState::Merged
        );
        assert_eq!(
            lifecycle.unpushed_state,
            moto_dev_center_core::WorktreeUnpushedState::Unknown
        );
        let mut legacy = serde_json::to_value(&file).expect("serialize extended snapshot");
        legacy["domains"]["projects"]["snapshot"]["projects"][0]["worktrees"][0]
            .as_object_mut()
            .expect("worktree object")
            .remove("lifecycle");
        let legacy: WorkspaceMetadataFile =
            serde_json::from_value(legacy).expect("legacy schema-v1 snapshot remains compatible");
        legacy.validate().expect("legacy snapshot validates");
        assert!(
            legacy.domains.projects.snapshot.as_ref().unwrap().projects[0].worktrees[0]
                .lifecycle
                .is_none()
        );
        assert_eq!(
            project.remote.provider,
            moto_dev_center_core::RemoteProvider::Github
        );
        assert!(!serialized.contains("super-secret"));
        assert!(!serialized.contains("user:"));
        assert!(!serialized.contains("private proposal"));
        assert!(!serialized.contains("SECRET_TOKEN"));
        let openspec = file
            .domains
            .openspec
            .snapshot
            .as_ref()
            .expect("openspec present");
        assert_eq!(openspec.changes.len(), 1);
        assert_eq!(openspec.changes[0].completed_tasks, 1);
        let agents = file
            .domains
            .agents
            .snapshot
            .as_ref()
            .expect("agents present");
        assert_eq!(agents.agents.len(), 1);
        assert_eq!(
            agents.agents[0].workspace.match_kind,
            moto_dev_center_core::AgentWorkspaceMatch::Project
        );
    }

    #[test]
    fn publishes_multiple_participating_pi_projects_and_marks_uninstrumented_partial() {
        let root = TempDir::new("pi-multi");
        let projects = root.path().join("projects");
        let alpha = projects.join("alpha");
        let beta = projects.join("beta");
        init_repo(&alpha);
        init_repo(&beta);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let status_dir = root.path().join("agent-status");
        fs::create_dir(&status_dir).unwrap();
        fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o700)).unwrap();
        let now = 1_000_000;
        for (index, repo) in [&alpha, &beta].into_iter().enumerate() {
            let canonical = fs::canonicalize(repo).unwrap();
            let record = serde_json::json!({
                "schema_version": 1,
                "agent_type": "pi",
                "session_id": format!("session-{index}"),
                "workspace_path": canonical.to_string_lossy(),
                "state": "working",
                "status_updated_at_unix_ms": now,
                "heartbeat_unix_ms": now,
            });
            fs::write(
                status_dir.join(format!("pi-session-{index}.json")),
                record.to_string(),
            )
            .unwrap();
        }
        let mut config = base_config(&projects, &bridge);
        config.agents.status_dir = Some(status_dir.clone());
        let file = collect_snapshot(&config, 1, now);
        file.validate().unwrap();
        assert_eq!(file.domains.agents.status, WorkspaceDomainStatus::Available);
        let agents = file.domains.agents.snapshot.as_ref().unwrap();
        assert_eq!(agents.agents.len(), 2);
        let names: Vec<_> = agents
            .agents
            .iter()
            .filter_map(|agent| agent.workspace.project_name.as_deref())
            .collect();
        assert!(names.contains(&"alpha"));
        assert!(names.contains(&"beta"));

        config.agents.status_dir = None;
        let no_bridge = collect_snapshot(&config, 2, now);
        no_bridge.validate().unwrap();
        assert_eq!(
            no_bridge.domains.agents.status,
            WorkspaceDomainStatus::Partial
        );
        assert!(
            no_bridge
                .domains
                .agents
                .error
                .as_deref()
                .unwrap_or("")
                .contains("Pi status bridge disabled")
        );
        let agents = no_bridge.domains.agents.snapshot.as_ref().unwrap();
        let pi = agents
            .integrations
            .iter()
            .find(|integration| {
                integration.kind
                    == moto_dev_center_core::AgentIntegrationKind::PiProjectStatusBridge
            })
            .unwrap();
        assert_eq!(
            pi.status,
            moto_dev_center_core::AgentIntegrationStatus::Disabled
        );
    }

    #[test]
    fn publication_is_atomic_restricted_and_bounded() {
        let root = TempDir::new("publish");
        let projects = root.path().join("projects");
        let repo = projects.join("repo");
        init_repo(&repo);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let config = base_config(&projects, &bridge);
        let outcome = publish_once(&config, 1, 1_000).expect("publish succeeds");
        assert_eq!(outcome.projects, 1);
        let snapshot_path = bridge.join(moto_dev_center_workspace::bridge::SNAPSHOT_FILE_NAME);
        let metadata = fs::symlink_metadata(&snapshot_path).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        let entries: Vec<_> = fs::read_dir(&bridge)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1);
        let parsed = moto_dev_center_workspace::bridge::read_validated_snapshot(
            &bridge,
            &moto_dev_center_workspace::bridge::BridgeAccess {
                group_gid: None,
                owner_uid: Some(moto_dev_center_workspace::bridge::effective_uid()),
                max_file_bytes: 262_144,
            },
        )
        .expect("snapshot reads back");
        assert_eq!(parsed.sequence, 1);

        // Oversized configured bound trims deterministically and keeps validity.
        let mut small = config.clone();
        small.max_file_bytes = 900;
        let trimmed = collect_snapshot(&small, 2, 2_000);
        trimmed.validate().expect("trimmed snapshot validates");
        assert!(serde_json::to_vec(&trimmed).unwrap().len() <= small.max_file_bytes);
        assert!(
            trimmed.domains.projects.truncated
                || trimmed.domains.openspec.truncated
                || trimmed.domains.agents.truncated
                || trimmed.domains.projects.snapshot.is_none()
        );
    }

    #[test]
    fn unsafe_output_directories_are_rejected() {
        let root = TempDir::new("unsafe");
        let projects = root.path().join("projects");
        let repo = projects.join("repo");
        init_repo(&repo);
        let good = root.path().join("bridge");
        fs::create_dir(&good).unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            moto_dev_center_workspace::bridge::validate_publisher_directory(
                &good,
                None,
                moto_dev_center_workspace::bridge::effective_uid()
            )
            .is_err()
        );
        fs::set_permissions(&good, fs::Permissions::from_mode(0o700)).unwrap();
        let link = root.path().join("bridge-link");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        assert!(
            moto_dev_center_workspace::bridge::validate_publisher_directory(
                &link,
                None,
                moto_dev_center_workspace::bridge::effective_uid()
            )
            .is_err()
        );
        assert!(
            moto_dev_center_workspace::bridge::validate_publisher_directory(
                Path::new("/home/moto/example"),
                None,
                moto_dev_center_workspace::bridge::effective_uid()
            )
            .is_err()
        );
        assert!(
            moto_dev_center_workspace::bridge::validate_publisher_directory(
                &root.path().join("missing"),
                None,
                moto_dev_center_workspace::bridge::effective_uid()
            )
            .is_err()
        );
    }
}

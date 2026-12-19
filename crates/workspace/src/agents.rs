//! Read-only collection of agent lifecycle metadata from the restricted bridge directory.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch,
    ProjectDiscoverySnapshot,
};
use serde::Deserialize;

use crate::discovery::{ProjectDiscoveryConfig, collect_projects};
use crate::environment::detect_current_environment;
use crate::limits::{
    DEFAULT_AGENT_MAX_FILE_BYTES, DEFAULT_AGENT_MAX_RECORDS, DEFAULT_AGENT_RETENTION_SECS,
    DEFAULT_AGENT_STALE_AFTER_SECS, DEFAULT_AGENT_TIMEOUT_MS,
};

const MAX_AGENT_TYPE_LEN: usize = 64;
const MAX_SESSION_ID_LEN: usize = 512;
const MAX_WORKSPACE_PATH_LEN: usize = 4096;

/// Configuration controlling read-only agent status collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMonitoringConfig {
    /// Optional restricted bridge directory; unset disables agent monitoring.
    pub status_dir: Option<PathBuf>,
    /// Optional restricted production bridge group GID.
    pub status_group_gid: Option<u32>,
    /// Heartbeat age after which active agents become stale.
    pub stale_after: Duration,
    /// Age after which agent records are omitted.
    pub retention: Duration,
    /// Maximum number of regular files processed per request.
    pub max_records: usize,
    /// Maximum accepted metadata file size in bytes.
    pub max_file_bytes: usize,
    /// Total scan time budget.
    pub timeout: Duration,
}

impl Default for AgentMonitoringConfig {
    fn default() -> Self {
        Self {
            status_dir: None,
            status_group_gid: None,
            stale_after: Duration::from_secs(DEFAULT_AGENT_STALE_AFTER_SECS),
            retention: Duration::from_secs(DEFAULT_AGENT_RETENTION_SECS),
            max_records: DEFAULT_AGENT_MAX_RECORDS,
            max_file_bytes: DEFAULT_AGENT_MAX_FILE_BYTES,
            timeout: Duration::from_millis(DEFAULT_AGENT_TIMEOUT_MS),
        }
    }
}

impl AgentMonitoringConfig {
    /// Build an explicit agent monitoring configuration.
    #[must_use]
    pub fn new(
        status_dir: Option<PathBuf>,
        stale_after: Duration,
        retention: Duration,
        max_records: usize,
        max_file_bytes: usize,
        timeout: Duration,
    ) -> Self {
        Self {
            status_dir,
            status_group_gid: None,
            stale_after,
            retention,
            max_records,
            max_file_bytes,
            timeout,
        }
    }

    /// Enable restricted production group bridge mode for the configured GID.
    #[must_use]
    pub fn with_status_group_gid(mut self, group_gid: Option<u32>) -> Self {
        self.status_group_gid = group_gid;
        self
    }
}

/// Error returned when agent monitoring cannot produce a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMonitoringError {
    message: String,
}

impl AgentMonitoringError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for AgentMonitoringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AgentMonitoringError {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAgentRecord {
    schema_version: u32,
    agent_type: String,
    session_id: String,
    workspace_path: String,
    state: String,
    status_updated_at_unix_ms: u64,
    heartbeat_unix_ms: u64,
}

#[derive(Debug, Clone)]
struct ValidatedRecord {
    agent_type: String,
    session_id: String,
    workspace_path: String,
    reported_state: AgentState,
    status_updated_at_unix_ms: u64,
    heartbeat_unix_ms: u64,
}

#[derive(Debug, Clone)]
struct Association {
    match_kind: AgentWorkspaceMatch,
    project_name: Option<String>,
    project_path: Option<String>,
    worktree_path: Option<String>,
    branch: Option<String>,
}

enum BoundedRead {
    Bytes(Vec<u8>),
    TooLarge,
    Skipped,
}

/// Collect an agent monitoring outcome including a partial indicator for publishers.
pub fn collect_agents_outcome(
    config: &AgentMonitoringConfig,
    project_discovery: &ProjectDiscoveryConfig,
) -> Result<crate::CollectionOutcome<AgentMonitoringSnapshot>, AgentMonitoringError> {
    let snapshot = collect_agents(config, project_discovery)?;
    let partial = snapshot.truncated;
    Ok(crate::CollectionOutcome { snapshot, partial })
}

/// Collect an agent monitoring outcome at an explicit collection time.
pub fn collect_agents_outcome_at(
    config: &AgentMonitoringConfig,
    project_discovery: &ProjectDiscoveryConfig,
    now_unix_ms: u64,
) -> Result<crate::CollectionOutcome<AgentMonitoringSnapshot>, AgentMonitoringError> {
    let snapshot = collect_agents_at(config, project_discovery, now_unix_ms)?;
    let partial = snapshot.truncated;
    Ok(crate::CollectionOutcome { snapshot, partial })
}

/// Collect an agent monitoring snapshot using the current system time.
pub fn collect_agents(
    config: &AgentMonitoringConfig,
    project_discovery: &ProjectDiscoveryConfig,
) -> Result<AgentMonitoringSnapshot, AgentMonitoringError> {
    let now_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    collect_agents_at(config, project_discovery, now_unix_ms)
}

/// Collect an agent monitoring snapshot at an explicit time, for deterministic tests.
pub fn collect_agents_at(
    config: &AgentMonitoringConfig,
    project_discovery: &ProjectDiscoveryConfig,
    now_unix_ms: u64,
) -> Result<AgentMonitoringSnapshot, AgentMonitoringError> {
    let (pi_status, records, truncated) = scan_bridge_records(config, now_unix_ms)?;

    let mut agents = Vec::new();
    if !records.is_empty() {
        let projects = collect_projects(project_discovery).map_err(|error| {
            AgentMonitoringError::new(format!(
                "project discovery for agent association failed: {error}"
            ))
        })?;
        let associations = build_association_map(&projects);
        let stale_ms = duration_millis(config.stale_after);
        let retention_ms = duration_millis(config.retention);

        for record in records {
            let age_ms = now_unix_ms.saturating_sub(record.heartbeat_unix_ms);
            if age_ms > retention_ms {
                continue;
            }
            let effective_state = effective_state(record.reported_state, age_ms, stale_ms);
            let workspace = associations.get(&record.workspace_path).map_or_else(
                || AgentWorkspaceAssociation {
                    workspace_path: record.workspace_path.clone(),
                    match_kind: AgentWorkspaceMatch::Unmatched,
                    project_name: None,
                    project_path: None,
                    worktree_path: None,
                    branch: None,
                },
                |association| AgentWorkspaceAssociation {
                    workspace_path: record.workspace_path.clone(),
                    match_kind: association.match_kind,
                    project_name: association.project_name.clone(),
                    project_path: association.project_path.clone(),
                    worktree_path: association.worktree_path.clone(),
                    branch: association.branch.clone(),
                },
            );
            agents.push(AgentRecord {
                agent_type: record.agent_type,
                session_id: record.session_id,
                reported_state: record.reported_state,
                state: effective_state,
                status_updated_at_unix_ms: record.status_updated_at_unix_ms,
                heartbeat_unix_ms: record.heartbeat_unix_ms,
                workspace,
            });
        }
    }

    agents.sort_by(|left, right| {
        left.workspace
            .workspace_path
            .cmp(&right.workspace.workspace_path)
            .then_with(|| left.agent_type.cmp(&right.agent_type))
            .then_with(|| left.session_id.cmp(&right.session_id))
    });

    Ok(AgentMonitoringSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment: detect_current_environment(),
        stale_after_seconds: config.stale_after.as_secs(),
        retention_seconds: config.retention.as_secs(),
        integrations: vec![
            AgentIntegration {
                kind: AgentIntegrationKind::PiProjectStatusBridge,
                status: pi_status,
            },
            AgentIntegration {
                kind: AgentIntegrationKind::WorkmuxNativeStatus,
                status: AgentIntegrationStatus::Unsupported,
            },
        ],
        agents,
        truncated,
    })
}

fn scan_bridge_records(
    config: &AgentMonitoringConfig,
    now_unix_ms: u64,
) -> Result<(AgentIntegrationStatus, Vec<ValidatedRecord>, bool), AgentMonitoringError> {
    let Some(status_dir) = config.status_dir.as_deref() else {
        return Ok((AgentIntegrationStatus::Disabled, Vec::new(), false));
    };

    let metadata = match fs::symlink_metadata(status_dir) {
        Ok(metadata) => metadata,
        Err(_) => return Ok((AgentIntegrationStatus::Unavailable, Vec::new(), false)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Ok((AgentIntegrationStatus::Unavailable, Vec::new(), false));
    }
    if let Some(expected_gid) = config.status_group_gid {
        let mode = metadata.permissions().mode() & 0o7777;
        if mode != 0o750 || metadata.gid() != expected_gid {
            return Ok((AgentIntegrationStatus::Unavailable, Vec::new(), false));
        }
    } else if (metadata.permissions().mode() & 0o7777) != 0o700 {
        return Ok((AgentIntegrationStatus::Unavailable, Vec::new(), false));
    }

    let entries = match fs::read_dir(status_dir) {
        Ok(entries) => entries,
        Err(_) => return Ok((AgentIntegrationStatus::Unavailable, Vec::new(), false)),
    };

    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        paths.push(path);
    }
    paths.sort();

    let deadline = Instant::now() + config.timeout;
    let mut records: BTreeMap<(String, String), ValidatedRecord> = BTreeMap::new();
    let mut truncated = false;
    let mut processed = 0_usize;

    for path in paths {
        if Instant::now() >= deadline || processed >= config.max_records {
            truncated = true;
            break;
        }
        processed = processed.saturating_add(1);

        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        if metadata.len() > config.max_file_bytes as u64 {
            truncated = true;
            continue;
        }
        if let Some(expected_gid) = config.status_group_gid {
            let mode = metadata.permissions().mode() & 0o7777;
            if mode != 0o640 || metadata.gid() != expected_gid {
                continue;
            }
        }

        let bytes = match read_bounded_file(&path, config.max_file_bytes) {
            BoundedRead::Bytes(bytes) => bytes,
            BoundedRead::TooLarge => {
                truncated = true;
                continue;
            }
            BoundedRead::Skipped => continue,
        };
        let Ok(raw) = serde_json::from_slice::<RawAgentRecord>(&bytes) else {
            tracing::debug!("skipping invalid agent status record");
            continue;
        };
        let Some(record) = validate_record(raw, now_unix_ms, config) else {
            tracing::debug!("skipping out-of-policy agent status record");
            continue;
        };
        let key = (record.agent_type.clone(), record.session_id.clone());
        match records.get(&key) {
            Some(existing) if existing.heartbeat_unix_ms >= record.heartbeat_unix_ms => {}
            _ => {
                records.insert(key, record);
            }
        }
    }

    Ok((
        AgentIntegrationStatus::Active,
        records.into_values().collect(),
        truncated,
    ))
}

fn read_bounded_file(path: &Path, max_bytes: usize) -> BoundedRead {
    let Ok(file) = File::open(path) else {
        return BoundedRead::Skipped;
    };
    let mut limited = file.take(max_bytes as u64 + 1);
    let mut bytes = Vec::new();
    if limited.read_to_end(&mut bytes).is_err() {
        return BoundedRead::Skipped;
    }
    if bytes.len() > max_bytes {
        BoundedRead::TooLarge
    } else {
        BoundedRead::Bytes(bytes)
    }
}

fn validate_record(
    raw: RawAgentRecord,
    _now_unix_ms: u64,
    _config: &AgentMonitoringConfig,
) -> Option<ValidatedRecord> {
    if raw.schema_version != 1 {
        return None;
    }
    if !valid_identifier(&raw.agent_type, MAX_AGENT_TYPE_LEN)
        || !valid_identifier(&raw.session_id, MAX_SESSION_ID_LEN)
    {
        return None;
    }
    if raw.workspace_path.is_empty()
        || raw.workspace_path.len() > MAX_WORKSPACE_PATH_LEN
        || raw.workspace_path.contains('\0')
        || !Path::new(&raw.workspace_path).is_absolute()
    {
        return None;
    }
    if raw.heartbeat_unix_ms == 0 || raw.status_updated_at_unix_ms == 0 {
        return None;
    }

    let reported_state = if raw.agent_type == "pi" {
        parse_bridge_state(&raw.state).unwrap_or(AgentState::Unknown)
    } else {
        AgentState::Unknown
    };

    Some(ValidatedRecord {
        agent_type: raw.agent_type,
        session_id: raw.session_id,
        workspace_path: raw.workspace_path,
        reported_state,
        status_updated_at_unix_ms: raw.status_updated_at_unix_ms,
        heartbeat_unix_ms: raw.heartbeat_unix_ms,
    })
}

fn valid_identifier(value: &str, max_len: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max_len && !value.chars().any(|ch| ch.is_control())
}

fn parse_bridge_state(value: &str) -> Option<AgentState> {
    match value {
        "working" => Some(AgentState::Working),
        "idle" => Some(AgentState::Idle),
        "waiting" => Some(AgentState::Waiting),
        "completed" => Some(AgentState::Completed),
        "error" => Some(AgentState::Error),
        "unknown" => Some(AgentState::Unknown),
        _ => None,
    }
}

fn effective_state(reported: AgentState, age_ms: u64, stale_ms: u64) -> AgentState {
    match reported {
        AgentState::Working | AgentState::Idle | AgentState::Waiting if age_ms > stale_ms => {
            AgentState::Stale
        }
        other => other,
    }
}

fn build_association_map(snapshot: &ProjectDiscoverySnapshot) -> HashMap<String, Association> {
    let mut map = HashMap::new();
    for project in &snapshot.projects {
        map.insert(
            project.path.clone(),
            Association {
                match_kind: AgentWorkspaceMatch::Project,
                project_name: Some(project.name.clone()),
                project_path: Some(project.path.clone()),
                worktree_path: None,
                branch: project.branch.clone(),
            },
        );
        for worktree in &project.worktrees {
            map.insert(
                worktree.path.clone(),
                Association {
                    match_kind: AgentWorkspaceMatch::Worktree,
                    project_name: Some(project.name.clone()),
                    project_path: Some(project.path.clone()),
                    worktree_path: Some(worktree.path.clone()),
                    branch: worktree.branch.clone(),
                },
            );
        }
    }
    map
}

fn duration_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_reported_states_and_unknown_values() {
        assert_eq!(parse_bridge_state("working"), Some(AgentState::Working));
        assert_eq!(parse_bridge_state("idle"), Some(AgentState::Idle));
        assert_eq!(parse_bridge_state("waiting"), Some(AgentState::Waiting));
        assert_eq!(parse_bridge_state("completed"), Some(AgentState::Completed));
        assert_eq!(parse_bridge_state("error"), Some(AgentState::Error));
        assert_eq!(parse_bridge_state("unknown"), Some(AgentState::Unknown));
        assert_eq!(parse_bridge_state("stale"), None);
        assert_eq!(parse_bridge_state("bogus"), None);
    }

    #[test]
    fn derives_stale_only_for_active_states_past_threshold() {
        assert_eq!(
            effective_state(AgentState::Working, 30_000, 30_000),
            AgentState::Working
        );
        assert_eq!(
            effective_state(AgentState::Working, 30_001, 30_000),
            AgentState::Stale
        );
        assert_eq!(
            effective_state(AgentState::Idle, 60_000, 30_000),
            AgentState::Stale
        );
        assert_eq!(
            effective_state(AgentState::Waiting, 60_000, 30_000),
            AgentState::Stale
        );
        assert_eq!(
            effective_state(AgentState::Completed, 60_000, 30_000),
            AgentState::Completed
        );
        assert_eq!(
            effective_state(AgentState::Error, 60_000, 30_000),
            AgentState::Error
        );
        assert_eq!(
            effective_state(AgentState::Unknown, 60_000, 30_000),
            AgentState::Unknown
        );
    }

    #[test]
    fn validates_schema_fields_and_unsupported_agent_types() {
        let config = AgentMonitoringConfig::default();
        let base = || RawAgentRecord {
            schema_version: 1,
            agent_type: "pi".to_owned(),
            session_id: "session-1".to_owned(),
            workspace_path: "/tmp/workspace".to_owned(),
            state: "working".to_owned(),
            status_updated_at_unix_ms: 1_000,
            heartbeat_unix_ms: 1_000,
        };
        assert_eq!(
            validate_record(base(), 1_000, &config)
                .expect("valid record")
                .reported_state,
            AgentState::Working
        );

        let mut unsupported = base();
        unsupported.agent_type = "mystery-agent".to_owned();
        assert_eq!(
            validate_record(unsupported, 1_000, &config)
                .expect("unsupported type remains represented")
                .reported_state,
            AgentState::Unknown
        );

        let mut relative = base();
        relative.workspace_path = "relative/path".to_owned();
        assert!(validate_record(relative, 1_000, &config).is_none());

        let mut unknown_field = base();
        unknown_field.session_id = " ".to_owned();
        assert!(validate_record(unknown_field, 1_000, &config).is_none());
    }
}

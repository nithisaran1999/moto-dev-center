//! Collector protocol v1 request parsing, response encoding, and bounded reads.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    AgentMonitoringSnapshot, AiUsageAvailability, AiUsageBridgeFile, AiUsageMetadataStatus,
    ContainerSnapshot, DockerAvailability, DockerMetadataSource, DockerMetadataStatus,
    DockerStatus, MAX_RESPONSE_BYTES, OpenSpecSnapshot, PROTOCOL_VERSION, ProjectDiscoverySnapshot,
    ProtocolErrorCode, ProtocolResponse, ProtocolResult, SnapshotFreshness, SystemSnapshot,
    WorkspaceDomainName, WorkspaceDomainState, WorkspaceDomainStatus, WorkspaceMetadataSource,
    WorkspaceMetadataStatus,
};
use moto_dev_center_docker::bridge::{
    BridgeAccess as DockerBridgeAccess, build_docker_status,
    read_validated_snapshot as read_docker_snapshot,
};
use moto_dev_center_docker::running_stopped_counts;
use moto_dev_center_workspace::bridge::{
    BridgeAccess, build_workspace_status, read_validated_snapshot,
};
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::agents::{AgentMonitoringConfig, collect_agents};
use crate::config::{AiUsageMetadataConfig, DockerConfig, SystemConfig, WorkspaceMetadataConfig};
use crate::discovery::{ProjectDiscoveryConfig, collect_projects};
use crate::docker::collect_containers;
use crate::host::collect_snapshot;
use crate::openspec::{OpenSpecCollectionConfig, collect_openspec};
use crate::system::collect_system;

/// Result of reading a bounded newline-delimited message from a stream.
#[derive(Debug)]
pub enum ReadLineError {
    /// Peer sent no data before closing.
    Empty,
    /// Data exceeded the configured maximum.
    TooLarge,
    /// Underlying I/O error.
    Io(std::io::Error),
}

impl fmt::Display for ReadLineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("connection closed without data"),
            Self::TooLarge => f.write_str("message exceeded size limit"),
            Self::Io(error) => write!(f, "I/O error: {error}"),
        }
    }
}

impl std::error::Error for ReadLineError {}

/// Read a newline-terminated message without buffering more than `limit` bytes.
pub async fn read_bounded_line<R: AsyncRead + Unpin>(
    reader: &mut R,
    limit: usize,
) -> Result<Vec<u8>, ReadLineError> {
    let mut data = Vec::new();
    let mut chunk = [0_u8; 1024];

    loop {
        let remaining = limit + 1 - data.len();
        if remaining == 0 {
            return Err(ReadLineError::TooLarge);
        }
        let max_read = remaining.min(chunk.len());
        let read = reader
            .read(&mut chunk[..max_read])
            .await
            .map_err(ReadLineError::Io)?;
        if read == 0 {
            if data.is_empty() {
                return Err(ReadLineError::Empty);
            }
            return Ok(data);
        }

        for &byte in &chunk[..read] {
            if byte == b'\n' {
                if data.len() > limit {
                    return Err(ReadLineError::TooLarge);
                }
                return Ok(data);
            }
            data.push(byte);
            if data.len() > limit {
                return Err(ReadLineError::TooLarge);
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawProtocolRequest {
    protocol_version: u32,
    request_id: String,
    method: String,
}

/// Validate a request and build a protocol response using default discovery configuration.
pub fn process_request(bytes: &[u8]) -> ProtocolResponse {
    process_request_with_config(bytes, &ProjectDiscoveryConfig::default())
}

/// Validate a request and build a protocol response using explicit discovery configuration.
pub fn process_request_with_config(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
) -> ProtocolResponse {
    process_request_with_configs(bytes, discovery, &AgentMonitoringConfig::default())
}

/// Validate a request and build a protocol response using explicit discovery and agent configs.
pub fn process_request_with_configs(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
) -> ProtocolResponse {
    process_request_with_all_configs(
        bytes,
        discovery,
        agent_monitoring,
        &OpenSpecCollectionConfig::default(),
    )
}

/// Validate a request and build a protocol response using explicit discovery, agent, and OpenSpec configs.
pub fn process_request_with_all_configs(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
) -> ProtocolResponse {
    let request = match parse_request(bytes) {
        Ok(request) => request,
        Err(response) => return response,
    };
    process_legacy_request(
        request.clone(),
        discovery,
        agent_monitoring,
        openspec_collection,
    )
    .unwrap_or_else(|| unsupported_method(request))
}

/// Process all legacy methods plus asynchronous infrastructure collection.
pub async fn process_request_with_infrastructure(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
    system: &SystemConfig,
    docker: &DockerConfig,
) -> ProtocolResponse {
    process_request_with_infrastructure_and_workspace(
        bytes,
        discovery,
        agent_monitoring,
        openspec_collection,
        system,
        docker,
        &WorkspaceMetadataConfig::default(),
    )
    .await
}

/// Process all request methods including optional workspace metadata bridge mode.
#[allow(clippy::too_many_arguments)]
pub async fn process_request_with_infrastructure_and_workspace(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
    system: &SystemConfig,
    docker: &DockerConfig,
    workspace_metadata: &WorkspaceMetadataConfig,
) -> ProtocolResponse {
    process_request_with_infrastructure_workspace_and_ai_usage(
        bytes,
        discovery,
        agent_monitoring,
        openspec_collection,
        system,
        docker,
        workspace_metadata,
        &AiUsageMetadataConfig::default(),
    )
    .await
}

/// Process all request methods including workspace and dedicated AI usage bridge configuration.
#[allow(clippy::too_many_arguments)]
pub async fn process_request_with_infrastructure_workspace_and_ai_usage(
    bytes: &[u8],
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
    system: &SystemConfig,
    docker: &DockerConfig,
    workspace_metadata: &WorkspaceMetadataConfig,
    ai_usage_metadata: &AiUsageMetadataConfig,
) -> ProtocolResponse {
    let request = match parse_request(bytes) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if request.method == "get_ai_usage" {
        return ai_usage_response(request.request_id, ai_usage_metadata);
    }
    if let Some(response) = process_bridge_request(&request, workspace_metadata) {
        return response;
    }
    if let Some(response) = process_legacy_request(
        request.clone(),
        discovery,
        agent_monitoring,
        openspec_collection,
    ) {
        return response;
    }
    match request.method.as_str() {
        "get_system" => match collect_system(system).await {
            Ok(system) => fit_system_response(request.request_id, system),
            Err(error) => ProtocolResponse::error(
                Some(request.request_id),
                ProtocolErrorCode::CollectionFailed,
                error.to_string(),
            ),
        },
        "get_containers" => {
            if docker.is_bridge_enabled() {
                docker_bridge_response(request.request_id, docker)
            } else {
                let snapshot = collect_containers(docker).await;
                let metadata = direct_docker_status(&snapshot, docker.enabled);
                fit_containers_response_with_metadata(request.request_id, snapshot, Some(metadata))
            }
        }
        _ => unsupported_method(request),
    }
}

fn ai_usage_response(request_id: String, config: &AiUsageMetadataConfig) -> ProtocolResponse {
    let Some(directory) = config.directory.as_deref() else {
        return fit_ai_usage_response(
            request_id,
            None,
            Some(AiUsageMetadataStatus::disabled()),
            config.stale_after,
        );
    };
    let access = BridgeAccess {
        group_gid: config.group_gid,
        owner_uid: config.owner_uid,
        max_file_bytes: config.max_file_bytes,
    };
    let now = current_unix_ms();
    match moto_dev_center_workspace::ai_usage_bridge::read_validated_ai_usage_snapshot(
        directory, &access,
    ) {
        Err(error) => fit_ai_usage_response(
            request_id,
            None,
            Some(AiUsageMetadataStatus::bridge_unavailable(error.to_string())),
            config.stale_after,
        ),
        Ok(file) => {
            let metadata = moto_dev_center_workspace::ai_usage_bridge::build_ai_usage_metadata(
                &file,
                now,
                config.stale_after,
            );
            fit_ai_usage_response(request_id, Some(file), Some(metadata), config.stale_after)
        }
    }
}

fn fit_ai_usage_response(
    request_id: String,
    mut snapshot: Option<AiUsageBridgeFile>,
    mut metadata: Option<AiUsageMetadataStatus>,
    stale_after: std::time::Duration,
) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_ai_usage_with_metadata(
            request_id.clone(),
            snapshot.clone(),
            metadata.clone(),
        );
        if response_fits(&response) {
            return response;
        }
        let mut trimmed = false;
        if let Some(file) = snapshot.as_mut() {
            if let Some(oldest) = file.project_usage.daily.first().map(|row| row.day.clone()) {
                file.project_usage.daily.retain(|row| row.day != oldest);
                file.project_usage.history_truncated = true;
                file.project_usage.truncated = true;
                file.project_usage.history_start_date =
                    file.project_usage.daily.first().map(|row| row.day.clone());
                file.truncated = true;
                trimmed = true;
            }
            if !trimmed {
                for provider in &mut file.account_usage.providers {
                    if let Some(oldest_day) = provider.daily.first().map(|row| row.day.clone()) {
                        provider.daily.retain(|row| row.day != oldest_day);
                        file.truncated = true;
                        trimmed = true;
                        break;
                    }
                }
            }
            if trimmed {
                if let Some(meta) = metadata.as_mut() {
                    meta.partial = true;
                    meta.truncated = true;
                    meta.history_truncated = true;
                    if meta.availability == AiUsageAvailability::Available {
                        meta.availability = AiUsageAvailability::Partial;
                    }
                }
                metadata = Some(
                    moto_dev_center_workspace::ai_usage_bridge::build_ai_usage_metadata(
                        file,
                        current_unix_ms(),
                        stale_after,
                    ),
                );
                if let Some(meta) = metadata.as_mut() {
                    meta.partial = true;
                    meta.truncated = true;
                    meta.history_truncated = true;
                    if meta.availability == AiUsageAvailability::Available {
                        meta.availability = AiUsageAvailability::Partial;
                    }
                    if meta.error.is_none() {
                        meta.error =
                            Some("AI usage history truncated to fit response bound".to_owned());
                    }
                }
                continue;
            }
        }
        if let Some(meta) = metadata.as_mut() {
            meta.availability = AiUsageAvailability::Unavailable;
            meta.freshness = SnapshotFreshness::Unavailable;
            meta.partial = true;
            meta.truncated = true;
            meta.error = Some("AI usage response exceeds protocol size limit".to_owned());
        }
        let response =
            ProtocolResponse::ok_ai_usage_with_metadata(request_id.clone(), None, metadata.clone());
        if response_fits(&response) {
            return response;
        }
        return ProtocolResponse::ok_ai_usage_with_metadata(
            request_id,
            None,
            Some(AiUsageMetadataStatus::bridge_unavailable(
                "AI usage response exceeds protocol size limit",
            )),
        );
    }
}

fn process_bridge_request(
    request: &RawProtocolRequest,
    config: &WorkspaceMetadataConfig,
) -> Option<ProtocolResponse> {
    let directory = config.directory.as_deref()?;
    let domain = match request.method.as_str() {
        "get_projects" => WorkspaceDomainName::Projects,
        "get_openspec" => WorkspaceDomainName::Openspec,
        "get_agents" => WorkspaceDomainName::Agents,
        _ => return None,
    };
    let access = BridgeAccess {
        group_gid: config.group_gid,
        owner_uid: config.owner_uid,
        max_file_bytes: config.max_file_bytes,
    };
    let now_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    match read_validated_snapshot(directory, &access) {
        Err(error) => {
            let reason = error.to_string();
            let status = WorkspaceMetadataStatus {
                source: WorkspaceMetadataSource::Bridge,
                freshness: SnapshotFreshness::Unavailable,
                published_at_unix_ms: None,
                snapshot_age_seconds: None,
                sequence: None,
                publisher_version: None,
                partial: false,
                truncated: false,
                error: Some(reason.clone()),
                domains: vec![WorkspaceDomainState {
                    domain,
                    status: WorkspaceDomainStatus::Unavailable,
                    truncated: false,
                    error: Some(reason),
                }],
            };
            Some(bridge_unavailable_response(
                request.request_id.clone(),
                domain,
                status,
            ))
        }
        Ok(file) => {
            let status = build_workspace_status(&file, now_unix_ms, config.stale_after);
            match domain {
                WorkspaceDomainName::Projects => {
                    let snapshot =
                        if file.domains.projects.status == WorkspaceDomainStatus::Unavailable {
                            None
                        } else {
                            file.domains.projects.snapshot
                        };
                    Some(bridge_projects_response(
                        request.request_id.clone(),
                        snapshot,
                        status,
                    ))
                }
                WorkspaceDomainName::Openspec => {
                    let snapshot =
                        if file.domains.openspec.status == WorkspaceDomainStatus::Unavailable {
                            None
                        } else {
                            file.domains.openspec.snapshot
                        };
                    Some(bridge_openspec_response(
                        request.request_id.clone(),
                        snapshot,
                        status,
                    ))
                }
                WorkspaceDomainName::Agents => {
                    let snapshot =
                        if file.domains.agents.status == WorkspaceDomainStatus::Unavailable {
                            None
                        } else {
                            file.domains.agents.snapshot
                        };
                    Some(bridge_agents_response(
                        request.request_id.clone(),
                        snapshot,
                        status,
                    ))
                }
            }
        }
    }
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn direct_docker_status(snapshot: &ContainerSnapshot, enabled: bool) -> DockerMetadataStatus {
    let source = if enabled {
        DockerMetadataSource::DirectDevelopment
    } else {
        DockerMetadataSource::Disabled
    };
    let available = snapshot.docker.status == DockerStatus::Available;
    let partial = available
        && snapshot.containers.iter().any(|container| {
            container.state == moto_dev_center_core::ContainerState::Running
                && (container.statistics.cpu_percent.status
                    == moto_dev_center_core::MetricStatus::Unavailable
                    || container.statistics.memory_used_bytes.status
                        == moto_dev_center_core::MetricStatus::Unavailable)
        });
    DockerMetadataStatus {
        source,
        freshness: if available {
            SnapshotFreshness::Fresh
        } else {
            SnapshotFreshness::Unavailable
        },
        published_at_unix_ms: None,
        snapshot_age_seconds: if enabled { Some(0) } else { None },
        sequence: None,
        publisher_version: None,
        partial,
        truncated: snapshot.truncated,
        error: snapshot.docker.reason.clone(),
    }
}

fn docker_bridge_response(request_id: String, docker: &DockerConfig) -> ProtocolResponse {
    let Some(directory) = docker.bridge_directory.as_deref() else {
        return fit_containers_response_with_metadata(
            request_id,
            ContainerSnapshot {
                collected_at_unix_ms: current_unix_ms(),
                environment: crate::host::detect_current_environment(),
                docker: DockerAvailability {
                    status: DockerStatus::Disabled,
                    reason: Some("Docker metadata bridge is not configured".to_owned()),
                },
                containers: Vec::new(),
                running_count: None,
                stopped_count: None,
                truncated: false,
            },
            Some(DockerMetadataStatus::disabled()),
        );
    };
    let access = DockerBridgeAccess {
        group_gid: docker.bridge_group_gid,
        owner_uid: docker.bridge_owner_uid,
        max_file_bytes: docker.bridge_max_file_bytes,
    };
    let now = current_unix_ms();
    match read_docker_snapshot(directory, &access) {
        Err(error) => {
            let reason = error.to_string();
            let snapshot = ContainerSnapshot {
                collected_at_unix_ms: now,
                environment: crate::host::detect_current_environment(),
                docker: DockerAvailability {
                    status: DockerStatus::Unavailable,
                    reason: Some(reason.clone()),
                },
                containers: Vec::new(),
                running_count: None,
                stopped_count: None,
                truncated: false,
            };
            fit_containers_response_with_metadata(
                request_id,
                snapshot,
                Some(DockerMetadataStatus::bridge_unavailable(reason)),
            )
        }
        Ok(file) => {
            let status = build_docker_status(&file, now, docker.bridge_stale_after);
            let snapshot = ContainerSnapshot {
                collected_at_unix_ms: file.collected_at_unix_ms,
                environment: file.environment,
                docker: file.docker,
                containers: file.containers,
                running_count: Some(file.running_count),
                stopped_count: Some(file.stopped_count),
                truncated: file.truncated,
            };
            fit_containers_response_with_metadata(request_id, snapshot, Some(status))
        }
    }
}

fn direct_workspace_status(
    domain: WorkspaceDomainName,
    configured: bool,
    partial: bool,
    error: Option<String>,
) -> WorkspaceMetadataStatus {
    let domain_status = if !configured {
        WorkspaceDomainStatus::Unavailable
    } else if partial {
        WorkspaceDomainStatus::Partial
    } else {
        WorkspaceDomainStatus::Available
    };
    let error = error
        .or_else(|| (!configured).then(|| "workspace metadata source not configured".to_owned()));
    WorkspaceMetadataStatus {
        source: if configured {
            WorkspaceMetadataSource::DirectDevelopment
        } else {
            WorkspaceMetadataSource::Disabled
        },
        freshness: if configured {
            SnapshotFreshness::Fresh
        } else {
            SnapshotFreshness::Unavailable
        },
        published_at_unix_ms: None,
        snapshot_age_seconds: configured.then_some(0),
        sequence: None,
        publisher_version: None,
        partial,
        truncated: partial,
        error: error.clone(),
        domains: vec![WorkspaceDomainState {
            domain,
            status: domain_status,
            truncated: partial,
            error,
        }],
    }
}

fn bridge_unavailable_response(
    request_id: String,
    domain: WorkspaceDomainName,
    status: WorkspaceMetadataStatus,
) -> ProtocolResponse {
    match domain {
        WorkspaceDomainName::Projects => {
            ProtocolResponse::ok_projects_with_metadata(request_id, None, Some(status))
        }
        WorkspaceDomainName::Openspec => {
            ProtocolResponse::ok_openspec_with_metadata(request_id, None, Some(status))
        }
        WorkspaceDomainName::Agents => {
            ProtocolResponse::ok_agents_with_metadata(request_id, None, Some(status))
        }
    }
}

fn response_fits(response: &ProtocolResponse) -> bool {
    serde_json::to_vec(response).is_ok_and(|bytes| bytes.len() <= MAX_RESPONSE_BYTES)
}

fn mark_status_truncated(status: &mut WorkspaceMetadataStatus, domain: WorkspaceDomainName) {
    status.truncated = true;
    status.partial = true;
    if let Some(domain_state) = status
        .domains
        .iter_mut()
        .find(|state| state.domain == domain)
    {
        domain_state.truncated = true;
        if domain_state.status == WorkspaceDomainStatus::Available {
            domain_state.status = WorkspaceDomainStatus::Partial;
        }
    }
}

fn bridge_projects_response(
    request_id: String,
    mut snapshot: Option<ProjectDiscoverySnapshot>,
    mut status: WorkspaceMetadataStatus,
) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_projects_with_metadata(
            request_id.clone(),
            snapshot.clone(),
            Some(status.clone()),
        );
        if response_fits(&response) {
            return response;
        }
        let Some(projects) = snapshot.as_mut() else {
            return response;
        };
        let removed_worktree = projects
            .projects
            .last_mut()
            .and_then(|project| project.worktrees.pop())
            .is_some();
        if removed_worktree {
            projects.truncated = true;
            mark_status_truncated(&mut status, WorkspaceDomainName::Projects);
            continue;
        }
        if projects.projects.pop().is_some() {
            projects.truncated = true;
            mark_status_truncated(&mut status, WorkspaceDomainName::Projects);
            continue;
        }
        projects.truncated = true;
        mark_status_truncated(&mut status, WorkspaceDomainName::Projects);
        return ProtocolResponse::ok_projects_with_metadata(
            request_id,
            Some(projects.clone()),
            Some(status),
        );
    }
}

fn bridge_openspec_response(
    request_id: String,
    mut snapshot: Option<OpenSpecSnapshot>,
    mut status: WorkspaceMetadataStatus,
) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_openspec_with_metadata(
            request_id.clone(),
            snapshot.clone(),
            Some(status.clone()),
        );
        if response_fits(&response) {
            return response;
        }
        let Some(openspec) = snapshot.as_mut() else {
            return response;
        };
        if openspec.changes.pop().is_some() {
            openspec.truncated = true;
            mark_status_truncated(&mut status, WorkspaceDomainName::Openspec);
            continue;
        }
        openspec.truncated = true;
        mark_status_truncated(&mut status, WorkspaceDomainName::Openspec);
        return ProtocolResponse::ok_openspec_with_metadata(
            request_id,
            Some(openspec.clone()),
            Some(status),
        );
    }
}

fn bridge_agents_response(
    request_id: String,
    mut snapshot: Option<AgentMonitoringSnapshot>,
    mut status: WorkspaceMetadataStatus,
) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_agents_with_metadata(
            request_id.clone(),
            snapshot.clone(),
            Some(status.clone()),
        );
        if response_fits(&response) {
            return response;
        }
        let Some(agents) = snapshot.as_mut() else {
            return response;
        };
        if agents.agents.pop().is_some() {
            agents.truncated = true;
            mark_status_truncated(&mut status, WorkspaceDomainName::Agents);
            continue;
        }
        agents.truncated = true;
        mark_status_truncated(&mut status, WorkspaceDomainName::Agents);
        return ProtocolResponse::ok_agents_with_metadata(
            request_id,
            Some(agents.clone()),
            Some(status),
        );
    }
}

#[allow(clippy::result_large_err)]
fn parse_request(bytes: &[u8]) -> Result<RawProtocolRequest, ProtocolResponse> {
    let request: RawProtocolRequest = serde_json::from_slice(bytes).map_err(|_| {
        ProtocolResponse::error(
            None,
            ProtocolErrorCode::InvalidRequest,
            "invalid request JSON or missing required fields",
        )
    })?;
    if request.request_id.trim().is_empty() {
        return Err(ProtocolResponse::error(
            Some(request.request_id),
            ProtocolErrorCode::InvalidRequest,
            "request_id must not be empty",
        ));
    }
    if request.protocol_version != PROTOCOL_VERSION {
        return Err(ProtocolResponse::error(
            Some(request.request_id),
            ProtocolErrorCode::UnsupportedProtocolVersion,
            format!(
                "unsupported protocol version {}; expected {PROTOCOL_VERSION}",
                request.protocol_version
            ),
        ));
    }
    Ok(request)
}

fn unsupported_method(request: RawProtocolRequest) -> ProtocolResponse {
    ProtocolResponse::error(
        Some(request.request_id),
        ProtocolErrorCode::UnsupportedMethod,
        format!("unsupported method {:?}", request.method),
    )
}

fn process_legacy_request(
    request: RawProtocolRequest,
    discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
) -> Option<ProtocolResponse> {
    match request.method.as_str() {
        "get_snapshot" => Some(match collect_snapshot() {
            Ok(snapshot) => ProtocolResponse::ok(request.request_id, snapshot),
            Err(error) => ProtocolResponse::error(
                Some(request.request_id),
                ProtocolErrorCode::CollectionFailed,
                error.to_string(),
            ),
        }),
        "get_projects" => Some(match collect_projects(discovery) {
            Ok(projects) => {
                let configured = !discovery.roots.is_empty();
                let truncated = projects.truncated;
                let status = direct_workspace_status(
                    WorkspaceDomainName::Projects,
                    configured,
                    truncated,
                    None,
                );
                bridge_projects_response(request.request_id, Some(projects), status)
            }
            Err(error) => ProtocolResponse::error(
                Some(request.request_id),
                ProtocolErrorCode::CollectionFailed,
                error.to_string(),
            ),
        }),
        "get_agents" => Some(match collect_agents(agent_monitoring, discovery) {
            Ok(agents) => {
                let configured = agent_monitoring.status_dir.is_some();
                let pi_partial = agents
                    .integrations
                    .iter()
                    .find(|integration| {
                        integration.kind
                            == moto_dev_center_core::AgentIntegrationKind::PiProjectStatusBridge
                    })
                    .is_some_and(|integration| {
                        integration.status != moto_dev_center_core::AgentIntegrationStatus::Active
                    });
                let truncated = agents.truncated;
                let status = direct_workspace_status(
                    WorkspaceDomainName::Agents,
                    configured,
                    truncated || pi_partial,
                    pi_partial.then(|| {
                        "Pi status bridge disabled or unavailable; only opted-in projects report agents"
                            .to_owned()
                    }),
                );
                bridge_agents_response(request.request_id, Some(agents), status)
            }
            Err(error) => ProtocolResponse::error(
                Some(request.request_id),
                ProtocolErrorCode::CollectionFailed,
                error.to_string(),
            ),
        }),
        "get_openspec" => Some(match collect_openspec(openspec_collection, discovery) {
            Ok(openspec) => {
                let configured = !discovery.roots.is_empty();
                let truncated = openspec.truncated;
                let status = direct_workspace_status(
                    WorkspaceDomainName::Openspec,
                    configured,
                    truncated,
                    None,
                );
                bridge_openspec_response(request.request_id, Some(openspec), status)
            }
            Err(error) => ProtocolResponse::error(
                Some(request.request_id),
                ProtocolErrorCode::CollectionFailed,
                error.to_string(),
            ),
        }),
        _ => None,
    }
}

fn fit_system_response(request_id: String, mut system: SystemSnapshot) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_system(request_id.clone(), system.clone());
        match serde_json::to_vec(&response) {
            Ok(bytes) if bytes.len() <= MAX_RESPONSE_BYTES => return response,
            _ => {}
        }
        if system.mounts.pop().is_some() {
            system.truncated = true;
            continue;
        }
        system.truncated = true;
        return ProtocolResponse::ok_system(request_id, system);
    }
}

#[cfg(test)]
fn fit_containers_response(request_id: String, containers: ContainerSnapshot) -> ProtocolResponse {
    fit_containers_response_with_metadata(request_id, containers, None)
}

fn fit_containers_response_with_metadata(
    request_id: String,
    mut containers: ContainerSnapshot,
    mut metadata: Option<DockerMetadataStatus>,
) -> ProtocolResponse {
    loop {
        let response = ProtocolResponse::ok_containers_with_metadata(
            request_id.clone(),
            containers.clone(),
            metadata.clone(),
        );
        if response_fits(&response) {
            return response;
        }
        if containers.containers.pop().is_some() {
            let (running, stopped) = running_stopped_counts(&containers.containers);
            containers.running_count = Some(running);
            containers.stopped_count = Some(stopped);
            containers.truncated = true;
            if let Some(status) = metadata.as_mut() {
                status.truncated = true;
                status.partial = true;
            }
            continue;
        }
        containers.truncated = true;
        if let Some(status) = metadata.as_mut() {
            status.truncated = true;
            status.partial = true;
        }
        return ProtocolResponse::ok_containers_with_metadata(request_id, containers, metadata);
    }
}

/// Encode a response and enforce the maximum response size.
pub fn encode_response(response: &ProtocolResponse) -> Result<Vec<u8>, serde_json::Error> {
    let bytes = serde_json::to_vec(response)?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        let fallback = ProtocolResponse::error(
            response.request_id.clone(),
            ProtocolErrorCode::InternalError,
            "response exceeds protocol size limit",
        );
        return serde_json::to_vec(&fallback);
    }
    Ok(bytes)
}

/// Human-readable stable error code name for logs.
#[must_use]
pub fn error_code_name(code: ProtocolErrorCode) -> &'static str {
    match code {
        ProtocolErrorCode::InvalidRequest => "invalid_request",
        ProtocolErrorCode::RequestTooLarge => "request_too_large",
        ProtocolErrorCode::UnsupportedProtocolVersion => "unsupported_protocol_version",
        ProtocolErrorCode::UnsupportedMethod => "unsupported_method",
        ProtocolErrorCode::CollectionFailed => "collection_failed",
        ProtocolErrorCode::InternalError => "internal_error",
    }
}

/// Log the outcome of a protocol response without logging host payloads.
pub fn log_response(response: &ProtocolResponse) {
    let request_id = response.request_id.as_deref().unwrap_or("");
    match &response.result {
        ProtocolResult::Ok {
            snapshot: Some(snapshot),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?snapshot.environment,
                hostname = %snapshot.hostname,
                os_name = %snapshot.os_name,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            projects: Some(projects),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?projects.environment,
                projects = projects.projects.len(),
                truncated = projects.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            agents: Some(agents),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?agents.environment,
                agents = agents.agents.len(),
                integrations = agents.integrations.len(),
                truncated = agents.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            openspec: Some(openspec),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?openspec.environment,
                changes = openspec.changes.len(),
                truncated = openspec.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            system: Some(system),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?system.host.environment,
                mounts = system.mounts.len(),
                truncated = system.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            containers: Some(containers),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                environment = ?containers.environment,
                docker = ?containers.docker.status,
                containers = containers.containers.len(),
                truncated = containers.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok {
            ai_usage_metadata: Some(metadata),
            ..
        } => {
            tracing::info!(
                request_id,
                result = "ok",
                source = ?metadata.source,
                availability = ?metadata.availability,
                partial = metadata.partial,
                truncated = metadata.truncated,
                "collector request handled"
            );
        }
        ProtocolResult::Ok { .. } => {
            tracing::info!(request_id, result = "ok", "collector request handled");
        }
        ProtocolResult::Error { code, message } => {
            tracing::warn!(
                request_id,
                result = "error",
                code = error_code_name(*code),
                message = %message,
                "collector request failed"
            );
        }
    }
}

#[cfg(test)]
fn fit_projects_response(
    request_id: String,
    projects: ProjectDiscoverySnapshot,
) -> ProtocolResponse {
    let status = direct_workspace_status(
        WorkspaceDomainName::Projects,
        true,
        projects.truncated,
        None,
    );
    bridge_projects_response(request_id, Some(projects), status)
}

#[cfg(test)]
fn fit_agents_response(request_id: String, agents: AgentMonitoringSnapshot) -> ProtocolResponse {
    let status = direct_workspace_status(WorkspaceDomainName::Agents, true, agents.truncated, None);
    bridge_agents_response(request_id, Some(agents), status)
}

#[cfg(test)]
fn fit_openspec_response(request_id: String, openspec: OpenSpecSnapshot) -> ProtocolResponse {
    let status = direct_workspace_status(
        WorkspaceDomainName::Openspec,
        true,
        openspec.truncated,
        None,
    );
    bridge_openspec_response(request_id, Some(openspec), status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::{MAX_REQUEST_BYTES, ProtocolResponse};

    #[tokio::test]
    async fn bounded_read_rejects_oversized_without_consuming_more() {
        let input = vec![b'a'; MAX_REQUEST_BYTES + 10];
        let mut reader = input.as_slice();
        let error = read_bounded_line(&mut reader, MAX_REQUEST_BYTES)
            .await
            .expect_err("oversized input is rejected");
        assert!(matches!(error, ReadLineError::TooLarge));
    }

    #[tokio::test]
    async fn bounded_read_accepts_exact_limit() {
        let mut input = vec![b'a'; MAX_REQUEST_BYTES];
        input.push(b'\n');
        let mut reader = input.as_slice();
        let line = read_bounded_line(&mut reader, MAX_REQUEST_BYTES)
            .await
            .expect("exact limit is accepted");
        assert_eq!(line.len(), MAX_REQUEST_BYTES);
    }

    #[tokio::test]
    async fn bounded_read_accepts_eof_terminated_payload() {
        let input = b"hello".to_vec();
        let mut reader = input.as_slice();
        let line = read_bounded_line(&mut reader, 16)
            .await
            .expect("EOF terminated payload is accepted");
        assert_eq!(line, b"hello");
    }

    #[tokio::test]
    async fn bounded_read_reports_empty_disconnect() {
        let input = b"";
        let mut reader = input.as_slice();
        let error = read_bounded_line(&mut reader, 16)
            .await
            .expect_err("empty input is reported");
        assert!(matches!(error, ReadLineError::Empty));
    }

    #[test]
    fn process_request_rejects_malformed_json() {
        let response = process_request(b"not json");
        assert_eq!(response.request_id, None);
        match response.result {
            ProtocolResult::Error { code, .. } => {
                assert_eq!(code, ProtocolErrorCode::InvalidRequest);
            }
            ProtocolResult::Ok { .. } => panic!("malformed request must not succeed"),
        }
    }

    #[test]
    fn process_request_rejects_unsupported_version_and_method() {
        let version_response =
            process_request(br#"{"protocol_version":2,"request_id":"v2","method":"get_snapshot"}"#);
        assert_eq!(version_response.request_id.as_deref(), Some("v2"));
        assert!(matches!(
            version_response.result,
            ProtocolResult::Error {
                code: ProtocolErrorCode::UnsupportedProtocolVersion,
                ..
            }
        ));

        let method_response =
            process_request(br#"{"protocol_version":1,"request_id":"m1","method":"launch"}"#);
        assert_eq!(method_response.request_id.as_deref(), Some("m1"));
        assert!(matches!(
            method_response.result,
            ProtocolResult::Error {
                code: ProtocolErrorCode::UnsupportedMethod,
                ..
            }
        ));
    }

    #[test]
    fn process_request_rejects_empty_request_id() {
        let response =
            process_request(br#"{"protocol_version":1,"request_id":" ","method":"get_snapshot"}"#);
        assert!(matches!(
            response.result,
            ProtocolResult::Error {
                code: ProtocolErrorCode::InvalidRequest,
                ..
            }
        ));
    }

    #[test]
    fn get_projects_request_returns_project_snapshot() {
        let response = process_request(
            br#"{"protocol_version":1,"request_id":"projects-1","method":"get_projects"}"#,
        );
        assert_eq!(response.request_id.as_deref(), Some("projects-1"));
        match &response.result {
            ProtocolResult::Ok {
                snapshot, projects, ..
            } => {
                assert!(snapshot.is_none());
                let projects = projects.as_ref().expect("projects payload present");
                assert!(projects.projects.is_empty());
                assert!(!projects.truncated);
                assert!(projects.collected_at_unix_ms > 0);
            }
            other => panic!("unexpected response: {other:?}"),
        }
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert!(value["result"].get("projects").is_some());
    }

    #[test]
    fn oversized_project_response_is_trimmed_and_marked_truncated() {
        use moto_dev_center_core::{
            CollectionEnvironment, DiscoveredProject, ProjectDiscoverySnapshot, RemoteInfo,
            RemoteProvider, WorkingTreeStatus,
        };

        let project = |index: usize| DiscoveredProject {
            name: format!("project-{index}"),
            path: format!("/very/long/path/{index}/{}", "x".repeat(500)),
            branch: Some("main".to_owned()),
            detached_head: false,
            head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            working_tree: WorkingTreeStatus {
                clean: true,
                staged: 0,
                unstaged: 0,
                untracked: 0,
                conflicted: 0,
                has_conflicts: false,
            },
            remote: RemoteInfo {
                provider: RemoteProvider::Unknown,
                sanitized_url: None,
            },
            worktrees: Vec::new(),
        };
        let snapshot = ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            projects: (0..400).map(project).collect(),
            truncated: false,
        };
        let response = fit_projects_response("trim".to_owned(), snapshot);
        let encoded = serde_json::to_vec(&response).expect("response encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        match response.result {
            ProtocolResult::Ok {
                projects: Some(projects),
                ..
            } => {
                assert!(projects.truncated);
                assert!(projects.projects.len() < 400);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn get_agents_request_returns_disabled_snapshot_by_default() {
        let response = process_request(
            br#"{"protocol_version":1,"request_id":"agents-1","method":"get_agents"}"#,
        );
        assert_eq!(response.request_id.as_deref(), Some("agents-1"));
        match &response.result {
            ProtocolResult::Ok {
                snapshot,
                projects,
                agents,
                ..
            } => {
                assert!(snapshot.is_none());
                assert!(projects.is_none());
                let agents = agents.as_ref().expect("agents payload present");
                assert!(agents.agents.is_empty());
                assert!(!agents.truncated);
                assert_eq!(
                    agents.integrations[0].status,
                    moto_dev_center_core::AgentIntegrationStatus::Disabled
                );
                assert_eq!(
                    agents.integrations[1].status,
                    moto_dev_center_core::AgentIntegrationStatus::Unsupported
                );
            }
            other => panic!("unexpected response: {other:?}"),
        }
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert!(value["result"].get("projects").is_none());
        assert!(value["result"].get("agents").is_some());
    }

    #[test]
    fn get_openspec_request_returns_empty_snapshot_by_default() {
        let response = process_request(
            br#"{"protocol_version":1,"request_id":"openspec-1","method":"get_openspec"}"#,
        );
        assert_eq!(response.request_id.as_deref(), Some("openspec-1"));
        match &response.result {
            ProtocolResult::Ok {
                snapshot,
                projects,
                agents,
                openspec,
                ..
            } => {
                assert!(snapshot.is_none());
                assert!(projects.is_none());
                assert!(agents.is_none());
                let openspec = openspec.as_ref().expect("openspec payload present");
                assert!(openspec.changes.is_empty());
                assert!(!openspec.truncated);
                assert!(openspec.collected_at_unix_ms > 0);
            }
            other => panic!("unexpected response: {other:?}"),
        }
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert!(value["result"].get("projects").is_none());
        assert!(value["result"].get("agents").is_none());
        assert!(value["result"].get("openspec").is_some());
    }

    #[test]
    fn oversized_openspec_response_is_trimmed_and_marked_truncated() {
        use moto_dev_center_core::{
            CollectionEnvironment, OpenSpecArtifactAvailability, OpenSpecChange,
            OpenSpecChangeState, OpenSpecSnapshot, OpenSpecWorkspaceAssociation,
            OpenSpecWorkspaceKind,
        };

        let change = |index: usize| OpenSpecChange {
            name: format!("change-{index}-{}", "x".repeat(200)),
            state: OpenSpecChangeState::Implementation,
            artifacts: OpenSpecArtifactAvailability {
                proposal: true,
                design: true,
                specs: true,
                tasks: true,
            },
            total_tasks: 10,
            completed_tasks: 5,
            progress_percent: 50,
            workspace: OpenSpecWorkspaceAssociation {
                project_name: format!("project-{index}"),
                project_path: format!("/very/long/project/{index}/{}", "p".repeat(500)),
                workspace_path: format!("/very/long/workspace/{index}/{}", "w".repeat(500)),
                workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                branch: Some("main".to_owned()),
                detached_head: false,
            },
        };
        let snapshot = OpenSpecSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            changes: (0..400).map(change).collect(),
            truncated: false,
        };
        let response = fit_openspec_response("trim".to_owned(), snapshot);
        let encoded = serde_json::to_vec(&response).expect("response encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        match response.result {
            ProtocolResult::Ok {
                openspec: Some(openspec),
                ..
            } => {
                assert!(openspec.truncated);
                assert!(openspec.changes.len() < 400);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn openspec_protocol_logging_omits_change_names_and_paths() {
        use moto_dev_center_core::{
            CollectionEnvironment, OpenSpecArtifactAvailability, OpenSpecChange,
            OpenSpecChangeState, OpenSpecSnapshot, OpenSpecWorkspaceAssociation,
            OpenSpecWorkspaceKind,
        };
        use std::io::Write;
        use std::sync::{Arc, Mutex};
        use tracing_subscriber::fmt::MakeWriter;

        #[derive(Clone)]
        struct CapturedWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for CapturedWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().expect("capture lock").extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct CapturedMakeWriter(Arc<Mutex<Vec<u8>>>);
        impl<'a> MakeWriter<'a> for CapturedMakeWriter {
            type Writer = CapturedWriter;
            fn make_writer(&'a self) -> Self::Writer {
                CapturedWriter(self.0.clone())
            }
        }

        let buffer = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedMakeWriter(buffer.clone()))
            .with_max_level(tracing::Level::INFO)
            .finish();
        let snapshot = OpenSpecSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            changes: vec![OpenSpecChange {
                name: "secret-change-name".to_owned(),
                state: OpenSpecChangeState::Archived,
                artifacts: OpenSpecArtifactAvailability {
                    proposal: true,
                    design: true,
                    specs: true,
                    tasks: true,
                },
                total_tasks: 1,
                completed_tasks: 1,
                progress_percent: 100,
                workspace: OpenSpecWorkspaceAssociation {
                    project_name: "secret-project".to_owned(),
                    project_path: "/secret/project/path".to_owned(),
                    workspace_path: "/secret/workspace/path".to_owned(),
                    workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                    branch: Some("secret-branch".to_owned()),
                    detached_head: false,
                },
            }],
            truncated: false,
        };
        let response = ProtocolResponse::ok_openspec("req-log", snapshot);
        tracing::subscriber::with_default(subscriber, || log_response(&response));
        let captured = String::from_utf8(buffer.lock().expect("capture lock").clone())
            .expect("captured logs are UTF-8");
        assert!(captured.contains("collector request handled"));
        assert!(captured.contains("changes"));
        assert!(captured.contains("truncated"));
        assert!(!captured.contains("secret-change-name"));
        assert!(!captured.contains("secret-project"));
        assert!(!captured.contains("/secret/workspace/path"));
        assert!(!captured.contains("secret-branch"));
    }

    #[test]
    fn oversized_agent_response_is_trimmed_and_marked_truncated() {
        use moto_dev_center_core::{
            AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentRecord,
            AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch, CollectionEnvironment,
        };

        let agent = |index: usize| AgentRecord {
            agent_type: "pi".to_owned(),
            session_id: format!("session-{index}-{}", "x".repeat(200)),
            reported_state: AgentState::Idle,
            state: AgentState::Idle,
            status_updated_at_unix_ms: 1_700_000_000_000,
            heartbeat_unix_ms: 1_700_000_000_000,
            workspace: AgentWorkspaceAssociation {
                workspace_path: format!("/very/long/path/{index}/{}", "y".repeat(500)),
                match_kind: AgentWorkspaceMatch::Unmatched,
                project_name: None,
                project_path: None,
                worktree_path: None,
                branch: None,
            },
        };
        let snapshot = AgentMonitoringSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            stale_after_seconds: 30,
            retention_seconds: 3600,
            integrations: vec![AgentIntegration {
                kind: AgentIntegrationKind::PiProjectStatusBridge,
                status: AgentIntegrationStatus::Active,
            }],
            agents: (0..400).map(agent).collect(),
            truncated: false,
        };
        let response = fit_agents_response("trim".to_owned(), snapshot);
        let encoded = serde_json::to_vec(&response).expect("response encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        match response.result {
            ProtocolResult::Ok {
                agents: Some(agents),
                ..
            } => {
                assert!(agents.truncated);
                assert!(agents.agents.len() < 400);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn oversized_system_response_is_trimmed_and_marked_truncated() {
        use moto_dev_center_core::{
            CollectionEnvironment, CpuMetrics, DiskUsage, HostSnapshot, LoadAverages, MemoryUsage,
            MetricStatus, MetricValue, MountMetrics, SwapUsage,
        };
        let snapshot = SystemSnapshot {
            host: HostSnapshot {
                collected_at_unix_ms: 1_700_000_000_100,
                environment: CollectionEnvironment::Host,
                hostname: "host".to_owned(),
                os_name: "Linux".to_owned(),
                os_version: None,
                uptime_seconds: 1,
            },
            sample_started_at_unix_ms: 1_700_000_000_000,
            sample_completed_at_unix_ms: 1_700_000_000_100,
            cpu: CpuMetrics {
                model: None,
                logical_cores: MetricValue::available(1),
                usage_percent: MetricValue::available(1.0),
                load_averages: MetricValue::available(LoadAverages {
                    one: 0.0,
                    five: 0.0,
                    fifteen: 0.0,
                }),
            },
            memory: MetricValue::available(MemoryUsage {
                total_bytes: 1,
                available_bytes: 0,
                used_bytes: 1,
                used_percent: 100.0,
            }),
            swap: MetricValue::available(SwapUsage {
                total_bytes: 0,
                free_bytes: 0,
                used_bytes: 0,
                used_percent: MetricValue::unavailable(MetricStatus::NotApplicable, "no swap"),
            }),
            temperature_celsius: MetricValue::unavailable(MetricStatus::Unsupported, "unsupported"),
            mounts: (0..400)
                .map(|index| MountMetrics {
                    path: format!("/mount/{index}/{}", "x".repeat(500)),
                    usage: MetricValue::available(DiskUsage {
                        total_bytes: 100,
                        available_bytes: 25,
                        used_bytes: 75,
                        used_percent: 75.0,
                    }),
                })
                .collect(),
            truncated: false,
        };
        let response = fit_system_response("trim".to_owned(), snapshot);
        let encoded = serde_json::to_vec(&response).expect("response encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        match response.result {
            ProtocolResult::Ok {
                system: Some(system),
                ..
            } => {
                assert!(system.truncated);
                assert!(system.mounts.len() < 400);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn oversized_container_response_is_trimmed_and_marked_truncated() {
        use crate::docker::empty_statistics;
        use moto_dev_center_core::{
            CollectionEnvironment, ContainerHealth, ContainerRecord, ContainerState,
            DockerAvailability, DockerStatus,
        };
        let snapshot = ContainerSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Host,
            docker: DockerAvailability {
                status: DockerStatus::Available,
                reason: None,
            },
            containers: (0..400)
                .map(|index| ContainerRecord {
                    id: format!("{index:064x}"),
                    name: format!("container-{index}"),
                    image: format!("registry.example/image:{index}-{}", "x".repeat(500)),
                    state: ContainerState::Exited,
                    health: ContainerHealth::None,
                    created_at_unix_ms: Some(1),
                    uptime_seconds: None,
                    devcontainer: false,
                    shared_service: None,
                    ports: Some(Vec::new()),
                    statistics: empty_statistics(ContainerState::Exited),
                })
                .collect(),
            running_count: Some(0),
            stopped_count: Some(400),
            truncated: false,
        };
        let response = fit_containers_response("trim".to_owned(), snapshot);
        let encoded = serde_json::to_vec(&response).expect("response encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        match response.result {
            ProtocolResult::Ok {
                containers: Some(containers),
                ..
            } => {
                assert!(containers.truncated);
                assert!(containers.containers.len() < 400);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn encode_response_rejects_oversized_payload_only_by_fallback() {
        let huge = "x".repeat(MAX_RESPONSE_BYTES + 1);
        let response = ProtocolResponse::error(None, ProtocolErrorCode::InvalidRequest, huge);
        let encoded = encode_response(&response).expect("fallback encodes");
        assert!(encoded.len() <= MAX_RESPONSE_BYTES);
        let decoded: ProtocolResponse = serde_json::from_slice(&encoded).expect("fallback decodes");
        assert!(matches!(
            decoded.result,
            ProtocolResult::Error {
                code: ProtocolErrorCode::InternalError,
                ..
            }
        ));
    }
}

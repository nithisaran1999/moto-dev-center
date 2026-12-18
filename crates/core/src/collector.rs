//! Collector domain contracts shared by the API and the collector process.

use serde::{Deserialize, Serialize};

/// Version of the collector Unix socket JSON protocol.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum accepted size of a protocol request line in bytes.
pub const MAX_REQUEST_BYTES: usize = 4096;
/// Maximum accepted size of a protocol response line in bytes.
pub const MAX_RESPONSE_BYTES: usize = 65_536;

/// Where a snapshot was collected from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionEnvironment {
    /// Collected natively on the host.
    Host,
    /// Collected inside a container.
    Container,
}

/// Basic read-only host information collected from fixed local sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSnapshot {
    /// Collection time as milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Machine hostname.
    pub hostname: String,
    /// Operating system name.
    pub os_name: String,
    /// Operating system version, when available.
    pub os_version: Option<String>,
    /// System uptime in whole seconds.
    pub uptime_seconds: u64,
}

/// Freshness of the cached snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotFreshness {
    /// Snapshot age is within the configured stale threshold.
    Fresh,
    /// Snapshot age exceeds the configured stale threshold.
    Stale,
    /// No snapshot has ever been cached.
    Unavailable,
}

/// Collector connectivity details from the latest refresh attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorConnectivity {
    /// Whether the latest refresh attempt succeeded.
    pub connected: bool,
    /// Time of the latest refresh attempt as milliseconds since the Unix epoch.
    pub last_attempt_unix_ms: Option<u64>,
    /// Time of the latest successful refresh as milliseconds since the Unix epoch.
    pub last_success_unix_ms: Option<u64>,
    /// Latest refresh error, when disconnected.
    pub last_error: Option<String>,
}

/// Response body for `GET /api/collector/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached host snapshot, when available.
    pub snapshot: Option<HostSnapshot>,
}

/// Summary of working-tree changes for a repository or linked worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingTreeStatus {
    /// Whether the working tree has no staged, unstaged, untracked, or conflicted changes.
    pub clean: bool,
    /// Number of staged changes reported by read-only inspection.
    pub staged: u32,
    /// Number of unstaged changes reported by read-only inspection.
    pub unstaged: u32,
    /// Number of untracked files reported by read-only inspection.
    pub untracked: u32,
    /// Number of conflicted entries reported by read-only inspection.
    pub conflicted: u32,
    /// Whether the repository has unresolved merge conflicts.
    pub has_conflicts: bool,
}

/// Remote provider classification for a discovered project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteProvider {
    /// Remote hosted on GitHub.
    Github,
    /// Remote hosted on GitLab, including configured self-hosted instances.
    Gitlab,
    /// Remote hosted on another recognized network host.
    Other,
    /// No usable remote or a local/unparseable remote.
    Unknown,
}

/// Sanitized remote information for a discovered project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteInfo {
    /// Classified remote provider.
    pub provider: RemoteProvider,
    /// Sanitized remote URL without credentials, userinfo, query, or fragment.
    pub sanitized_url: Option<String>,
}

/// Linked worktree information associated with a discovered project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectWorktree {
    /// Canonical absolute path of the linked worktree.
    pub path: String,
    /// Current branch name, when not detached.
    pub branch: Option<String>,
    /// Whether HEAD is detached.
    pub detached_head: bool,
    /// Full HEAD commit identifier, when resolvable.
    pub head_commit: Option<String>,
    /// Working-tree summary for the linked worktree.
    pub working_tree: WorkingTreeStatus,
}

/// A Git repository discovered under configured project roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredProject {
    /// Repository directory name.
    pub name: String,
    /// Canonical absolute path of the main worktree.
    pub path: String,
    /// Current branch name, when not detached.
    pub branch: Option<String>,
    /// Whether HEAD is detached.
    pub detached_head: bool,
    /// Full HEAD commit identifier.
    pub head_commit: String,
    /// Working-tree summary for the main worktree.
    pub working_tree: WorkingTreeStatus,
    /// Classified and sanitized remote information.
    pub remote: RemoteInfo,
    /// Linked worktrees belonging to this repository.
    pub worktrees: Vec<ProjectWorktree>,
}

/// Read-only project discovery snapshot from the collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDiscoverySnapshot {
    /// Collection time as milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Discovered projects, sorted deterministically.
    pub projects: Vec<DiscoveredProject>,
    /// Whether discovery stopped early due to configured bounds or response size.
    pub truncated: bool,
}

/// Response body for `GET /api/projects`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectsStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached project snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached project snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached project discovery snapshot, when available.
    pub snapshot: Option<ProjectDiscoverySnapshot>,
}

/// Lifecycle state of a discovered OpenSpec change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSpecChangeState {
    /// Active change with no completed tasks or no tasks artifact.
    Planning,
    /// Active change with some, but not all, tasks completed.
    Implementation,
    /// Active change with at least one task and all tasks checked.
    TasksComplete,
    /// Change located under the archive directory.
    Archived,
}

/// Kind of workspace where an OpenSpec change was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenSpecWorkspaceKind {
    /// Project main worktree.
    MainWorktree,
    /// Linked Git worktree belonging to a project.
    LinkedWorktree,
}

/// Availability of known planning artifacts for one OpenSpec change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSpecArtifactAvailability {
    /// Whether `proposal.md` exists as a regular file.
    pub proposal: bool,
    /// Whether `design.md` exists as a regular file.
    pub design: bool,
    /// Whether a bounded spec artifact exists under `specs/`.
    pub specs: bool,
    /// Whether `tasks.md` exists as a regular file.
    pub tasks: bool,
}

/// Project and worktree metadata associated with an OpenSpec change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSpecWorkspaceAssociation {
    /// Owning project directory name.
    pub project_name: String,
    /// Canonical absolute path of the owning project main worktree.
    pub project_path: String,
    /// Canonical absolute path of the workspace where the change was found.
    pub workspace_path: String,
    /// Whether the workspace is the project main worktree or a linked worktree.
    pub workspace_kind: OpenSpecWorkspaceKind,
    /// Current branch name when not detached.
    pub branch: Option<String>,
    /// Whether HEAD is detached in this workspace.
    pub detached_head: bool,
}

/// Bounded metadata and task progress for one OpenSpec change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSpecChange {
    /// Change directory name, including any archive date prefix.
    pub name: String,
    /// Derived lifecycle state.
    pub state: OpenSpecChangeState,
    /// Planning artifact availability flags.
    pub artifacts: OpenSpecArtifactAvailability,
    /// Total Markdown checkbox tasks counted in `tasks.md`.
    pub total_tasks: u32,
    /// Completed Markdown checkbox tasks counted in `tasks.md`.
    pub completed_tasks: u32,
    /// Integer task progress percentage from 0 to 100.
    pub progress_percent: u8,
    /// Owning project and workspace association.
    pub workspace: OpenSpecWorkspaceAssociation,
}

/// Read-only OpenSpec progress snapshot from the collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSpecSnapshot {
    /// Collection time as milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Discovered changes sorted deterministically.
    pub changes: Vec<OpenSpecChange>,
    /// Whether collection or response trimming truncated results.
    pub truncated: bool,
}

/// Response body for `GET /api/openspec`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSpecStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached OpenSpec snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached OpenSpec snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached OpenSpec snapshot, when available.
    pub snapshot: Option<OpenSpecSnapshot>,
}

/// Agent monitoring integration kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentIntegrationKind {
    /// Opt-in project-scoped Pi metadata bridge.
    PiProjectStatusBridge,
    /// Native host Workmux agent status tracking.
    WorkmuxNativeStatus,
}

/// Availability/support state for an agent monitoring integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentIntegrationStatus {
    /// Integration is configured and readable/reporting.
    Active,
    /// Integration is explicitly disabled or not configured.
    Disabled,
    /// Integration is configured but unavailable at runtime.
    Unavailable,
    /// Integration is not supported in this architecture.
    Unsupported,
}

/// Reported status of one agent monitoring integration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentIntegration {
    /// Integration identifier.
    pub kind: AgentIntegrationKind,
    /// Integration availability/support status.
    pub status: AgentIntegrationStatus,
}

/// Lifecycle state for an observed agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    /// Agent is actively processing work.
    Working,
    /// Agent has settled and is waiting for new input.
    Idle,
    /// Agent is waiting on a blocking user prompt.
    Waiting,
    /// Agent session ended cleanly.
    Completed,
    /// Agent reported an explicit lifecycle failure.
    Error,
    /// Active state whose heartbeat exceeded the stale threshold.
    Stale,
    /// State could not be verified or is unsupported.
    Unknown,
}

/// How an agent workspace path matched discovered project metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentWorkspaceMatch {
    /// Workspace path matches a discovered project main worktree.
    Project,
    /// Workspace path matches a discovered linked worktree.
    Worktree,
    /// Workspace path did not exactly match any discovered project/worktree.
    Unmatched,
}

/// Association between an agent workspace path and a discovered project/worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorkspaceAssociation {
    /// Canonical absolute workspace path reported by the agent bridge.
    pub workspace_path: String,
    /// Exact-match association result.
    pub match_kind: AgentWorkspaceMatch,
    /// Owning project name when matched.
    pub project_name: Option<String>,
    /// Owning project main path when matched.
    pub project_path: Option<String>,
    /// Linked worktree path when matched to a linked worktree.
    pub worktree_path: Option<String>,
    /// Branch name when the matched project or worktree is not detached.
    pub branch: Option<String>,
}

/// Observed agent record with effective and reported state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRecord {
    /// Agent type identifier, for example `pi`.
    pub agent_type: String,
    /// Opaque session identifier.
    pub session_id: String,
    /// State reported by the bridge before stale/unknown derivation.
    pub reported_state: AgentState,
    /// Effective state after collector-derived stale handling.
    pub state: AgentState,
    /// Time of the last reported state change in milliseconds since the Unix epoch.
    pub status_updated_at_unix_ms: u64,
    /// Time of the last bridge heartbeat in milliseconds since the Unix epoch.
    pub heartbeat_unix_ms: u64,
    /// Exact workspace association metadata.
    pub workspace: AgentWorkspaceAssociation,
}

/// Read-only agent monitoring snapshot from the collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMonitoringSnapshot {
    /// Collection time as milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Heartbeat age after which active agents become stale.
    pub stale_after_seconds: u64,
    /// Record age after which agents are omitted from snapshots.
    pub retention_seconds: u64,
    /// Integration support/availability statuses.
    pub integrations: Vec<AgentIntegration>,
    /// Collected agents sorted deterministically.
    pub agents: Vec<AgentRecord>,
    /// Whether collection or response trimming truncated results.
    pub truncated: bool,
}

/// Response body for `GET /api/agents`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentsStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached agent snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached agent snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached agent monitoring snapshot, when available.
    pub snapshot: Option<AgentMonitoringSnapshot>,
}

/// Supported protocol request methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolMethod {
    /// Collect and return a fresh host snapshot.
    GetSnapshot,
    /// Collect and return a fresh project discovery snapshot.
    GetProjects,
    /// Collect and return a fresh agent monitoring snapshot.
    GetAgents,
    /// Collect and return a fresh OpenSpec progress snapshot.
    GetOpenspec,
}

/// Request sent from the API to the collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolRequest {
    /// Protocol version used by the request.
    pub protocol_version: u32,
    /// Caller-supplied request identifier.
    pub request_id: String,
    /// Requested method.
    pub method: ProtocolMethod,
}

/// Stable protocol error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolErrorCode {
    /// Request JSON or required fields were invalid.
    InvalidRequest,
    /// Request exceeded the maximum allowed size.
    RequestTooLarge,
    /// Request protocol version is not supported.
    UnsupportedProtocolVersion,
    /// Request method is not supported.
    UnsupportedMethod,
    /// Host information could not be collected.
    CollectionFailed,
    /// Unexpected internal collector error.
    InternalError,
}

/// Outcome of a protocol request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ProtocolResult {
    /// Successful response carrying a host, project, agent, or OpenSpec snapshot.
    Ok {
        /// Collected host snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snapshot: Option<HostSnapshot>,
        /// Collected project discovery snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        projects: Option<ProjectDiscoverySnapshot>,
        /// Collected agent monitoring snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agents: Option<AgentMonitoringSnapshot>,
        /// Collected OpenSpec progress snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        openspec: Option<Box<OpenSpecSnapshot>>,
    },
    /// Structured protocol error response.
    Error {
        /// Stable error code.
        code: ProtocolErrorCode,
        /// Human-readable error message.
        message: String,
    },
}

/// Response sent from the collector to the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolResponse {
    /// Protocol version used by the response.
    pub protocol_version: u32,
    /// Matching request identifier when the request was parseable.
    pub request_id: Option<String>,
    /// Result payload or structured error.
    pub result: ProtocolResult,
}

impl ProtocolResponse {
    /// Build a successful snapshot response.
    #[must_use]
    pub fn ok(request_id: impl Into<String>, snapshot: HostSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: Some(snapshot),
                projects: None,
                agents: None,
                openspec: None,
            },
        }
    }

    /// Build a successful project snapshot response.
    #[must_use]
    pub fn ok_projects(request_id: impl Into<String>, projects: ProjectDiscoverySnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: Some(projects),
                agents: None,
                openspec: None,
            },
        }
    }

    /// Build a successful agent monitoring snapshot response.
    #[must_use]
    pub fn ok_agents(request_id: impl Into<String>, agents: AgentMonitoringSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: Some(agents),
                openspec: None,
            },
        }
    }

    /// Build a successful OpenSpec progress snapshot response.
    #[must_use]
    pub fn ok_openspec(request_id: impl Into<String>, openspec: OpenSpecSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: Some(Box::new(openspec)),
            },
        }
    }

    /// Build a structured error response.
    #[must_use]
    pub fn error(
        request_id: Option<String>,
        code: ProtocolErrorCode,
        message: impl Into<String>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            result: ProtocolResult::Error {
                code,
                message: message.into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> HostSnapshot {
        HostSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            hostname: "dev-container".to_owned(),
            os_name: "Arch Linux".to_owned(),
            os_version: Some("rolling".to_owned()),
            uptime_seconds: 42,
        }
    }

    #[test]
    fn host_snapshot_round_trips_with_expected_json_fields() {
        let snapshot = sample_snapshot();
        let value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(value["collected_at_unix_ms"], 1_700_000_000_000_u64);
        assert_eq!(value["environment"], "container");
        assert_eq!(value["hostname"], "dev-container");
        assert_eq!(value["os_name"], "Arch Linux");
        assert_eq!(value["os_version"], "rolling");
        assert_eq!(value["uptime_seconds"], 42);

        let decoded: HostSnapshot = serde_json::from_value(value).expect("snapshot deserializes");
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn optional_os_version_serializes_as_null() {
        let snapshot = HostSnapshot {
            os_version: None,
            environment: CollectionEnvironment::Host,
            ..sample_snapshot()
        };
        let value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(value["environment"], "host");
        assert!(value["os_version"].is_null());
        let decoded: HostSnapshot = serde_json::from_value(value).expect("snapshot deserializes");
        assert_eq!(decoded.os_version, None);
        assert_eq!(decoded.environment, CollectionEnvironment::Host);
    }

    #[test]
    fn protocol_request_and_response_round_trip() {
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "req-1".to_owned(),
            method: ProtocolMethod::GetSnapshot,
        };
        let request_value = serde_json::to_value(&request).expect("request serializes");
        assert_eq!(request_value["protocol_version"], 1);
        assert_eq!(request_value["request_id"], "req-1");
        assert_eq!(request_value["method"], "get_snapshot");
        let decoded: ProtocolRequest =
            serde_json::from_value(request_value).expect("request deserializes");
        assert_eq!(decoded, request);

        let response = ProtocolResponse::ok("req-1", sample_snapshot());
        let response_value = serde_json::to_value(&response).expect("response serializes");
        assert_eq!(response_value["protocol_version"], 1);
        assert_eq!(response_value["request_id"], "req-1");
        assert_eq!(response_value["result"]["status"], "ok");
        assert_eq!(
            response_value["result"]["snapshot"]["environment"],
            "container"
        );
        let decoded: ProtocolResponse =
            serde_json::from_value(response_value).expect("response deserializes");
        assert_eq!(decoded, response);
    }

    #[test]
    fn protocol_error_response_serializes_code() {
        let response = ProtocolResponse::error(
            None,
            ProtocolErrorCode::UnsupportedProtocolVersion,
            "unsupported protocol version",
        );
        let value = serde_json::to_value(&response).expect("response serializes");
        assert_eq!(value["request_id"], serde_json::Value::Null);
        assert_eq!(value["result"]["status"], "error");
        assert_eq!(value["result"]["code"], "unsupported_protocol_version");
        assert_eq!(value["result"]["message"], "unsupported protocol version");
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("response deserializes");
        assert_eq!(decoded, response);
    }

    #[test]
    fn collector_status_round_trips_and_serializes_freshness() {
        let status = CollectorStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: Some(1_700_000_000_500),
                last_success_unix_ms: Some(1_700_000_000_000),
                last_error: Some("connection refused".to_owned()),
            },
            freshness: SnapshotFreshness::Stale,
            snapshot_age_seconds: Some(31),
            snapshot: Some(sample_snapshot()),
        };
        let value = serde_json::to_value(&status).expect("status serializes");
        assert_eq!(value["collector"]["connected"], false);
        assert_eq!(value["collector"]["last_error"], "connection refused");
        assert_eq!(value["freshness"], "stale");
        assert_eq!(value["snapshot_age_seconds"], 31);
        assert_eq!(value["snapshot"]["environment"], "container");
        let decoded: CollectorStatusResponse =
            serde_json::from_value(value).expect("status deserializes");
        assert_eq!(decoded, status);

        for (freshness, expected) in [
            (SnapshotFreshness::Fresh, "fresh"),
            (SnapshotFreshness::Stale, "stale"),
            (SnapshotFreshness::Unavailable, "unavailable"),
        ] {
            assert_eq!(
                serde_json::to_value(freshness).expect("freshness serializes"),
                expected
            );
        }
    }

    #[test]
    fn status_optional_fields_serialize_as_null() {
        let status = CollectorStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: None,
                last_success_unix_ms: None,
                last_error: None,
            },
            freshness: SnapshotFreshness::Unavailable,
            snapshot_age_seconds: None,
            snapshot: None,
        };
        let value = serde_json::to_value(&status).expect("status serializes");
        assert!(value["collector"]["last_attempt_unix_ms"].is_null());
        assert!(value["collector"]["last_success_unix_ms"].is_null());
        assert!(value["collector"]["last_error"].is_null());
        assert!(value["snapshot_age_seconds"].is_null());
        assert!(value["snapshot"].is_null());
        let decoded: CollectorStatusResponse =
            serde_json::from_value(value).expect("status deserializes");
        assert_eq!(decoded, status);
    }

    fn sample_working_tree() -> WorkingTreeStatus {
        WorkingTreeStatus {
            clean: true,
            staged: 0,
            unstaged: 0,
            untracked: 0,
            conflicted: 0,
            has_conflicts: false,
        }
    }

    fn sample_projects() -> ProjectDiscoverySnapshot {
        ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            projects: vec![DiscoveredProject {
                name: "sample".to_owned(),
                path: "/tmp/sample".to_owned(),
                branch: Some("main".to_owned()),
                detached_head: false,
                head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                working_tree: sample_working_tree(),
                remote: RemoteInfo {
                    provider: RemoteProvider::Github,
                    sanitized_url: Some("github.com/example/sample".to_owned()),
                },
                worktrees: vec![ProjectWorktree {
                    path: "/tmp/sample-worktree".to_owned(),
                    branch: Some("feature".to_owned()),
                    detached_head: false,
                    head_commit: Some("abcdef0123456789abcdef0123456789abcdef01".to_owned()),
                    working_tree: sample_working_tree(),
                }],
            }],
            truncated: false,
        }
    }

    #[test]
    fn project_models_round_trip_with_expected_json_and_provider_names() {
        let projects = sample_projects();
        let value = serde_json::to_value(&projects).expect("projects serialize");
        assert_eq!(value["environment"], "container");
        assert_eq!(value["projects"][0]["name"], "sample");
        assert_eq!(value["projects"][0]["branch"], "main");
        assert_eq!(value["projects"][0]["detached_head"], false);
        assert_eq!(value["projects"][0]["remote"]["provider"], "github");
        assert_eq!(
            value["projects"][0]["remote"]["sanitized_url"],
            "github.com/example/sample"
        );
        assert_eq!(value["projects"][0]["worktrees"][0]["branch"], "feature");
        assert_eq!(value["truncated"], false);
        let decoded: ProjectDiscoverySnapshot =
            serde_json::from_value(value).expect("projects deserialize");
        assert_eq!(decoded, projects);

        for (provider, expected) in [
            (RemoteProvider::Github, "github"),
            (RemoteProvider::Gitlab, "gitlab"),
            (RemoteProvider::Other, "other"),
            (RemoteProvider::Unknown, "unknown"),
        ] {
            assert_eq!(
                serde_json::to_value(provider).expect("provider serializes"),
                expected
            );
        }
    }

    #[test]
    fn projects_status_round_trips_freshness_and_nulls() {
        let status = ProjectsStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: Some(1_700_000_000_500),
                last_success_unix_ms: Some(1_700_000_000_000),
                last_error: Some("unsupported method".to_owned()),
            },
            freshness: SnapshotFreshness::Stale,
            snapshot_age_seconds: Some(31),
            snapshot: Some(sample_projects()),
        };
        let value = serde_json::to_value(&status).expect("status serializes");
        assert_eq!(value["collector"]["connected"], false);
        assert_eq!(value["freshness"], "stale");
        assert_eq!(value["snapshot"]["projects"][0]["name"], "sample");
        let decoded: ProjectsStatusResponse =
            serde_json::from_value(value).expect("status deserializes");
        assert_eq!(decoded, status);

        let empty = ProjectsStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: None,
                last_success_unix_ms: None,
                last_error: None,
            },
            freshness: SnapshotFreshness::Unavailable,
            snapshot_age_seconds: None,
            snapshot: None,
        };
        let value = serde_json::to_value(&empty).expect("empty status serializes");
        assert!(value["snapshot"].is_null());
        assert!(value["snapshot_age_seconds"].is_null());
    }

    #[test]
    fn protocol_snapshot_compatibility_preserves_old_shape_and_decodes_old_json() {
        let response = ProtocolResponse::ok("req-old", sample_snapshot());
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_some());
        assert!(value["result"].get("projects").is_none());

        let old_json = serde_json::json!({
            "protocol_version": 1,
            "request_id": "legacy",
            "result": {
                "status": "ok",
                "snapshot": sample_snapshot()
            }
        });
        let decoded: ProtocolResponse =
            serde_json::from_value(old_json).expect("legacy response decodes");
        assert_eq!(decoded.request_id.as_deref(), Some("legacy"));
        assert!(matches!(
            decoded.result,
            ProtocolResult::Ok {
                snapshot: Some(_),
                projects: None,
                agents: None,
                openspec: None
            }
        ));
    }

    #[test]
    fn protocol_projects_request_and_response_round_trip() {
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "req-projects".to_owned(),
            method: ProtocolMethod::GetProjects,
        };
        let value = serde_json::to_value(&request).expect("request serializes");
        assert_eq!(value["method"], "get_projects");
        let decoded: ProtocolRequest = serde_json::from_value(value).expect("request deserializes");
        assert_eq!(decoded, request);

        let response = ProtocolResponse::ok_projects("req-projects", sample_projects());
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert_eq!(value["result"]["projects"]["projects"][0]["name"], "sample");
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("response deserializes");
        assert_eq!(decoded, response);
    }

    fn sample_agents() -> AgentMonitoringSnapshot {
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

    #[test]
    fn agent_models_round_trip_with_expected_json_and_enum_names() {
        let snapshot = sample_agents();
        let value = serde_json::to_value(&snapshot).expect("agents serialize");
        assert_eq!(value["environment"], "container");
        assert_eq!(value["stale_after_seconds"], 30);
        assert_eq!(value["retention_seconds"], 3600);
        assert_eq!(value["integrations"][0]["kind"], "pi_project_status_bridge");
        assert_eq!(value["integrations"][0]["status"], "active");
        assert_eq!(value["integrations"][1]["kind"], "workmux_native_status");
        assert_eq!(value["integrations"][1]["status"], "unsupported");
        assert_eq!(value["agents"][0]["agent_type"], "pi");
        assert_eq!(value["agents"][0]["reported_state"], "idle");
        assert_eq!(value["agents"][0]["state"], "idle");
        assert_eq!(value["agents"][0]["workspace"]["match_kind"], "project");
        let decoded: AgentMonitoringSnapshot =
            serde_json::from_value(value).expect("agents deserialize");
        assert_eq!(decoded, snapshot);

        for (state, expected) in [
            (AgentState::Working, "working"),
            (AgentState::Idle, "idle"),
            (AgentState::Waiting, "waiting"),
            (AgentState::Completed, "completed"),
            (AgentState::Error, "error"),
            (AgentState::Stale, "stale"),
            (AgentState::Unknown, "unknown"),
        ] {
            assert_eq!(
                serde_json::to_value(state).expect("state serializes"),
                expected
            );
        }
        for (status, expected) in [
            (AgentIntegrationStatus::Active, "active"),
            (AgentIntegrationStatus::Disabled, "disabled"),
            (AgentIntegrationStatus::Unavailable, "unavailable"),
            (AgentIntegrationStatus::Unsupported, "unsupported"),
        ] {
            assert_eq!(
                serde_json::to_value(status).expect("status serializes"),
                expected
            );
        }
        for (kind, expected) in [
            (
                AgentIntegrationKind::PiProjectStatusBridge,
                "pi_project_status_bridge",
            ),
            (
                AgentIntegrationKind::WorkmuxNativeStatus,
                "workmux_native_status",
            ),
        ] {
            assert_eq!(
                serde_json::to_value(kind).expect("kind serializes"),
                expected
            );
        }
        for (match_kind, expected) in [
            (AgentWorkspaceMatch::Project, "project"),
            (AgentWorkspaceMatch::Worktree, "worktree"),
            (AgentWorkspaceMatch::Unmatched, "unmatched"),
        ] {
            assert_eq!(
                serde_json::to_value(match_kind).expect("match kind serializes"),
                expected
            );
        }
    }

    #[test]
    fn agents_status_round_trips_freshness_and_nulls() {
        let status = AgentsStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: Some(1_700_000_000_500),
                last_success_unix_ms: Some(1_700_000_000_000),
                last_error: Some("unsupported method".to_owned()),
            },
            freshness: SnapshotFreshness::Stale,
            snapshot_age_seconds: Some(31),
            snapshot: Some(sample_agents()),
        };
        let value = serde_json::to_value(&status).expect("agents status serializes");
        assert_eq!(value["collector"]["connected"], false);
        assert_eq!(value["freshness"], "stale");
        assert_eq!(value["snapshot"]["agents"][0]["session_id"], "session-1");
        let decoded: AgentsStatusResponse =
            serde_json::from_value(value).expect("agents status deserializes");
        assert_eq!(decoded, status);
    }

    #[test]
    fn protocol_agents_request_and_response_round_trip_preserving_legacy() {
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "req-agents".to_owned(),
            method: ProtocolMethod::GetAgents,
        };
        let value = serde_json::to_value(&request).expect("request serializes");
        assert_eq!(value["method"], "get_agents");
        let decoded: ProtocolRequest = serde_json::from_value(value).expect("request deserializes");
        assert_eq!(decoded, request);

        let response = ProtocolResponse::ok_agents("req-agents", sample_agents());
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert!(value["result"].get("projects").is_none());
        assert_eq!(
            value["result"]["agents"]["agents"][0]["session_id"],
            "session-1"
        );
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("response deserializes");
        assert_eq!(decoded, response);

        let legacy = serde_json::json!({
            "protocol_version": 1,
            "request_id": "legacy",
            "result": {
                "status": "ok",
                "snapshot": sample_snapshot()
            }
        });
        let decoded: ProtocolResponse =
            serde_json::from_value(legacy).expect("legacy response decodes");
        assert!(matches!(
            decoded.result,
            ProtocolResult::Ok {
                snapshot: Some(_),
                projects: None,
                agents: None,
                openspec: None
            }
        ));
    }

    fn sample_openspec() -> OpenSpecSnapshot {
        OpenSpecSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            changes: vec![OpenSpecChange {
                name: "add-auth".to_owned(),
                state: OpenSpecChangeState::Implementation,
                artifacts: OpenSpecArtifactAvailability {
                    proposal: true,
                    design: true,
                    specs: false,
                    tasks: true,
                },
                total_tasks: 4,
                completed_tasks: 2,
                progress_percent: 50,
                workspace: OpenSpecWorkspaceAssociation {
                    project_name: "sample".to_owned(),
                    project_path: "/tmp/sample".to_owned(),
                    workspace_path: "/tmp/sample-worktree".to_owned(),
                    workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                    branch: Some("feat/auth".to_owned()),
                    detached_head: false,
                },
            }],
            truncated: false,
        }
    }

    #[test]
    fn openspec_models_round_trip_with_expected_json_and_metadata_only_fields() {
        let snapshot = sample_openspec();
        let value = serde_json::to_value(&snapshot).expect("openspec snapshot serializes");
        assert_eq!(value["environment"], "container");
        assert_eq!(value["changes"][0]["name"], "add-auth");
        assert_eq!(value["changes"][0]["state"], "implementation");
        assert_eq!(value["changes"][0]["artifacts"]["proposal"], true);
        assert_eq!(value["changes"][0]["artifacts"]["specs"], false);
        assert_eq!(value["changes"][0]["total_tasks"], 4);
        assert_eq!(value["changes"][0]["completed_tasks"], 2);
        assert_eq!(value["changes"][0]["progress_percent"], 50);
        assert_eq!(
            value["changes"][0]["workspace"]["workspace_kind"],
            "linked_worktree"
        );
        assert_eq!(value["changes"][0]["workspace"]["branch"], "feat/auth");
        assert_eq!(value["changes"][0]["workspace"]["detached_head"], false);
        let change_object = value["changes"][0]
            .as_object()
            .expect("change serializes as object");
        let expected_change_fields: std::collections::BTreeSet<&str> = [
            "name",
            "state",
            "artifacts",
            "total_tasks",
            "completed_tasks",
            "progress_percent",
            "workspace",
        ]
        .into_iter()
        .collect();
        assert_eq!(
            change_object
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            expected_change_fields
        );
        let encoded = serde_json::to_string(&snapshot).expect("openspec snapshot encodes");
        assert!(!encoded.contains("description"));
        assert!(!encoded.contains("spec_content"));
        let decoded: OpenSpecSnapshot =
            serde_json::from_value(value).expect("openspec snapshot deserializes");
        assert_eq!(decoded, snapshot);

        for (state, expected) in [
            (OpenSpecChangeState::Planning, "planning"),
            (OpenSpecChangeState::Implementation, "implementation"),
            (OpenSpecChangeState::TasksComplete, "tasks_complete"),
            (OpenSpecChangeState::Archived, "archived"),
        ] {
            assert_eq!(
                serde_json::to_value(state).expect("state serializes"),
                expected
            );
        }
        for (kind, expected) in [
            (OpenSpecWorkspaceKind::MainWorktree, "main_worktree"),
            (OpenSpecWorkspaceKind::LinkedWorktree, "linked_worktree"),
        ] {
            assert_eq!(
                serde_json::to_value(kind).expect("workspace kind serializes"),
                expected
            );
        }

        let status = OpenSpecStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: Some(1_700_000_000_500),
                last_success_unix_ms: Some(1_700_000_000_000),
                last_error: Some("unsupported method".to_owned()),
            },
            freshness: SnapshotFreshness::Stale,
            snapshot_age_seconds: Some(31),
            snapshot: Some(snapshot),
        };
        let value = serde_json::to_value(&status).expect("openspec status serializes");
        assert_eq!(value["freshness"], "stale");
        assert_eq!(value["snapshot"]["changes"][0]["name"], "add-auth");
        let decoded: OpenSpecStatusResponse =
            serde_json::from_value(value).expect("openspec status deserializes");
        assert_eq!(decoded, status);

        let empty = OpenSpecStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: None,
                last_success_unix_ms: None,
                last_error: None,
            },
            freshness: SnapshotFreshness::Unavailable,
            snapshot_age_seconds: None,
            snapshot: None,
        };
        let value = serde_json::to_value(&empty).expect("empty openspec status serializes");
        assert!(value["snapshot"].is_null());
        assert!(value["snapshot_age_seconds"].is_null());
    }

    #[test]
    fn protocol_openspec_request_and_response_round_trip_preserving_other_methods() {
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "req-openspec".to_owned(),
            method: ProtocolMethod::GetOpenspec,
        };
        let value = serde_json::to_value(&request).expect("request serializes");
        assert_eq!(value["method"], "get_openspec");
        let decoded: ProtocolRequest = serde_json::from_value(value).expect("request deserializes");
        assert_eq!(decoded, request);

        let response = ProtocolResponse::ok_openspec("req-openspec", sample_openspec());
        let value = serde_json::to_value(&response).expect("response serializes");
        assert!(value["result"].get("snapshot").is_none());
        assert!(value["result"].get("projects").is_none());
        assert!(value["result"].get("agents").is_none());
        assert_eq!(
            value["result"]["openspec"]["changes"][0]["name"],
            "add-auth"
        );
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("response deserializes");
        assert_eq!(decoded, response);

        let legacy = serde_json::json!({
            "protocol_version": 1,
            "request_id": "legacy",
            "result": {
                "status": "ok",
                "agents": sample_agents()
            }
        });
        let decoded: ProtocolResponse =
            serde_json::from_value(legacy).expect("legacy agent response decodes");
        assert!(matches!(
            decoded.result,
            ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: Some(_),
                openspec: None
            }
        ));

        for (method, expected) in [
            (ProtocolMethod::GetSnapshot, "get_snapshot"),
            (ProtocolMethod::GetProjects, "get_projects"),
            (ProtocolMethod::GetAgents, "get_agents"),
            (ProtocolMethod::GetOpenspec, "get_openspec"),
        ] {
            assert_eq!(
                serde_json::to_value(method).expect("method serializes"),
                expected
            );
        }
    }
}

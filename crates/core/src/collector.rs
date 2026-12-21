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
    /// Optional additive read-only Git lifecycle metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<crate::lifecycle::WorktreeLifecycle>,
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
    /// Additive workspace publisher/bridge status, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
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
    /// Additive workspace publisher/bridge status, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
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
    /// Additive workspace publisher/bridge status, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
}

/// Availability of an individual metric or related metric group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricStatus {
    /// The value was collected successfully.
    Available,
    /// A supported metric could not be collected.
    Unavailable,
    /// The metric is not supported in this environment.
    Unsupported,
    /// The metric does not apply, such as swap usage without swap.
    NotApplicable,
}

/// A metric value paired with its explicit availability.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricValue<T> {
    /// Collected value, absent unless available.
    pub value: Option<T>,
    /// Metric availability state.
    pub status: MetricStatus,
    /// Sanitized explanation for a non-available value.
    pub reason: Option<String>,
}

/// Validates values before they can be serialized as available metrics.
#[doc(hidden)]
pub trait MetricValueValidation {
    /// Whether this value is valid and finite where applicable.
    fn is_valid_metric(&self) -> bool;
}

macro_rules! impl_valid_integer_metric {
    ($($kind:ty),+ $(,)?) => {
        $(
            impl MetricValueValidation for $kind {
                fn is_valid_metric(&self) -> bool {
                    true
                }
            }
        )+
    };
}

impl_valid_integer_metric!(u8, u16, u32, u64, usize, i8, i16, i32, i64);

impl MetricValueValidation for f64 {
    fn is_valid_metric(&self) -> bool {
        self.is_finite()
    }
}

impl MetricValueValidation for f32 {
    fn is_valid_metric(&self) -> bool {
        self.is_finite()
    }
}

impl<T> Serialize for MetricValue<T>
where
    T: Serialize + MetricValueValidation,
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::{Error as _, SerializeStruct as _};

        if self
            .value
            .as_ref()
            .is_some_and(|value| !value.is_valid_metric())
        {
            return Err(S::Error::custom("metric value is not finite or valid"));
        }
        if self.status == MetricStatus::Available && self.value.is_none() {
            return Err(S::Error::custom("available metric has no value"));
        }
        if self.status != MetricStatus::Available && self.value.is_some() {
            return Err(S::Error::custom("unavailable metric has a value"));
        }

        let mut state = serializer.serialize_struct("MetricValue", 3)?;
        state.serialize_field("value", &self.value)?;
        state.serialize_field("status", &self.status)?;
        state.serialize_field("reason", &self.reason)?;
        state.end()
    }
}

impl<T> MetricValue<T> {
    /// Construct an available metric.
    #[must_use]
    pub fn available(value: T) -> Self {
        Self {
            value: Some(value),
            status: MetricStatus::Available,
            reason: None,
        }
    }

    /// Construct a metric with no value and an explicit state.
    #[must_use]
    pub fn unavailable(status: MetricStatus, reason: impl Into<String>) -> Self {
        Self {
            value: None,
            status,
            reason: Some(reason.into()),
        }
    }
}

/// System load averages over the standard three intervals.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoadAverages {
    /// One-minute load average.
    pub one: f64,
    /// Five-minute load average.
    pub five: f64,
    /// Fifteen-minute load average.
    pub fifteen: f64,
}

impl MetricValueValidation for LoadAverages {
    fn is_valid_metric(&self) -> bool {
        self.one.is_finite() && self.five.is_finite() && self.fifteen.is_finite()
    }
}

/// CPU identity, utilization, and load measurements.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpuMetrics {
    /// CPU model name when exposed by the kernel.
    pub model: Option<String>,
    /// Number of logical CPUs.
    pub logical_cores: MetricValue<u32>,
    /// Overall utilization measured across a counter delta.
    pub usage_percent: MetricValue<f64>,
    /// Load averages; these are not a utilization percentage.
    pub load_averages: MetricValue<LoadAverages>,
}

/// Physical memory measurements in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MemoryUsage {
    /// Total physical memory.
    pub total_bytes: u64,
    /// Memory available for new workloads without swapping.
    pub available_bytes: u64,
    /// Derived total minus available memory.
    pub used_bytes: u64,
    /// Derived used percentage of total memory.
    pub used_percent: f64,
}

impl MetricValueValidation for MemoryUsage {
    fn is_valid_metric(&self) -> bool {
        self.used_percent.is_finite()
    }
}

/// Swap measurements in bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwapUsage {
    /// Total configured swap.
    pub total_bytes: u64,
    /// Free swap.
    pub free_bytes: u64,
    /// Derived used swap.
    pub used_bytes: u64,
    /// Used percentage, or not applicable when no swap is configured.
    pub used_percent: MetricValue<f64>,
}

impl MetricValueValidation for SwapUsage {
    fn is_valid_metric(&self) -> bool {
        self.used_percent
            .value
            .is_none_or(|value| value.is_finite())
    }
}

/// Capacity measurements for one configured mount point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiskUsage {
    /// Total filesystem capacity.
    pub total_bytes: u64,
    /// Capacity available to unprivileged processes.
    pub available_bytes: u64,
    /// Derived used capacity.
    pub used_bytes: u64,
    /// Derived used percentage of total capacity.
    pub used_percent: f64,
}

impl MetricValueValidation for DiskUsage {
    fn is_valid_metric(&self) -> bool {
        self.used_percent.is_finite()
    }
}

/// Disk measurements and availability for a configured path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MountMetrics {
    /// Configured absolute mount path.
    pub path: String,
    /// Capacity values or an availability failure.
    pub usage: MetricValue<DiskUsage>,
}

/// Read-only system resource snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemSnapshot {
    /// Basic identity and provenance collected with this resource sample.
    #[serde(flatten)]
    pub host: HostSnapshot,
    /// Resource sampling start in milliseconds since the Unix epoch.
    pub sample_started_at_unix_ms: u64,
    /// Resource sampling completion in milliseconds since the Unix epoch.
    pub sample_completed_at_unix_ms: u64,
    /// CPU identity and utilization.
    pub cpu: CpuMetrics,
    /// Physical memory usage.
    pub memory: MetricValue<MemoryUsage>,
    /// Swap usage.
    pub swap: MetricValue<SwapUsage>,
    /// Supported CPU temperature in degrees Celsius.
    pub temperature_celsius: MetricValue<f64>,
    /// Configured mount-point measurements.
    pub mounts: Vec<MountMetrics>,
    /// Whether collection or response trimming omitted mount entries.
    pub truncated: bool,
}

/// Response body for `GET /api/system`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached system snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached system snapshot, when available.
    pub snapshot: Option<SystemSnapshot>,
}

/// Docker metadata bridge snapshot schema version.
pub const DOCKER_METADATA_SCHEMA_VERSION: u32 = 1;
/// Default maximum Docker metadata snapshot file size in bytes.
pub const DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES: usize = 262_144;
/// Hard maximum accepted Docker metadata snapshot file size in bytes.
pub const MAX_DOCKER_METADATA_MAX_FILE_BYTES: usize = 1_048_576;
/// Default age after which a Docker metadata snapshot is stale, in seconds.
pub const DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS: u64 = 30;
/// Default Docker metadata publish interval in seconds.
pub const DEFAULT_DOCKER_PUBLISH_INTERVAL_SECS: u64 = 5;
/// Minimum accepted Docker metadata publish interval in seconds.
pub const MIN_DOCKER_PUBLISH_INTERVAL_SECS: u64 = 1;
/// Maximum accepted Docker metadata publish interval in seconds.
pub const MAX_DOCKER_PUBLISH_INTERVAL_SECS: u64 = 300;
/// Maximum accepted containers in a Docker metadata snapshot.
pub const MAX_DOCKER_METADATA_CONTAINERS: usize = 100;
/// Maximum accepted port entries per container.
pub const MAX_DOCKER_CONTAINER_PORTS: usize = 32;

/// Availability of the Docker integration rather than collector connectivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockerStatus {
    /// Monitoring was not enabled.
    Disabled,
    /// Docker inventory was collected successfully.
    Available,
    /// Monitoring is enabled but Docker cannot currently be queried.
    Unavailable,
    /// Docker monitoring is unsupported in this collection environment.
    Unsupported,
}

/// Docker integration state and sanitized failure reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerAvailability {
    /// Current integration state.
    pub status: DockerStatus,
    /// Sanitized detail for disabled, unsupported, or unavailable states.
    pub reason: Option<String>,
}

/// Normalized Docker container lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerState {
    /// Created but not started.
    Created,
    /// Restarting.
    Restarting,
    /// Running.
    Running,
    /// Being removed.
    Removing,
    /// Paused.
    Paused,
    /// Exited.
    Exited,
    /// Dead.
    Dead,
    /// Unrecognized state.
    Unknown,
}

/// Container health-check state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerHealth {
    /// No health check is configured.
    None,
    /// Health check is starting.
    Starting,
    /// Container is healthy.
    Healthy,
    /// Container is unhealthy.
    Unhealthy,
    /// Health could not be determined.
    Unknown,
}

/// Explicit shared-service classification from exact local configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedServiceKind {
    /// PostgreSQL service.
    #[serde(rename = "postgresql")]
    PostgreSql,
    /// Redis service.
    Redis,
    /// Another explicitly configured service.
    Other,
}

/// Transport protocol for an allowlisted container port entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortProtocol {
    /// TCP port.
    Tcp,
    /// UDP port.
    Udp,
    /// SCTP port.
    Sctp,
}

/// Allowlisted container port mapping without host bind addresses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerPort {
    /// Container-side port number.
    pub container_port: u16,
    /// Transport protocol.
    pub protocol: PortProtocol,
    /// Optional published host port; host bind addresses are never retained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_port: Option<u16>,
}

/// Optional one-shot resource measurements for one container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerStatistics {
    /// Daemon statistics sample time in milliseconds since the Unix epoch.
    pub sampled_at_unix_ms: Option<u64>,
    /// Container-scoped CPU percentage; values above 100 use multiple cores.
    pub cpu_percent: MetricValue<f64>,
    /// Container memory used after cgroup cache adjustment.
    pub memory_used_bytes: MetricValue<u64>,
    /// Container memory limit.
    pub memory_limit_bytes: MetricValue<u64>,
    /// Container memory used as a percentage of its limit.
    pub memory_usage_percent: MetricValue<f64>,
}

/// Allowlisted inventory and usage data for one Docker container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerRecord {
    /// Stable Docker container identifier.
    pub id: String,
    /// Normalized container name without a leading slash.
    pub name: String,
    /// Image reference supplied by Docker inventory.
    pub image: String,
    /// Normalized lifecycle state.
    pub state: ContainerState,
    /// Health-check state.
    pub health: ContainerHealth,
    /// Creation time in milliseconds since the Unix epoch.
    pub created_at_unix_ms: Option<u64>,
    /// Current running uptime, absent for stopped or unknown start times.
    pub uptime_seconds: Option<u64>,
    /// Whether standard DevContainer metadata was present.
    pub devcontainer: bool,
    /// Exact configured shared-service kind.
    pub shared_service: Option<SharedServiceKind>,
    /// Bounded, deduplicated allowlisted port mappings; absent for older collectors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ports: Option<Vec<ContainerPort>>,
    /// Optional container-scoped statistics.
    pub statistics: ContainerStatistics,
}

/// Read-only Docker inventory snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerSnapshot {
    /// Collection time in milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Docker integration availability.
    pub docker: DockerAvailability,
    /// Bounded and deterministically sorted containers.
    pub containers: Vec<ContainerRecord>,
    /// Explicit running container count; absent for older collectors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_count: Option<u32>,
    /// Explicit non-running/stopped container count; absent for older collectors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_count: Option<u32>,
    /// Whether collection or response trimming omitted containers or optional work.
    pub truncated: bool,
}

/// Source of Docker metadata reported to the API and dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockerMetadataSource {
    /// Docker monitoring is disabled.
    Disabled,
    /// Explicit native-host development direct collection.
    DirectDevelopment,
    /// Restricted Docker metadata bridge.
    Bridge,
}

/// Additive Docker metadata source/freshness status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerMetadataStatus {
    /// Source of Docker metadata.
    pub source: DockerMetadataSource,
    /// Publisher-derived freshness when applicable.
    pub freshness: SnapshotFreshness,
    /// Publisher publication timestamp in milliseconds since Unix epoch.
    pub published_at_unix_ms: Option<u64>,
    /// Age of the publisher snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Publisher sequence number within a publisher run.
    pub sequence: Option<u64>,
    /// Publisher crate version string.
    pub publisher_version: Option<String>,
    /// Whether optional Docker collection work was incomplete.
    pub partial: bool,
    /// Whether any inventory or port results were truncated.
    pub truncated: bool,
    /// Sanitized bridge or validation error when unavailable.
    pub error: Option<String>,
}

impl DockerMetadataStatus {
    /// Build a disabled status for default/disabled monitoring.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            source: DockerMetadataSource::Disabled,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            error: None,
        }
    }

    /// Build an unavailable status for a rejected or missing bridge snapshot.
    #[must_use]
    pub fn bridge_unavailable(error: impl Into<String>) -> Self {
        Self {
            source: DockerMetadataSource::Bridge,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            error: Some(sanitize_docker_reason(error.into())),
        }
    }
}

/// Strict versioned Docker metadata snapshot published over the bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerMetadataFile {
    /// Snapshot schema version.
    pub schema_version: u32,
    /// Publisher binary version.
    pub publisher_version: String,
    /// Monotonic sequence number within a publisher run.
    pub sequence: u64,
    /// Publication timestamp in milliseconds since Unix epoch.
    pub published_at_unix_ms: u64,
    /// Collection timestamp in milliseconds since Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Publisher collection provenance (`host` or `container`).
    pub environment: CollectionEnvironment,
    /// Docker availability state and sanitized reason.
    pub docker: DockerAvailability,
    /// Bounded, sorted allowlisted containers.
    pub containers: Vec<ContainerRecord>,
    /// Running container count derived from published containers.
    pub running_count: u32,
    /// Non-running/stopped container count derived from published containers.
    pub stopped_count: u32,
    /// Whether optional collection work was incomplete.
    pub partial: bool,
    /// Whether bounded inventory or port data was truncated.
    pub truncated: bool,
}

impl DockerMetadataFile {
    /// Validate schema version, bounds, timestamps, ports, metrics, and counts.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != DOCKER_METADATA_SCHEMA_VERSION {
            return Err(format!(
                "unsupported Docker metadata schema version {}",
                self.schema_version
            ));
        }
        if self.publisher_version.trim().is_empty()
            || self.publisher_version.len() > 128
            || self
                .publisher_version
                .chars()
                .any(|character| character.is_control())
        {
            return Err("invalid Docker publisher_version".to_owned());
        }
        if self.sequence == 0 {
            return Err("Docker metadata sequence must be greater than zero".to_owned());
        }
        if self.published_at_unix_ms == 0 || self.collected_at_unix_ms == 0 {
            return Err("Docker metadata timestamps must be greater than zero".to_owned());
        }
        if self.collected_at_unix_ms > self.published_at_unix_ms {
            return Err("Docker metadata collection timestamp exceeds publication time".to_owned());
        }
        if let Some(reason) = &self.docker.reason {
            validate_snapshot_text("docker reason", reason, 256)?;
        }
        if self.containers.len() > MAX_DOCKER_METADATA_CONTAINERS {
            return Err("Docker metadata contains too many containers".to_owned());
        }
        let mut running = 0_u32;
        let mut stopped = 0_u32;
        let mut had_ports = false;
        let mut all_have_ports = true;
        for container in &self.containers {
            validate_snapshot_text("container id", &container.id, 64)?;
            if !(12..=64).contains(&container.id.len())
                || !container.id.chars().all(|ch| ch.is_ascii_hexdigit())
                || container.id.chars().any(|ch| ch.is_ascii_uppercase())
            {
                return Err("invalid Docker container id".to_owned());
            }
            validate_snapshot_text("container name", &container.name, 256)?;
            validate_snapshot_text("container image", &container.image, 512)?;
            if let Some(ports) = &container.ports {
                had_ports = true;
                if ports.len() > MAX_DOCKER_CONTAINER_PORTS {
                    return Err("Docker container has too many ports".to_owned());
                }
                let mut previous: Option<&ContainerPort> = None;
                for port in ports {
                    if port.container_port == 0 || port.host_port == Some(0) {
                        return Err("Docker container port must be greater than zero".to_owned());
                    }
                    if previous.is_some_and(|value| value >= port) {
                        return Err("Docker container ports must be unique and sorted".to_owned());
                    }
                    previous = Some(port);
                }
            } else {
                all_have_ports = false;
            }
            validate_container_statistics(container)?;
            if container.state == ContainerState::Running {
                running = running.saturating_add(1);
            } else {
                stopped = stopped.saturating_add(1);
            }
        }
        if had_ports && !all_have_ports {
            return Err("Docker metadata containers mix port presence".to_owned());
        }
        if self.running_count != running || self.stopped_count != stopped {
            return Err("Docker metadata counts do not match containers".to_owned());
        }
        Ok(())
    }
}

fn validate_snapshot_text(label: &str, value: &str, max_len: usize) -> Result<(), String> {
    if value.trim().is_empty()
        || value.len() > max_len
        || value.chars().any(|character| character.is_control())
    {
        return Err(format!("invalid Docker {label}"));
    }
    Ok(())
}

fn validate_metric<T>(label: &str, metric: &MetricValue<T>) -> Result<(), String> {
    if metric.status == MetricStatus::Available {
        if metric.value.is_none() || metric.reason.is_some() {
            return Err(format!("invalid available Docker {label} metric"));
        }
    } else if metric.value.is_some() || metric.reason.is_none() {
        return Err(format!("invalid unavailable Docker {label} metric"));
    }
    if let Some(reason) = &metric.reason {
        validate_snapshot_text("metric reason", reason, 256)?;
    }
    Ok(())
}

fn validate_container_statistics(container: &ContainerRecord) -> Result<(), String> {
    let stats = &container.statistics;
    validate_metric("cpu_percent", &stats.cpu_percent)?;
    validate_metric("memory_used_bytes", &stats.memory_used_bytes)?;
    validate_metric("memory_limit_bytes", &stats.memory_limit_bytes)?;
    validate_metric("memory_usage_percent", &stats.memory_usage_percent)?;
    if let Some(cpu) = stats.cpu_percent.value {
        if !cpu.is_finite() || cpu < 0.0 {
            return Err("invalid Docker CPU metric value".to_owned());
        }
    }
    if let Some(memory) = stats.memory_usage_percent.value {
        if !memory.is_finite() || memory < 0.0 {
            return Err("invalid Docker memory metric value".to_owned());
        }
    }
    Ok(())
}

/// Preserve only a short sanitized Docker metadata reason string.
#[must_use]
pub fn sanitize_docker_reason(reason: String) -> String {
    let sanitized: String = reason
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        "Docker metadata unavailable".to_owned()
    } else if trimmed.len() <= 256 {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(256).collect()
    }
}

/// Response body for `GET /api/containers`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainersStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached container snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached container snapshot, when available.
    pub snapshot: Option<ContainerSnapshot>,
    /// Additive Docker metadata source/freshness status when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docker_metadata: Option<DockerMetadataStatus>,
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
    /// Collect and return a fresh system resource snapshot.
    GetSystem,
    /// Collect and return a fresh Docker container snapshot.
    GetContainers,
    /// Collect and return dedicated hybrid AI usage metadata.
    GetAiUsage,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ProtocolResult {
    /// Successful response carrying one requested domain snapshot.
    Ok {
        /// Collected host snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snapshot: Option<Box<HostSnapshot>>,
        /// Collected project discovery snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        projects: Option<Box<ProjectDiscoverySnapshot>>,
        /// Collected agent monitoring snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agents: Option<Box<AgentMonitoringSnapshot>>,
        /// Collected OpenSpec progress snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        openspec: Option<Box<OpenSpecSnapshot>>,
        /// Collected system resource snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        system: Option<Box<SystemSnapshot>>,
        /// Collected Docker container snapshot, when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        containers: Option<Box<ContainerSnapshot>>,
        /// Additive workspace publisher/bridge status when applicable.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
        /// Additive Docker metadata bridge status when applicable.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        docker_metadata: Option<DockerMetadataStatus>,
        /// Dedicated hybrid AI usage bridge snapshot when requested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ai_usage: Option<Box<crate::ai_usage::AiUsageBridgeFile>>,
        /// Additive AI usage metadata status when applicable.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ai_usage_metadata: Option<crate::ai_usage::AiUsageMetadataStatus>,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
                snapshot: Some(Box::new(snapshot)),
                projects: None,
                agents: None,
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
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
                projects: Some(Box::new(projects)),
                agents: None,
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful project snapshot response with optional publisher status.
    #[must_use]
    pub fn ok_projects_with_metadata(
        request_id: impl Into<String>,
        projects: Option<ProjectDiscoverySnapshot>,
        workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: projects.map(Box::new),
                agents: None,
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful agent snapshot response with optional publisher status.
    #[must_use]
    pub fn ok_agents_with_metadata(
        request_id: impl Into<String>,
        agents: Option<AgentMonitoringSnapshot>,
        workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: agents.map(Box::new),
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful OpenSpec snapshot response with optional publisher status.
    #[must_use]
    pub fn ok_openspec_with_metadata(
        request_id: impl Into<String>,
        openspec: Option<OpenSpecSnapshot>,
        workspace_metadata: Option<crate::workspace::WorkspaceMetadataStatus>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: openspec.map(Box::new),
                system: None,
                containers: None,
                workspace_metadata,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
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
                agents: Some(Box::new(agents)),
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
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
                system: None,
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful system resource snapshot response.
    #[must_use]
    pub fn ok_system(request_id: impl Into<String>, system: SystemSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: None,
                system: Some(Box::new(system)),
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful Docker container snapshot response.
    #[must_use]
    pub fn ok_containers(request_id: impl Into<String>, containers: ContainerSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: None,
                system: None,
                containers: Some(Box::new(containers)),
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: None,
                ai_usage_metadata: None,
            },
        }
    }

    /// Build a successful hybrid AI usage response with additive bridge status.
    #[must_use]
    pub fn ok_ai_usage_with_metadata(
        request_id: impl Into<String>,
        ai_usage: Option<crate::ai_usage::AiUsageBridgeFile>,
        ai_usage_metadata: Option<crate::ai_usage::AiUsageMetadataStatus>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: None,
                system: None,
                containers: None,
                workspace_metadata: None,
                docker_metadata: None,
                ai_usage: ai_usage.map(Box::new),
                ai_usage_metadata,
            },
        }
    }

    /// Build a successful Docker container snapshot response with additive bridge status.
    #[must_use]
    pub fn ok_containers_with_metadata(
        request_id: impl Into<String>,
        containers: ContainerSnapshot,
        docker_metadata: Option<DockerMetadataStatus>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok {
                snapshot: None,
                projects: None,
                agents: None,
                openspec: None,
                system: None,
                containers: Some(Box::new(containers)),
                workspace_metadata: None,
                docker_metadata,
                ai_usage: None,
                ai_usage_metadata: None,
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
                    lifecycle: None,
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
            workspace_metadata: None,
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
            workspace_metadata: None,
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
                openspec: None,
                ..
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
            workspace_metadata: None,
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
                openspec: None,
                ..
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
            workspace_metadata: None,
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
            workspace_metadata: None,
        };
        let value = serde_json::to_value(&empty).expect("empty openspec status serializes");
        assert!(value["snapshot"].is_null());
        assert!(value["snapshot_age_seconds"].is_null());
    }

    fn sample_containers() -> ContainerSnapshot {
        ContainerSnapshot {
            collected_at_unix_ms: 1_700_000_000_100,
            environment: CollectionEnvironment::Host,
            docker: DockerAvailability {
                status: DockerStatus::Available,
                reason: None,
            },
            containers: vec![ContainerRecord {
                id: "0123456789abcdef".to_owned(),
                name: "shared-postgres".to_owned(),
                image: "postgres:18".to_owned(),
                state: ContainerState::Running,
                health: ContainerHealth::Healthy,
                created_at_unix_ms: Some(1_699_999_000_000),
                uptime_seconds: Some(1_100),
                devcontainer: true,
                shared_service: Some(SharedServiceKind::PostgreSql),
                ports: Some(vec![ContainerPort {
                    container_port: 5432,
                    protocol: PortProtocol::Tcp,
                    host_port: Some(15432),
                }]),
                statistics: ContainerStatistics {
                    sampled_at_unix_ms: Some(1_700_000_000_090),
                    cpu_percent: MetricValue::available(125.0),
                    memory_used_bytes: MetricValue::available(512),
                    memory_limit_bytes: MetricValue::available(1_024),
                    memory_usage_percent: MetricValue::available(50.0),
                },
            }],
            running_count: Some(1),
            stopped_count: Some(0),
            truncated: false,
        }
    }

    #[test]
    fn container_models_round_trip_with_only_allowlisted_fields() {
        let snapshot = sample_containers();
        let value = serde_json::to_value(&snapshot).expect("containers serialize");
        assert_eq!(value["docker"]["status"], "available");
        assert_eq!(value["containers"][0]["state"], "running");
        assert_eq!(value["containers"][0]["health"], "healthy");
        assert_eq!(value["containers"][0]["shared_service"], "postgresql");
        assert_eq!(
            value["containers"][0]["statistics"]["cpu_percent"]["value"],
            125.0
        );
        let record = value["containers"][0]
            .as_object()
            .expect("container is an object");
        let expected_fields: std::collections::BTreeSet<&str> = [
            "id",
            "name",
            "image",
            "state",
            "health",
            "created_at_unix_ms",
            "uptime_seconds",
            "devcontainer",
            "shared_service",
            "ports",
            "statistics",
        ]
        .into_iter()
        .collect();
        assert_eq!(
            record
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            expected_fields
        );
        let encoded = serde_json::to_string(&snapshot).expect("containers encode");
        for forbidden in [
            "environment_variables",
            "SECRET",
            "mounts",
            "logs",
            "labels",
        ] {
            assert!(!encoded.contains(forbidden));
        }
        let decoded: ContainerSnapshot =
            serde_json::from_value(value).expect("containers deserialize");
        assert_eq!(decoded, snapshot);

        let status = ContainersStatusResponse {
            collector: CollectorConnectivity {
                connected: true,
                last_attempt_unix_ms: Some(1_700_000_000_100),
                last_success_unix_ms: Some(1_700_000_000_100),
                last_error: None,
            },
            freshness: SnapshotFreshness::Fresh,
            snapshot_age_seconds: Some(0),
            snapshot: Some(snapshot),
            docker_metadata: Some(DockerMetadataStatus::disabled()),
        };
        let value = serde_json::to_value(&status).expect("container status serializes");
        let decoded: ContainersStatusResponse =
            serde_json::from_value(value).expect("container status deserializes");
        assert_eq!(decoded, status);
    }

    #[test]
    fn legacy_container_snapshot_without_additive_fields_deserializes() {
        let legacy = serde_json::json!({
            "collected_at_unix_ms": 1,
            "environment": "host",
            "docker": { "status": "available", "reason": null },
            "containers": [{
                "id": "0123456789abcdef",
                "name": "legacy",
                "image": "fixture",
                "state": "running",
                "health": "none",
                "created_at_unix_ms": 1,
                "uptime_seconds": 1,
                "devcontainer": false,
                "shared_service": null,
                "statistics": {
                    "sampled_at_unix_ms": null,
                    "cpu_percent": { "value": null, "status": "unavailable", "reason": "x" },
                    "memory_used_bytes": { "value": null, "status": "unavailable", "reason": "x" },
                    "memory_limit_bytes": { "value": null, "status": "unavailable", "reason": "x" },
                    "memory_usage_percent": { "value": null, "status": "unavailable", "reason": "x" }
                }
            }],
            "truncated": false
        });
        let decoded: ContainerSnapshot = serde_json::from_value(legacy).expect("legacy decodes");
        assert_eq!(decoded.running_count, None);
        assert_eq!(decoded.stopped_count, None);
        assert_eq!(decoded.containers[0].ports, None);
    }

    #[test]
    fn docker_metadata_file_rejects_unknown_fields_and_invalid_counts() {
        let file = DockerMetadataFile {
            schema_version: DOCKER_METADATA_SCHEMA_VERSION,
            publisher_version: "0.1.0".to_owned(),
            sequence: 1,
            published_at_unix_ms: 1_000,
            collected_at_unix_ms: 1_000,
            environment: CollectionEnvironment::Host,
            docker: DockerAvailability {
                status: DockerStatus::Available,
                reason: None,
            },
            containers: Vec::new(),
            running_count: 0,
            stopped_count: 0,
            partial: false,
            truncated: false,
        };
        file.validate().expect("valid empty file");
        let mut value = serde_json::to_value(&file).unwrap();
        value["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<DockerMetadataFile>(value).is_err());
        let mut bad = file.clone();
        bad.running_count = 1;
        assert!(bad.validate().is_err());
    }

    fn sample_system() -> SystemSnapshot {
        SystemSnapshot {
            host: sample_snapshot(),
            sample_started_at_unix_ms: 1_700_000_000_000,
            sample_completed_at_unix_ms: 1_700_000_000_100,
            cpu: CpuMetrics {
                model: Some("Test CPU".to_owned()),
                logical_cores: MetricValue::available(8),
                usage_percent: MetricValue::available(25.5),
                load_averages: MetricValue::available(LoadAverages {
                    one: 1.0,
                    five: 0.5,
                    fifteen: 0.25,
                }),
            },
            memory: MetricValue::available(MemoryUsage {
                total_bytes: 1_000,
                available_bytes: 250,
                used_bytes: 750,
                used_percent: 75.0,
            }),
            swap: MetricValue::available(SwapUsage {
                total_bytes: 0,
                free_bytes: 0,
                used_bytes: 0,
                used_percent: MetricValue::unavailable(
                    MetricStatus::NotApplicable,
                    "swap is not configured",
                ),
            }),
            temperature_celsius: MetricValue::unavailable(
                MetricStatus::Unsupported,
                "no supported CPU temperature sensor",
            ),
            mounts: vec![MountMetrics {
                path: "/".to_owned(),
                usage: MetricValue::available(DiskUsage {
                    total_bytes: 2_000,
                    available_bytes: 500,
                    used_bytes: 1_500,
                    used_percent: 75.0,
                }),
            }],
            truncated: false,
        }
    }

    #[test]
    fn system_models_round_trip_with_availability_and_flattened_identity() {
        let snapshot = sample_system();
        let value = serde_json::to_value(&snapshot).expect("system serializes");
        assert_eq!(value["hostname"], "dev-container");
        assert_eq!(value["environment"], "container");
        assert_eq!(value["sample_completed_at_unix_ms"], 1_700_000_000_100_u64);
        assert_eq!(value["cpu"]["usage_percent"]["value"], 25.5);
        assert_eq!(
            value["temperature_celsius"]["value"],
            serde_json::Value::Null
        );
        assert_eq!(value["temperature_celsius"]["status"], "unsupported");
        assert_eq!(
            value["swap"]["value"]["used_percent"]["status"],
            "not_applicable"
        );
        assert_eq!(value["mounts"][0]["usage"]["value"]["used_bytes"], 1_500);
        let decoded: SystemSnapshot = serde_json::from_value(value).expect("system deserializes");
        assert_eq!(decoded, snapshot);

        let status = SystemStatusResponse {
            collector: CollectorConnectivity {
                connected: true,
                last_attempt_unix_ms: Some(1_700_000_000_100),
                last_success_unix_ms: Some(1_700_000_000_100),
                last_error: None,
            },
            freshness: SnapshotFreshness::Fresh,
            snapshot_age_seconds: Some(0),
            snapshot: Some(snapshot),
        };
        let encoded = serde_json::to_value(&status).expect("system status serializes");
        let decoded: SystemStatusResponse =
            serde_json::from_value(encoded).expect("system status deserializes");
        assert_eq!(decoded, status);
        assert!(serde_json::to_string(&MetricValue::available(f64::NAN)).is_err());
    }

    #[test]
    fn protocol_infrastructure_methods_are_additive_and_preserve_legacy_shapes() {
        let legacy = ProtocolResponse::ok("legacy", sample_snapshot());
        let legacy_value = serde_json::to_value(&legacy).expect("legacy response serializes");
        assert!(legacy_value["result"].get("system").is_none());
        assert!(legacy_value["result"].get("containers").is_none());
        let decoded: ProtocolResponse =
            serde_json::from_value(legacy_value).expect("legacy response decodes");
        assert_eq!(decoded, legacy);

        for (method, expected) in [
            (ProtocolMethod::GetSystem, "get_system"),
            (ProtocolMethod::GetContainers, "get_containers"),
        ] {
            let request = ProtocolRequest {
                protocol_version: PROTOCOL_VERSION,
                request_id: expected.to_owned(),
                method,
            };
            let value = serde_json::to_value(&request).expect("request serializes");
            assert_eq!(value["method"], expected);
            let decoded: ProtocolRequest =
                serde_json::from_value(value).expect("request deserializes");
            assert_eq!(decoded, request);
        }

        let system = ProtocolResponse::ok_system("system-1", sample_system());
        let value = serde_json::to_value(&system).expect("system response serializes");
        assert_eq!(value["request_id"], "system-1");
        assert!(value["result"].get("system").is_some());
        for absent in ["snapshot", "projects", "agents", "openspec", "containers"] {
            assert!(value["result"].get(absent).is_none());
        }
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("system response deserializes");
        assert_eq!(decoded, system);

        let containers = ProtocolResponse::ok_containers("containers-1", sample_containers());
        let value = serde_json::to_value(&containers).expect("container response serializes");
        assert_eq!(value["request_id"], "containers-1");
        assert!(value["result"].get("containers").is_some());
        for absent in ["snapshot", "projects", "agents", "openspec", "system"] {
            assert!(value["result"].get(absent).is_none());
        }
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("container response deserializes");
        assert_eq!(decoded, containers);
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
                openspec: None,
                ..
            }
        ));

        for (method, expected) in [
            (ProtocolMethod::GetSnapshot, "get_snapshot"),
            (ProtocolMethod::GetProjects, "get_projects"),
            (ProtocolMethod::GetAgents, "get_agents"),
            (ProtocolMethod::GetOpenspec, "get_openspec"),
            (ProtocolMethod::GetSystem, "get_system"),
            (ProtocolMethod::GetContainers, "get_containers"),
        ] {
            assert_eq!(
                serde_json::to_value(method).expect("method serializes"),
                expected
            );
        }
    }
}

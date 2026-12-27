//! Shared domain contracts and metadata for Moto Dev Center.
//!
//! This crate is the single source of truth for data shared between the API,
//! future collectors, and other workspace members.

use serde::{Deserialize, Serialize};

pub mod ai_usage;
pub mod collector;
pub mod jobs;
pub mod lifecycle;
pub mod operations;
pub mod tasks;
pub mod workspace;

pub use ai_usage::{
    AI_USAGE_BRIDGE_FILE_NAME, AI_USAGE_BRIDGE_SCHEMA_VERSION, AI_USAGE_BUCKET_TIMEZONE,
    AI_USAGE_COVERAGE, AI_USAGE_INTEGRATION_LOCAL, AI_USAGE_PROVIDER_CODEX,
    AI_USAGE_PROVIDER_OPENCODE, AI_USAGE_SCHEMA_VERSION, AiUsageAccountDailyRow,
    AiUsageAccountProvider, AiUsageAccountSummary, AiUsageAccountUsageSection, AiUsageAvailability,
    AiUsageAvailableFilters, AiUsageBreakdown, AiUsageBridgeFile, AiUsageBucket, AiUsageCostBasis,
    AiUsageCostStatus, AiUsageCostSummary, AiUsageDailyRow, AiUsageEventRecord, AiUsageIntegration,
    AiUsageLimitWindow, AiUsageMetadataStatus, AiUsageMetrics, AiUsagePeriod,
    AiUsageProjectUsageResponse, AiUsageProjectUsageSection, AiUsageQueryEcho, AiUsageSource,
    AiUsageSourceKind, AiUsageStatusResponse, AiUsageSubscriptionCharges,
    AiUsageSubscriptionProvider, AiUsageSubscriptionsSection, AiUsageSummary,
    AiUsageWorkspaceMatch, DEFAULT_AI_USAGE_MAX_EVENT_BYTES, DEFAULT_AI_USAGE_MAX_FILE_BYTES,
    DEFAULT_AI_USAGE_MAX_RECORDS, DEFAULT_AI_USAGE_RETENTION_DAYS, DEFAULT_AI_USAGE_TIMEOUT_MS,
    MAX_AI_USAGE_MAX_FILE_BYTES, MAX_AI_USAGE_MAX_RECORDS, MAX_AI_USAGE_RETENTION_DAYS,
    MAX_AI_USAGE_TIMEOUT_MS, MIN_AI_USAGE_RETENTION_DAYS, validate_day,
};
pub use collector::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch, AgentsStatusResponse,
    CollectionEnvironment, CollectorConnectivity, CollectorStatusResponse, ContainerHealth,
    ContainerPort, ContainerRecord, ContainerSnapshot, ContainerState, ContainerStatistics,
    ContainersStatusResponse, CpuMetrics, DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES,
    DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS, DEFAULT_DOCKER_PUBLISH_INTERVAL_SECS,
    DOCKER_METADATA_SCHEMA_VERSION, DiscoveredProject, DiskUsage, DockerAvailability,
    DockerMetadataFile, DockerMetadataSource, DockerMetadataStatus, DockerStatus, HostSnapshot,
    LoadAverages, MAX_DOCKER_CONTAINER_PORTS, MAX_DOCKER_METADATA_CONTAINERS,
    MAX_DOCKER_METADATA_MAX_FILE_BYTES, MAX_DOCKER_PUBLISH_INTERVAL_SECS, MAX_REQUEST_BYTES,
    MAX_RESPONSE_BYTES, MIN_DOCKER_PUBLISH_INTERVAL_SECS, MemoryUsage, MetricStatus, MetricValue,
    MountMetrics, OpenSpecArtifactAvailability, OpenSpecChange, OpenSpecChangeState,
    OpenSpecSnapshot, OpenSpecStatusResponse, OpenSpecWorkspaceAssociation, OpenSpecWorkspaceKind,
    PROTOCOL_VERSION, PortProtocol, ProjectDiscoverySnapshot, ProjectWorktree,
    ProjectsStatusResponse, ProtocolErrorCode, ProtocolMethod, ProtocolRequest, ProtocolResponse,
    ProtocolResult, RemoteInfo, RemoteProvider, SharedServiceKind, SnapshotFreshness, SwapUsage,
    SystemSnapshot, SystemStatusResponse, WorkingTreeStatus, sanitize_docker_reason,
};
pub use jobs::{
    CreateJobRequest, DEFAULT_JOB_ABS_TTL_SECS, DEFAULT_JOB_APPROVAL_TTL_SECS,
    DEFAULT_JOB_ARGON2_MAX_CONCURRENCY, DEFAULT_JOB_ARGON2_MAX_MEMORY_KIB,
    DEFAULT_JOB_ARGON2_TIMEOUT_MS, DEFAULT_JOB_IDLE_TTL_SECS, DEFAULT_JOB_INTAKE_TTL_SECS,
    DEFAULT_JOB_LOCKOUT_SECS, DEFAULT_JOB_MAX_FAILED_LOGINS, FixBugInstructions, HandoffBundle,
    HandoffOutcomeCode, HandoffOutcomeRequest, JOB_AUTH_COOKIE_NAME, JOB_CHECK_MAX_CHARS,
    JOB_CREDENTIAL_MAX_CHARS, JOB_CSRF_HEADER, JOB_DEFAULT_LIMIT, JOB_DETAIL_MAX_CHARS,
    JOB_DIGEST_HEX_CHARS, JOB_IDEMPOTENCY_HEADER, JOB_IDEMPOTENCY_KEY_MAX_CHARS,
    JOB_IDEMPOTENCY_KEY_MIN_CHARS, JOB_INTAKE_MAX_BODY_BYTES, JOB_LOGIN_MAX_BODY_BYTES,
    JOB_MAX_LIMIT, JOB_OPTIONAL_MAX_CHARS, JOB_STEP_UP_NONCE_TTL_SECS, JOB_SUMMARY_MAX_CHARS,
    JOB_TOKEN_BYTES, JOBS_ABS_TTL_SECS_ENV, JOBS_APPROVAL_TTL_SECS_ENV,
    JOBS_ARGON2_MAX_CONCURRENCY_ENV, JOBS_ARGON2_MAX_MEMORY_KIB_ENV, JOBS_ARGON2_TIMEOUT_MS_ENV,
    JOBS_ENABLED_ENV, JOBS_IDLE_TTL_SECS_ENV, JOBS_INTAKE_TTL_SECS_ENV, JOBS_LOCKOUT_SECS_ENV,
    JOBS_MAX_FAILED_LOGINS_ENV, JOBS_PASSPHRASE_HASH_ENV, JOBS_STATE_DIR_ENV,
    JOBS_TRUSTED_ORIGIN_ENV, JOBS_WORKTREE_ROOT_ENV, JobApproveRequest, JobApproveResponse,
    JobCapability, JobInstructions, JobListResponse, JobLoginRequest, JobRevisionRequest,
    JobSessionStatusResponse, JobStatus, JobStepUpRequest, JobStepUpResponse, JobType, JobView,
    MAX_JOB_ABS_TTL_SECS, MAX_JOB_APPROVAL_TTL_SECS, MAX_JOB_ARGON2_MAX_CONCURRENCY,
    MAX_JOB_ARGON2_MEMORY_KIB, MAX_JOB_ARGON2_TIMEOUT_MS, MAX_JOB_IDLE_TTL_SECS,
    MAX_JOB_INTAKE_TTL_SECS, MAX_JOB_LOCKOUT_SECS, MAX_JOB_MAX_FAILED_LOGINS,
    MAX_JOB_STEP_UP_NONCE_TTL_SECS, MIN_JOB_ARGON2_MEMORY_KIB, RefactorInstructions,
    WebJobDigestInput, validate_digest_hex, validate_idempotency_key, validate_instruction_safety,
    validate_instruction_text, web_job_digest,
};
pub use lifecycle::{
    AgentCleanupImpact, AgentLifecycleAssessment, CleanupReadiness, CleanupReadinessState,
    DEFAULT_LIFECYCLE_ABANDONED_AFTER_SECS, DEFAULT_LIFECYCLE_ACTIVE_WINDOW_SECS,
    IntegrationBranchSource, LifecycleAgentContext, LifecycleReason, LifecycleReasonCode,
    LifecycleSourceContext, LifecycleTaskContext, LifecycleTaskRecord, LifecycleTaskReference,
    LifecycleWorkspaceKind, MAX_LIFECYCLE_REASON_CHARS, MAX_LIFECYCLE_REF_CHARS,
    MAX_LIFECYCLE_TASK_ASSOCIATIONS, MAX_LIFECYCLE_UNPUSHED_COMMITS, TaskContextAvailability,
    WorkspaceLifecycleContext, WorkspaceLifecycleResponse, WorktreeActivityState, WorktreeGitState,
    WorktreeLifecycle, WorktreeLifecycleAssessment, WorktreeMergeState, WorktreeUnpushedState,
    bounded_reason, validate_reason, validate_ref_like,
};
pub use operations::{
    Blocker, BlockerCode, DEFAULT_PROTECTED_BRANCHES, EXECUTION_TIMEOUT_MS, FINGERPRINT_HEX_CHARS,
    INSPECTION_TIMEOUT_MS, MAX_BRANCH_CHARS, MAX_GIT_OUTPUT_BYTES, MAX_MESSAGE_CHARS,
    MAX_PATH_CHARS, MAX_PROTECTED_BRANCHES, OPERATOR_SCHEMA_VERSION, OperationAction,
    OperationOutcome, OperatorOutcome, OperatorPlan, PreviewOutcome, bounded_message,
    branch_directory_name, operator_plan_fingerprint, sha256_hex, validate_branch_name,
    validate_canonical_path, validate_commit_id, validate_fingerprint,
};
pub use tasks::{
    AssociationResolution, AssociationResolutionState, CreateTaskRequest, EditTaskRequest,
    OpenSpecChangeRef, RevisionRequest, TASK_DEFAULT_LIMIT, TASK_DESCRIPTION_MAX_CHARS,
    TASK_MAX_BODY_BYTES, TASK_MAX_LIMIT, TASK_MAX_OFFSET, TASK_REFERENCE_MAX_CHARS,
    TASK_SEARCH_MAX_CHARS, TASK_TITLE_MAX_CHARS, TASKS_ENABLED_ENV, TASKS_STATE_DIR_ENV,
    TASKS_TRUSTED_ORIGIN_ENV, Task, TaskArchivedFilter, TaskAssociations, TaskListQuery,
    TaskListResponse, TaskPriority, TaskSortField, TaskStatus, TaskView, TransitionTaskRequest,
    normalize_description, normalize_origin, normalize_reference, normalize_search,
    normalize_title, origin_header_matches, validate_due_date,
};
pub use workspace::{
    DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES, DEFAULT_WORKSPACE_METADATA_STALE_AFTER_SECS,
    DEFAULT_WORKSPACE_PUBLISH_INTERVAL_SECS, MAX_WORKSPACE_METADATA_MAX_FILE_BYTES,
    MAX_WORKSPACE_PUBLISH_INTERVAL_SECS, MIN_WORKSPACE_PUBLISH_INTERVAL_SECS,
    WORKSPACE_METADATA_SCHEMA_VERSION, WorkspaceDomainName, WorkspaceDomainSnapshot,
    WorkspaceDomainState, WorkspaceDomainStatus, WorkspaceMetadataDomains, WorkspaceMetadataFile,
    WorkspaceMetadataSource, WorkspaceMetadataStatus, sanitize_reason,
};

/// Canonical service name reported by the API.
pub const SERVICE_NAME: &str = "moto-dev-center";

/// Application version reported by the API.
pub const SERVICE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Response body for `GET /api/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    /// Current health status, `"ok"` when the service is serving requests.
    pub status: String,
    /// Service identifier.
    pub service: String,
}

impl HealthResponse {
    /// Build the healthy response payload.
    #[must_use]
    pub fn ok() -> Self {
        Self {
            status: "ok".to_owned(),
            service: SERVICE_NAME.to_owned(),
        }
    }
}

/// Response body for `GET /api/version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionResponse {
    /// Service identifier.
    pub name: String,
    /// Application version.
    pub version: String,
}

impl VersionResponse {
    /// Build the current version payload.
    #[must_use]
    pub fn current() -> Self {
        Self {
            name: SERVICE_NAME.to_owned(),
            version: SERVICE_VERSION.to_owned(),
        }
    }
}

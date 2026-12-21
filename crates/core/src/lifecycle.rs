//! Shared read-only workspace lifecycle contracts.
//!
//! These contracts describe optional Git lifecycle signals collected by
//! read-only workspace discovery and the combined lifecycle assessment exposed
//! by the API. They never authorize cleanup, deletion, or agent control.

use serde::{Deserialize, Serialize};

use crate::collector::{
    AgentIntegration, AgentState, AgentWorkspaceAssociation, CollectionEnvironment,
    SnapshotFreshness, WorkingTreeStatus,
};
use crate::tasks::{Task, TaskStatus};
use crate::workspace::WorkspaceMetadataStatus;

/// Default recent-activity window in seconds used by lifecycle assessment.
pub const DEFAULT_LIFECYCLE_ACTIVE_WINDOW_SECS: u64 = 24 * 60 * 60;
/// Default inactivity threshold in seconds before a worktree may be labeled potentially abandoned.
pub const DEFAULT_LIFECYCLE_ABANDONED_AFTER_SECS: u64 = 14 * 24 * 60 * 60;
/// Maximum characters accepted in a lifecycle reason string.
pub const MAX_LIFECYCLE_REASON_CHARS: usize = 256;
/// Maximum characters accepted in a branch or ref name.
pub const MAX_LIFECYCLE_REF_CHARS: usize = 255;
/// Maximum unpushed commits counted before reporting a bounded count.
pub const MAX_LIFECYCLE_UNPUSHED_COMMITS: u32 = 500;
/// Maximum task association rows read for lifecycle assessment.
pub const MAX_LIFECYCLE_TASK_ASSOCIATIONS: usize = 2000;

/// How the project-specific integration branch was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationBranchSource {
    /// Explicit validated per-project configuration override.
    ExplicitOverride,
    /// Safe bounded read of the project's `.workmux.yaml` top-level `base_branch`.
    WorkmuxBaseBranch,
    /// Local `refs/remotes/origin/HEAD` symbolic target.
    OriginHead,
    /// Project main worktree checked-out branch.
    MainWorktreeBranch,
    /// No integration branch could be resolved.
    Unresolved,
}

/// Merge state of a worktree relative to the project integration branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeMergeState {
    /// Worktree HEAD is reachable from the resolved integration branch tip.
    Merged,
    /// Worktree HEAD is not reachable from the resolved integration branch tip.
    Unmerged,
    /// Merge state could not be established safely.
    Unknown,
}

/// Local unpushed-work comparison against a configured upstream tracking ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeUnpushedState {
    /// No local commits are ahead of the resolved upstream tracking ref.
    None,
    /// At least one local commit is ahead of the resolved upstream tracking ref.
    Some,
    /// Unpushed state could not be established safely.
    Unknown,
}

/// Optional read-only Git lifecycle metadata for a linked worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorktreeLifecycle {
    /// Resolved project-specific integration branch short name, when available.
    #[serde(default)]
    pub integration_branch: Option<String>,
    /// How the integration branch was chosen.
    pub integration_branch_source: IntegrationBranchSource,
    /// Sanitized reason when resolution was unavailable or failed.
    #[serde(default)]
    pub integration_branch_reason: Option<String>,
    /// Merge state against the resolved integration branch tip.
    pub merge_state: WorktreeMergeState,
    /// Sanitized reason when merge state is unknown.
    #[serde(default)]
    pub merge_reason: Option<String>,
    /// Local upstream unpushed state. Local tracking refs are last-known evidence only.
    pub unpushed_state: WorktreeUnpushedState,
    /// Bounded count of local commits ahead of the upstream tracking ref.
    #[serde(default)]
    pub unpushed_commits: Option<u32>,
    /// Whether the unpushed commit count reached the configured bound.
    #[serde(default)]
    pub unpushed_commits_truncated: bool,
    /// Resolved local upstream tracking ref name, when available.
    #[serde(default)]
    pub upstream_ref: Option<String>,
    /// Sanitized reason when unpushed state is unknown.
    #[serde(default)]
    pub unpushed_reason: Option<String>,
    /// Last observed activity from read-only Git/filesystem metadata, in Unix milliseconds.
    #[serde(default)]
    pub last_observed_activity_unix_ms: Option<u64>,
    /// Sanitized reason when activity metadata could not be collected.
    #[serde(default)]
    pub activity_reason: Option<String>,
}

impl WorktreeLifecycle {
    /// Validate bounded fields and internal state consistency.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(branch) = &self.integration_branch {
            validate_ref_like(branch, "integration_branch")?;
        }
        if self.integration_branch_source == IntegrationBranchSource::Unresolved
            && self.integration_branch.is_some()
        {
            return Err("unresolved integration branch must not include a branch name".to_owned());
        }
        if self.integration_branch_source != IntegrationBranchSource::Unresolved
            && self.integration_branch.is_none()
        {
            return Err("resolved integration branch requires a branch name".to_owned());
        }
        if self.merge_state != WorktreeMergeState::Unknown && self.integration_branch.is_none() {
            return Err("resolved merge state requires an integration branch".to_owned());
        }
        if let Some(reason) = &self.integration_branch_reason {
            validate_reason(reason, "integration_branch_reason")?;
        }
        if let Some(reason) = &self.merge_reason {
            validate_reason(reason, "merge_reason")?;
        }
        if let Some(reason) = &self.unpushed_reason {
            validate_reason(reason, "unpushed_reason")?;
        }
        if let Some(reason) = &self.activity_reason {
            validate_reason(reason, "activity_reason")?;
        }
        if let Some(upstream) = &self.upstream_ref {
            validate_ref_like(upstream, "upstream_ref")?;
        }
        match self.unpushed_state {
            WorktreeUnpushedState::Some => {
                if self.unpushed_commits.is_none_or(|count| count == 0) {
                    return Err("unpushed state some requires a positive commit count".to_owned());
                }
            }
            WorktreeUnpushedState::None | WorktreeUnpushedState::Unknown => {
                if self.unpushed_commits.is_some() {
                    return Err(
                        "unpushed state none/unknown must not include a commit count".to_owned(),
                    );
                }
            }
        }
        if let Some(count) = self.unpushed_commits {
            if count > MAX_LIFECYCLE_UNPUSHED_COMMITS {
                return Err("unpushed commit count exceeds configured bound".to_owned());
            }
        }
        if self.last_observed_activity_unix_ms == Some(0) {
            return Err("activity timestamp must be greater than zero".to_owned());
        }
        Ok(())
    }
}

/// Validate a branch/ref-like bounded name without interpreting it as a path.
pub fn validate_ref_like(value: &str, field: &str) -> Result<(), String> {
    if value.is_empty()
        || value.chars().count() > MAX_LIFECYCLE_REF_CHARS
        || value.trim() != value
        || value.chars().any(char::is_control)
        || value.chars().any(char::is_whitespace)
        || value.contains("..")
        || value.contains("@{")
        || value.starts_with('/')
        || value.ends_with('/')
        || value.ends_with('.')
        || value.ends_with(".lock")
        || value.contains("//")
        || value
            .chars()
            .any(|ch| matches!(ch, '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
    {
        return Err(format!("invalid {field}"));
    }
    Ok(())
}

/// Validate a bounded sanitized reason string.
pub fn validate_reason(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty()
        || value.chars().count() > MAX_LIFECYCLE_REASON_CHARS
        || value.chars().any(char::is_control)
    {
        return Err(format!("invalid {field}"));
    }
    Ok(())
}

/// Preserve only a short sanitized reason string.
#[must_use]
pub fn bounded_reason(reason: impl AsRef<str>) -> String {
    let sanitized: String = reason
        .as_ref()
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
        "lifecycle information unavailable".to_owned()
    } else {
        trimmed.chars().take(MAX_LIFECYCLE_REASON_CHARS).collect()
    }
}

/// Worktree working-tree lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeGitState {
    Clean,
    Dirty,
    Conflicted,
    Unknown,
}

/// Worktree activity classification derived from agents, tasks, and activity metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeActivityState {
    Active,
    Inactive,
    PotentiallyAbandoned,
    Unknown,
}

/// Cleanup readiness for a worktree (read-only suggestion only, never an action).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupReadinessState {
    Ready,
    Blocked,
    Unknown,
    NotApplicable,
}

/// Task context availability for lifecycle assessment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskContextAvailability {
    Available,
    Disabled,
    Unavailable,
    Incompatible,
}

/// Stable lifecycle reason/blocker codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleReasonCode {
    MainWorktreeOnly,
    UncommittedChanges,
    UntrackedFiles,
    MergeConflicts,
    UnmergedBranch,
    MergeStatusUnknown,
    IntegrationBranchUnresolved,
    UnpushedCommits,
    UnpushedStatusUnknown,
    DetachedHead,
    MissingLifecycleMetadata,
    AssociatedTask,
    WorkingAgent,
    WaitingAgent,
    IdleAgent,
    StaleAgent,
    UnknownAgent,
    ProjectContextUnavailable,
    ProjectContextStale,
    ProjectContextDisconnected,
    ProjectContextTruncated,
    WorkspaceMetadataUnavailable,
    AgentContextDisabled,
    AgentContextUnavailable,
    AgentContextUnsupported,
    AgentContextStale,
    AgentContextTruncated,
    AgentContextDisconnected,
    TaskContextDisabled,
    TaskContextUnavailable,
    TaskContextIncompatible,
    TaskContextTruncated,
    ReadOnlyCleanupCandidate,
    ActiveAgentSignal,
    ActiveTaskSignal,
    RecentActivity,
    InactiveBeyondWindow,
    AbandonedThresholdExceeded,
    ActivityUnknown,
    TerminalAgentContext,
}

/// One human-readable lifecycle reason or blocker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleReason {
    pub code: LifecycleReasonCode,
    pub message: String,
}

impl LifecycleReason {
    /// Build a bounded lifecycle reason.
    #[must_use]
    pub fn new(code: LifecycleReasonCode, message: impl AsRef<str>) -> Self {
        Self {
            code,
            message: bounded_reason(message),
        }
    }
}

/// Source context summary for projects or agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleSourceContext {
    pub freshness: SnapshotFreshness,
    pub snapshot_age_seconds: Option<u64>,
    pub connected: bool,
    pub last_error: Option<String>,
    pub environment: Option<CollectionEnvironment>,
    pub collected_at_unix_ms: Option<u64>,
    pub truncated: bool,
    pub workspace_metadata: Option<WorkspaceMetadataStatus>,
}

/// Agent source context including integration statuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleAgentContext {
    #[serde(flatten)]
    pub source: LifecycleSourceContext,
    pub integrations: Vec<AgentIntegration>,
    pub stale_after_seconds: Option<u64>,
}

/// Read-only task association context state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleTaskContext {
    pub availability: TaskContextAvailability,
    pub reason: Option<String>,
    pub truncated: bool,
}

/// Combined lifecycle context summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLifecycleContext {
    pub projects: LifecycleSourceContext,
    pub agents: LifecycleAgentContext,
    pub tasks: LifecycleTaskContext,
}

/// Bounded task reference used only for cleanup-blocking and navigation context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleTaskReference {
    pub id: String,
    pub status: TaskStatus,
    pub archived: bool,
}

/// Cleanup readiness with structured reasons/blockers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupReadiness {
    pub state: CleanupReadinessState,
    pub reasons: Vec<LifecycleReason>,
}

/// Lifecycle workspace kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleWorkspaceKind {
    MainWorktree,
    LinkedWorktree,
}

/// Read-only lifecycle assessment for one discovered workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeLifecycleAssessment {
    pub kind: LifecycleWorkspaceKind,
    pub project_name: String,
    pub project_path: String,
    pub worktree_path: String,
    pub branch: Option<String>,
    pub detached_head: bool,
    pub head_commit: Option<String>,
    pub working_tree: WorkingTreeStatus,
    pub environment: CollectionEnvironment,
    pub lifecycle: Option<WorktreeLifecycle>,
    pub git_state: WorktreeGitState,
    pub merge_state: WorktreeMergeState,
    pub unpushed_state: WorktreeUnpushedState,
    pub activity_state: WorktreeActivityState,
    pub activity_reasons: Vec<LifecycleReason>,
    pub cleanup: CleanupReadiness,
    pub associated_tasks: Vec<LifecycleTaskReference>,
    pub associated_agents: Vec<String>,
}

/// Cleanup impact of one observed agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCleanupImpact {
    pub blocks_cleanup: bool,
    pub reason: Option<String>,
}

/// Read-only lifecycle assessment for one observed agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentLifecycleAssessment {
    pub agent_type: String,
    pub session_id: String,
    pub reported_state: AgentState,
    pub state: AgentState,
    pub status_updated_at_unix_ms: u64,
    pub heartbeat_unix_ms: u64,
    pub workspace: AgentWorkspaceAssociation,
    pub cleanup: AgentCleanupImpact,
}

/// Response body for `GET /api/workspace-lifecycle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLifecycleResponse {
    pub generated_at_unix_ms: u64,
    pub context: WorkspaceLifecycleContext,
    pub worktrees: Vec<WorktreeLifecycleAssessment>,
    pub agents: Vec<AgentLifecycleAssessment>,
}

/// Bounded task association row read from task storage without content fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleTaskRecord {
    pub id: String,
    pub status: TaskStatus,
    pub project_path: Option<String>,
    pub worktree_path: Option<String>,
    pub archived: bool,
}

impl LifecycleTaskRecord {
    /// Build from a full task without retaining title/description.
    #[must_use]
    pub fn from_task(task: &Task) -> Self {
        Self {
            id: task.id.clone(),
            status: task.status,
            project_path: task.project_path.clone(),
            worktree_path: task.worktree_path.clone(),
            archived: task.archived_at_unix_ms.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collector::{
        CollectionEnvironment, ProjectDiscoverySnapshot, ProjectWorktree, WorkingTreeStatus,
    };
    use crate::workspace::{
        WORKSPACE_METADATA_SCHEMA_VERSION, WorkspaceDomainSnapshot, WorkspaceMetadataDomains,
        WorkspaceMetadataFile,
    };

    fn sample_lifecycle() -> WorktreeLifecycle {
        WorktreeLifecycle {
            integration_branch: Some("develop".to_owned()),
            integration_branch_source: IntegrationBranchSource::ExplicitOverride,
            integration_branch_reason: None,
            merge_state: WorktreeMergeState::Merged,
            merge_reason: None,
            unpushed_state: WorktreeUnpushedState::Some,
            unpushed_commits: Some(2),
            unpushed_commits_truncated: false,
            upstream_ref: Some("refs/remotes/origin/feature".to_owned()),
            unpushed_reason: None,
            last_observed_activity_unix_ms: Some(1_700_000_000_000),
            activity_reason: None,
        }
    }

    #[test]
    fn validates_lifecycle_consistency_and_bounds() {
        let valid = sample_lifecycle();
        assert!(valid.validate().is_ok());

        let mut invalid_branch = valid.clone();
        invalid_branch.integration_branch = Some("bad branch".to_owned());
        assert!(invalid_branch.validate().is_err());

        let mut invalid_count = valid.clone();
        invalid_count.unpushed_commits = Some(0);
        assert!(invalid_count.validate().is_err());

        let mut invalid_reason = valid.clone();
        invalid_reason.merge_reason = Some("bad\nreason".to_owned());
        assert!(invalid_reason.validate().is_err());

        let mut invalid_source = valid;
        invalid_source.integration_branch_source = IntegrationBranchSource::Unresolved;
        assert!(invalid_source.validate().is_err());
    }

    #[test]
    fn legacy_project_worktree_without_lifecycle_decodes_as_unknown_optional() {
        let legacy = serde_json::json!({
            "path": "/tmp/worktree",
            "branch": "feature",
            "detached_head": false,
            "head_commit": "0123456789abcdef0123456789abcdef01234567",
            "working_tree": {
                "clean": true,
                "staged": 0,
                "unstaged": 0,
                "untracked": 0,
                "conflicted": 0,
                "has_conflicts": false
            }
        });
        let worktree: ProjectWorktree = serde_json::from_value(legacy).expect("legacy decodes");
        assert!(worktree.lifecycle.is_none());

        let mut with_lifecycle = serde_json::to_value(ProjectWorktree {
            path: "/tmp/worktree".to_owned(),
            branch: Some("feature".to_owned()),
            detached_head: false,
            head_commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            working_tree: WorkingTreeStatus {
                clean: true,
                staged: 0,
                unstaged: 0,
                untracked: 0,
                conflicted: 0,
                has_conflicts: false,
            },
            lifecycle: Some(sample_lifecycle()),
        })
        .expect("serializes");
        assert!(with_lifecycle.get("lifecycle").is_some());
        let decoded: ProjectWorktree =
            serde_json::from_value(with_lifecycle.clone()).expect("extended decodes");
        assert_eq!(decoded.lifecycle, Some(sample_lifecycle()));
        with_lifecycle["lifecycle"]["merge_state"] = serde_json::json!("bogus");
        assert!(serde_json::from_value::<ProjectWorktree>(with_lifecycle).is_err());
    }

    #[test]
    fn snapshot_with_invalid_lifecycle_fails_bridge_validation() {
        let mut lifecycle = sample_lifecycle();
        lifecycle.upstream_ref = Some("bad..ref".to_owned());
        let snapshot = ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_000,
            environment: CollectionEnvironment::Host,
            projects: vec![crate::collector::DiscoveredProject {
                name: "demo".to_owned(),
                path: "/tmp/demo".to_owned(),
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
                remote: crate::collector::RemoteInfo {
                    provider: crate::collector::RemoteProvider::Unknown,
                    sanitized_url: None,
                },
                worktrees: vec![ProjectWorktree {
                    path: "/tmp/wt".to_owned(),
                    branch: Some("feature".to_owned()),
                    detached_head: false,
                    head_commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
                    working_tree: WorkingTreeStatus {
                        clean: true,
                        staged: 0,
                        unstaged: 0,
                        untracked: 0,
                        conflicted: 0,
                        has_conflicts: false,
                    },
                    lifecycle: Some(lifecycle),
                }],
            }],
            truncated: false,
        };
        let file = WorkspaceMetadataFile {
            schema_version: WORKSPACE_METADATA_SCHEMA_VERSION,
            publisher_version: "0.1.0".to_owned(),
            sequence: 1,
            published_at_unix_ms: 1_000,
            collected_at_unix_ms: 1_000,
            domains: WorkspaceMetadataDomains {
                projects: WorkspaceDomainSnapshot {
                    status: crate::workspace::WorkspaceDomainStatus::Available,
                    snapshot: Some(snapshot),
                    error: None,
                    truncated: false,
                },
                openspec: WorkspaceDomainSnapshot {
                    status: crate::workspace::WorkspaceDomainStatus::Available,
                    snapshot: Some(crate::collector::OpenSpecSnapshot {
                        collected_at_unix_ms: 1_000,
                        environment: CollectionEnvironment::Host,
                        changes: Vec::new(),
                        truncated: false,
                    }),
                    error: None,
                    truncated: false,
                },
                agents: WorkspaceDomainSnapshot {
                    status: crate::workspace::WorkspaceDomainStatus::Available,
                    snapshot: Some(crate::collector::AgentMonitoringSnapshot {
                        collected_at_unix_ms: 1_000,
                        environment: CollectionEnvironment::Host,
                        stale_after_seconds: 30,
                        retention_seconds: 3600,
                        integrations: Vec::new(),
                        agents: Vec::new(),
                        truncated: false,
                    }),
                    error: None,
                    truncated: false,
                },
            },
        };
        assert!(file.validate().is_err());
    }
}

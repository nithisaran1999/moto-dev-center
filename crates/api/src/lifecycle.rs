//! Read-only workspace lifecycle assessment derived from cached snapshots and task context.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use moto_dev_center_core::{
    AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot, AgentRecord, AgentState,
    AgentsStatusResponse, CleanupReadiness, CleanupReadinessState, CollectionEnvironment,
    DEFAULT_LIFECYCLE_ABANDONED_AFTER_SECS, DEFAULT_LIFECYCLE_ACTIVE_WINDOW_SECS,
    DiscoveredProject, LifecycleAgentContext, LifecycleReason, LifecycleReasonCode,
    LifecycleSourceContext, LifecycleTaskContext, LifecycleTaskReference, LifecycleWorkspaceKind,
    ProjectWorktree, ProjectsStatusResponse, SnapshotFreshness, TaskContextAvailability,
    WorkspaceLifecycleContext, WorkspaceLifecycleResponse, WorktreeActivityState, WorktreeGitState,
    WorktreeLifecycle, WorktreeLifecycleAssessment, WorktreeMergeState, WorktreeUnpushedState,
};

use crate::AppState;
use crate::tasks::LifecycleTaskError;

/// Task association context supplied to the pure assessment function.
#[derive(Debug, Clone)]
pub enum LifecycleTaskInput {
    Available {
        records: Vec<moto_dev_center_core::LifecycleTaskRecord>,
        truncated: bool,
    },
    Disabled,
    Unavailable,
    Incompatible,
}

impl From<Result<crate::tasks::LifecycleTaskData, LifecycleTaskError>> for LifecycleTaskInput {
    fn from(value: Result<crate::tasks::LifecycleTaskData, LifecycleTaskError>) -> Self {
        match value {
            Ok(data) => Self::Available {
                records: data.records,
                truncated: data.truncated,
            },
            Err(LifecycleTaskError::Disabled) => Self::Disabled,
            Err(LifecycleTaskError::Unavailable) => Self::Unavailable,
            Err(LifecycleTaskError::Incompatible) => Self::Incompatible,
        }
    }
}

/// HTTP handler for `GET /api/workspace-lifecycle`.
pub(crate) async fn workspace_lifecycle(
    State(state): State<AppState>,
) -> Json<WorkspaceLifecycleResponse> {
    let now = SystemTime::now();
    let projects = state.projects.status_at(now).await;
    let agents = state.agents.status_at(now).await;
    let task_service = state.tasks.clone();
    let tasks = tokio::task::spawn_blocking(move || task_service.read_lifecycle_associations())
        .await
        .unwrap_or(Err(LifecycleTaskError::Unavailable))
        .into();
    let now_unix_ms = unix_ms(now);
    Json(assess_workspace_lifecycle(
        now_unix_ms,
        &projects,
        &agents,
        tasks,
    ))
}

/// Derive a read-only lifecycle assessment from cached statuses and task associations.
#[must_use]
pub fn assess_workspace_lifecycle(
    now_unix_ms: u64,
    projects_status: &ProjectsStatusResponse,
    agents_status: &AgentsStatusResponse,
    tasks: LifecycleTaskInput,
) -> WorkspaceLifecycleResponse {
    let (task_context, task_records, task_usable) = task_context_from_input(tasks);
    let project_reasons = project_context_reasons(projects_status);
    let project_usable = project_reasons.is_empty();
    let agent_reasons = agent_context_reasons(agents_status);
    let agent_usable = agent_reasons.is_empty();

    let project_context = source_context_from_projects(projects_status);
    let agent_context = agent_context_from_agents(agents_status);

    let agents_snapshot = agents_status.snapshot.as_ref();
    let agent_assessments = agents_snapshot
        .map(|snapshot| snapshot.agents.iter().map(assess_agent).collect::<Vec<_>>())
        .unwrap_or_default();

    let mut worktrees = Vec::new();
    if let Some(snapshot) = projects_status.snapshot.as_ref() {
        for project in &snapshot.projects {
            let main = assess_main_worktree(
                project,
                snapshot.environment,
                now_unix_ms,
                &project_reasons,
                &agent_reasons,
                agents_snapshot,
                &task_records,
                task_usable,
                project_usable,
                agent_usable,
            );
            worktrees.push(main);
            for worktree in &project.worktrees {
                worktrees.push(assess_linked_worktree(
                    project,
                    worktree,
                    snapshot.environment,
                    now_unix_ms,
                    &project_reasons,
                    &agent_reasons,
                    &task_context,
                    &task_records,
                    task_usable,
                    project_usable,
                    agent_usable,
                    agents_snapshot,
                ));
            }
        }
    }

    WorkspaceLifecycleResponse {
        generated_at_unix_ms: now_unix_ms,
        context: WorkspaceLifecycleContext {
            projects: project_context,
            agents: agent_context,
            tasks: task_context,
        },
        worktrees,
        agents: agent_assessments,
    }
}

fn unix_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn task_context_from_input(
    input: LifecycleTaskInput,
) -> (
    LifecycleTaskContext,
    Vec<moto_dev_center_core::LifecycleTaskRecord>,
    bool,
) {
    match input {
        LifecycleTaskInput::Available { records, truncated } => (
            LifecycleTaskContext {
                availability: TaskContextAvailability::Available,
                reason: truncated
                    .then(|| "Task association list was truncated by configured bounds".to_owned()),
                truncated,
            },
            records,
            !truncated,
        ),
        LifecycleTaskInput::Disabled => (
            LifecycleTaskContext {
                availability: TaskContextAvailability::Disabled,
                reason: Some(LifecycleTaskError::Disabled.reason().to_owned()),
                truncated: false,
            },
            Vec::new(),
            false,
        ),
        LifecycleTaskInput::Unavailable => (
            LifecycleTaskContext {
                availability: TaskContextAvailability::Unavailable,
                reason: Some(LifecycleTaskError::Unavailable.reason().to_owned()),
                truncated: false,
            },
            Vec::new(),
            false,
        ),
        LifecycleTaskInput::Incompatible => (
            LifecycleTaskContext {
                availability: TaskContextAvailability::Incompatible,
                reason: Some(LifecycleTaskError::Incompatible.reason().to_owned()),
                truncated: false,
            },
            Vec::new(),
            false,
        ),
    }
}

fn source_context_from_projects(status: &ProjectsStatusResponse) -> LifecycleSourceContext {
    LifecycleSourceContext {
        freshness: status.freshness,
        snapshot_age_seconds: status.snapshot_age_seconds,
        connected: status.collector.connected,
        last_error: status.collector.last_error.clone(),
        environment: status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.environment),
        collected_at_unix_ms: status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.collected_at_unix_ms),
        truncated: status
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.truncated),
        workspace_metadata: status.workspace_metadata.clone(),
    }
}

fn agent_context_from_agents(status: &AgentsStatusResponse) -> LifecycleAgentContext {
    LifecycleAgentContext {
        source: LifecycleSourceContext {
            freshness: status.freshness,
            snapshot_age_seconds: status.snapshot_age_seconds,
            connected: status.collector.connected,
            last_error: status.collector.last_error.clone(),
            environment: status
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.environment),
            collected_at_unix_ms: status
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.collected_at_unix_ms),
            truncated: status
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.truncated),
            workspace_metadata: status.workspace_metadata.clone(),
        },
        integrations: status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.integrations.clone())
            .unwrap_or_default(),
        stale_after_seconds: status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.stale_after_seconds),
    }
}

fn workspace_domain_usable(
    status: &Option<moto_dev_center_core::WorkspaceMetadataStatus>,
    domain: moto_dev_center_core::WorkspaceDomainName,
) -> Result<(), String> {
    let Some(status) = status else {
        return Ok(());
    };
    if status.source == moto_dev_center_core::WorkspaceMetadataSource::Disabled {
        return Err("workspace metadata source is disabled".to_owned());
    }
    if status.freshness == SnapshotFreshness::Unavailable {
        return Err("workspace metadata is unavailable".to_owned());
    }
    if status.freshness == SnapshotFreshness::Stale {
        return Err("workspace metadata is stale".to_owned());
    }
    let Some(domain_state) = status.domains.iter().find(|entry| entry.domain == domain) else {
        return Err("workspace metadata domain status is missing".to_owned());
    };
    if domain_state.status != moto_dev_center_core::WorkspaceDomainStatus::Available {
        return Err("workspace metadata domain is partial or unavailable".to_owned());
    }
    if domain_state.truncated {
        return Err("workspace metadata domain is truncated".to_owned());
    }
    Ok(())
}

fn project_context_reasons(status: &ProjectsStatusResponse) -> Vec<LifecycleReason> {
    let mut reasons = Vec::new();
    match (&status.snapshot, status.freshness) {
        (None, _) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ProjectContextUnavailable,
            "project snapshot is unavailable",
        )),
        (Some(_), SnapshotFreshness::Unavailable) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ProjectContextUnavailable,
            "project snapshot freshness is unavailable",
        )),
        (Some(_), SnapshotFreshness::Stale) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ProjectContextStale,
            "project snapshot is stale",
        )),
        (Some(_), SnapshotFreshness::Fresh) => {}
    }
    if !status.collector.connected {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ProjectContextDisconnected,
            "collector is disconnected; project snapshot is not fresh live evidence",
        ));
    }
    if status
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.truncated)
    {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ProjectContextTruncated,
            "project snapshot is truncated or incomplete",
        ));
    }
    if let Err(reason) = workspace_domain_usable(
        &status.workspace_metadata,
        moto_dev_center_core::WorkspaceDomainName::Projects,
    ) {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::WorkspaceMetadataUnavailable,
            reason,
        ));
    }
    reasons
}

fn agent_context_reasons(status: &AgentsStatusResponse) -> Vec<LifecycleReason> {
    let mut reasons = Vec::new();
    let snapshot = status.snapshot.as_ref();
    match (snapshot, status.freshness) {
        (None, _) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::AgentContextUnavailable,
            "agent snapshot is unavailable",
        )),
        (Some(_), SnapshotFreshness::Unavailable) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::AgentContextUnavailable,
            "agent snapshot freshness is unavailable",
        )),
        (Some(_), SnapshotFreshness::Stale) => reasons.push(LifecycleReason::new(
            LifecycleReasonCode::AgentContextStale,
            "agent snapshot is stale",
        )),
        (Some(_), SnapshotFreshness::Fresh) => {}
    }
    if !status.collector.connected {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::AgentContextDisconnected,
            "collector is disconnected; agent snapshot is not fresh live evidence",
        ));
    }
    if snapshot.is_some_and(|snapshot| snapshot.truncated) {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::AgentContextTruncated,
            "agent snapshot is truncated or incomplete",
        ));
    }
    if let Some(snapshot) = snapshot {
        let pi = snapshot
            .integrations
            .iter()
            .find(|integration| integration.kind == AgentIntegrationKind::PiProjectStatusBridge)
            .map(|integration| integration.status);
        match pi {
            Some(AgentIntegrationStatus::Active) => {}
            Some(AgentIntegrationStatus::Disabled) => reasons.push(LifecycleReason::new(
                LifecycleReasonCode::AgentContextDisabled,
                "Pi agent status bridge is disabled; absence of agents cannot be proven",
            )),
            Some(AgentIntegrationStatus::Unavailable) => reasons.push(LifecycleReason::new(
                LifecycleReasonCode::AgentContextUnavailable,
                "Pi agent status bridge is unavailable; absence of agents cannot be proven",
            )),
            Some(AgentIntegrationStatus::Unsupported) | None => reasons.push(LifecycleReason::new(
                LifecycleReasonCode::AgentContextUnsupported,
                "Pi agent status bridge is not reporting active monitoring",
            )),
        }
    }
    if let Err(reason) = workspace_domain_usable(
        &status.workspace_metadata,
        moto_dev_center_core::WorkspaceDomainName::Agents,
    ) {
        reasons.push(LifecycleReason::new(
            LifecycleReasonCode::WorkspaceMetadataUnavailable,
            reason,
        ));
    }
    reasons
}

fn task_context_reasons(task_context: &LifecycleTaskContext) -> Vec<LifecycleReason> {
    match task_context.availability {
        TaskContextAvailability::Available => {
            if task_context.truncated {
                vec![LifecycleReason::new(
                    LifecycleReasonCode::TaskContextTruncated,
                    "task association list was truncated; task context is incomplete",
                )]
            } else {
                Vec::new()
            }
        }
        TaskContextAvailability::Disabled => vec![LifecycleReason::new(
            LifecycleReasonCode::TaskContextDisabled,
            task_context
                .reason
                .clone()
                .unwrap_or_else(|| "task management is disabled".to_owned()),
        )],
        TaskContextAvailability::Unavailable => vec![LifecycleReason::new(
            LifecycleReasonCode::TaskContextUnavailable,
            task_context
                .reason
                .clone()
                .unwrap_or_else(|| "task storage is unavailable".to_owned()),
        )],
        TaskContextAvailability::Incompatible => vec![LifecycleReason::new(
            LifecycleReasonCode::TaskContextIncompatible,
            task_context
                .reason
                .clone()
                .unwrap_or_else(|| "task storage schema is incompatible".to_owned()),
        )],
    }
}

fn assess_agent(agent: &AgentRecord) -> moto_dev_center_core::AgentLifecycleAssessment {
    let (blocks_cleanup, reason) = match agent.state {
        AgentState::Working => (
            true,
            Some(
                "Working agent blocks worktree cleanup; no termination action is available"
                    .to_owned(),
            ),
        ),
        AgentState::Waiting => (
            true,
            Some(
                "Waiting agent blocks worktree cleanup; no termination action is available"
                    .to_owned(),
            ),
        ),
        AgentState::Idle => (
            true,
            Some("Idle agent is not safe to terminate and blocks worktree cleanup".to_owned()),
        ),
        AgentState::Stale => (
            true,
            Some("Stale agent state is unverifiable and blocks worktree cleanup".to_owned()),
        ),
        AgentState::Unknown => (
            true,
            Some("Unknown agent state is unverifiable and blocks worktree cleanup".to_owned()),
        ),
        AgentState::Completed | AgentState::Error => (false, None),
    };
    moto_dev_center_core::AgentLifecycleAssessment {
        agent_type: agent.agent_type.clone(),
        session_id: agent.session_id.clone(),
        reported_state: agent.reported_state,
        state: agent.state,
        status_updated_at_unix_ms: agent.status_updated_at_unix_ms,
        heartbeat_unix_ms: agent.heartbeat_unix_ms,
        workspace: agent.workspace.clone(),
        cleanup: moto_dev_center_core::AgentCleanupImpact {
            blocks_cleanup,
            reason,
        },
    }
}

fn reason_codes_for_agent_state(state: AgentState) -> (LifecycleReasonCode, &'static str) {
    match state {
        AgentState::Working => (
            LifecycleReasonCode::WorkingAgent,
            "associated working agent blocks cleanup",
        ),
        AgentState::Waiting => (
            LifecycleReasonCode::WaitingAgent,
            "associated waiting agent blocks cleanup",
        ),
        AgentState::Idle => (
            LifecycleReasonCode::IdleAgent,
            "associated idle agent is not safe to terminate and blocks cleanup",
        ),
        AgentState::Stale => (
            LifecycleReasonCode::StaleAgent,
            "associated stale agent is unverifiable and blocks cleanup",
        ),
        AgentState::Unknown => (
            LifecycleReasonCode::UnknownAgent,
            "associated unknown agent is unverifiable and blocks cleanup",
        ),
        AgentState::Completed | AgentState::Error => (
            LifecycleReasonCode::TerminalAgentContext,
            "associated terminal agent is informational context",
        ),
    }
}

fn associated_agents<'a>(
    snapshot: Option<&'a AgentMonitoringSnapshot>,
    workspace_path: &str,
) -> Vec<&'a AgentRecord> {
    snapshot
        .map(|snapshot| {
            snapshot
                .agents
                .iter()
                .filter(|agent| agent.workspace.workspace_path == workspace_path)
                .collect()
        })
        .unwrap_or_default()
}

fn task_matches_workspace(
    record: &moto_dev_center_core::LifecycleTaskRecord,
    kind: LifecycleWorkspaceKind,
    project_path: &str,
    worktree_path: &str,
) -> bool {
    match kind {
        LifecycleWorkspaceKind::MainWorktree => {
            record.project_path.as_deref() == Some(project_path) && record.worktree_path.is_none()
        }
        LifecycleWorkspaceKind::LinkedWorktree => {
            record.worktree_path.as_deref() == Some(worktree_path)
                && record.project_path.as_deref() == Some(project_path)
        }
    }
}

fn associated_tasks(
    records: &[moto_dev_center_core::LifecycleTaskRecord],
    kind: LifecycleWorkspaceKind,
    project_path: &str,
    worktree_path: &str,
) -> Vec<LifecycleTaskReference> {
    records
        .iter()
        .filter(|record| task_matches_workspace(record, kind, project_path, worktree_path))
        .map(|record| LifecycleTaskReference {
            id: record.id.clone(),
            status: record.status,
            archived: record.archived,
        })
        .collect()
}

fn working_tree_state(working_tree: &moto_dev_center_core::WorkingTreeStatus) -> WorktreeGitState {
    if working_tree.has_conflicts || working_tree.conflicted > 0 {
        WorktreeGitState::Conflicted
    } else if !working_tree.clean {
        WorktreeGitState::Dirty
    } else {
        WorktreeGitState::Clean
    }
}

#[allow(clippy::too_many_arguments)]
fn activity_assessment(
    now_unix_ms: u64,
    kind: LifecycleWorkspaceKind,
    lifecycle: Option<&WorktreeLifecycle>,
    associated_agents: &[&AgentRecord],
    associated_tasks: &[LifecycleTaskReference],
    project_usable: bool,
    agent_usable: bool,
    task_usable: bool,
    context_unknown_reasons: &[LifecycleReason],
) -> (WorktreeActivityState, Vec<LifecycleReason>) {
    if kind == LifecycleWorkspaceKind::MainWorktree {
        return (WorktreeActivityState::Unknown, Vec::new());
    }
    let active_window_ms = DEFAULT_LIFECYCLE_ACTIVE_WINDOW_SECS.saturating_mul(1000);
    let abandoned_ms = DEFAULT_LIFECYCLE_ABANDONED_AFTER_SECS.saturating_mul(1000);
    let mut active_reasons = Vec::new();
    if agent_usable
        && associated_agents
            .iter()
            .any(|agent| matches!(agent.state, AgentState::Working | AgentState::Waiting))
    {
        active_reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ActiveAgentSignal,
            "associated working or waiting agent keeps this worktree active",
        ));
    }
    if task_usable
        && associated_tasks.iter().any(|task| {
            !task.archived
                && matches!(
                    task.status,
                    moto_dev_center_core::TaskStatus::InProgress
                        | moto_dev_center_core::TaskStatus::Review
                )
        })
    {
        active_reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ActiveTaskSignal,
            "associated in-progress or review task keeps this worktree active",
        ));
    }
    if project_usable {
        if let Some(timestamp) =
            lifecycle.and_then(|lifecycle| lifecycle.last_observed_activity_unix_ms)
        {
            let age = now_unix_ms.saturating_sub(timestamp);
            if age <= active_window_ms {
                active_reasons.push(LifecycleReason::new(
                    LifecycleReasonCode::RecentActivity,
                    format!(
                        "last observed activity was {} seconds ago within the active window",
                        age / 1000
                    ),
                ));
            }
        }
    }
    if !active_reasons.is_empty() {
        return (WorktreeActivityState::Active, active_reasons);
    }

    let mut unknown_reasons = Vec::new();
    if !project_usable || !agent_usable || !task_usable {
        unknown_reasons.extend(context_unknown_reasons.iter().cloned());
        unknown_reasons.push(LifecycleReason::new(
            LifecycleReasonCode::ActivityUnknown,
            "activity cannot be classified while dependency context is stale, disabled, unsupported, unavailable, or incomplete",
        ));
        return (WorktreeActivityState::Unknown, unknown_reasons);
    }
    let Some(timestamp) = lifecycle.and_then(|lifecycle| lifecycle.last_observed_activity_unix_ms)
    else {
        return (
            WorktreeActivityState::Unknown,
            vec![LifecycleReason::new(
                LifecycleReasonCode::ActivityUnknown,
                lifecycle
                    .and_then(|lifecycle| lifecycle.activity_reason.clone())
                    .unwrap_or_else(|| {
                        "last observed activity timestamp is unavailable".to_owned()
                    }),
            )],
        );
    };
    let age = now_unix_ms.saturating_sub(timestamp);
    if age > abandoned_ms {
        (
            WorktreeActivityState::PotentiallyAbandoned,
            vec![
                LifecycleReason::new(
                    LifecycleReasonCode::InactiveBeyondWindow,
                    format!(
                        "no active signal and last observed activity was {} seconds ago",
                        age / 1000
                    ),
                ),
                LifecycleReason::new(
                    LifecycleReasonCode::AbandonedThresholdExceeded,
                    "heuristic threshold exceeded; potential abandonment is not proof and no cleanup is automatic",
                ),
            ],
        )
    } else {
        (
            WorktreeActivityState::Inactive,
            vec![LifecycleReason::new(
                LifecycleReasonCode::InactiveBeyondWindow,
                format!(
                    "no active signal and last observed activity was {} seconds ago",
                    age / 1000
                ),
            )],
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn assess_main_worktree(
    project: &DiscoveredProject,
    environment: CollectionEnvironment,
    now_unix_ms: u64,
    project_reasons: &[LifecycleReason],
    agent_reasons: &[LifecycleReason],
    agents_snapshot: Option<&AgentMonitoringSnapshot>,
    task_records: &[moto_dev_center_core::LifecycleTaskRecord],
    task_usable: bool,
    project_usable: bool,
    agent_usable: bool,
) -> WorktreeLifecycleAssessment {
    let associated_agents = associated_agents(agents_snapshot, &project.path);
    let tasks = associated_tasks(
        task_records,
        LifecycleWorkspaceKind::MainWorktree,
        &project.path,
        &project.path,
    );
    let context_unknown_reasons =
        combined_context_reasons(project_reasons, agent_reasons, task_usable);
    let (activity_state, activity_reasons) = activity_assessment(
        now_unix_ms,
        LifecycleWorkspaceKind::MainWorktree,
        None,
        &associated_agents,
        &tasks,
        project_usable,
        agent_usable,
        task_usable,
        &context_unknown_reasons,
    );
    WorktreeLifecycleAssessment {
        kind: LifecycleWorkspaceKind::MainWorktree,
        project_name: project.name.clone(),
        project_path: project.path.clone(),
        worktree_path: project.path.clone(),
        branch: project.branch.clone(),
        detached_head: project.detached_head,
        head_commit: Some(project.head_commit.clone()),
        working_tree: project.working_tree.clone(),
        environment,
        lifecycle: None,
        git_state: if project_usable {
            working_tree_state(&project.working_tree)
        } else {
            WorktreeGitState::Unknown
        },
        merge_state: WorktreeMergeState::Unknown,
        unpushed_state: WorktreeUnpushedState::Unknown,
        activity_state,
        activity_reasons,
        cleanup: CleanupReadiness {
            state: CleanupReadinessState::NotApplicable,
            reasons: vec![LifecycleReason::new(
                LifecycleReasonCode::MainWorktreeOnly,
                "main project worktrees are not linked-worktree cleanup candidates",
            )],
        },
        associated_tasks: tasks,
        associated_agents: agent_labels(&associated_agents),
    }
}

#[allow(clippy::too_many_arguments)]
fn assess_linked_worktree(
    project: &DiscoveredProject,
    worktree: &ProjectWorktree,
    environment: CollectionEnvironment,
    now_unix_ms: u64,
    project_reasons: &[LifecycleReason],
    agent_reasons: &[LifecycleReason],
    task_context: &LifecycleTaskContext,
    task_records: &[moto_dev_center_core::LifecycleTaskRecord],
    task_usable: bool,
    project_usable: bool,
    agent_usable: bool,
    agents_snapshot: Option<&AgentMonitoringSnapshot>,
) -> WorktreeLifecycleAssessment {
    let lifecycle = worktree.lifecycle.as_ref();
    let associated_agents = associated_agents(agents_snapshot, &worktree.path);
    let tasks = associated_tasks(
        task_records,
        LifecycleWorkspaceKind::LinkedWorktree,
        &project.path,
        &worktree.path,
    );
    let task_reasons = task_context_reasons(task_context);
    let mut context_unknown_reasons = Vec::new();
    context_unknown_reasons.extend(project_reasons.iter().cloned());
    context_unknown_reasons.extend(agent_reasons.iter().cloned());
    context_unknown_reasons.extend(task_reasons.iter().cloned());

    let (activity_state, activity_reasons) = activity_assessment(
        now_unix_ms,
        LifecycleWorkspaceKind::LinkedWorktree,
        lifecycle,
        &associated_agents,
        &tasks,
        project_usable,
        agent_usable,
        task_usable,
        &context_unknown_reasons,
    );

    let git_state = if project_usable {
        working_tree_state(&worktree.working_tree)
    } else {
        WorktreeGitState::Unknown
    };
    let merge_state = if project_usable {
        lifecycle
            .map(|value| value.merge_state)
            .unwrap_or(WorktreeMergeState::Unknown)
    } else {
        WorktreeMergeState::Unknown
    };
    let unpushed_state = if project_usable {
        lifecycle
            .map(|value| value.unpushed_state)
            .unwrap_or(WorktreeUnpushedState::Unknown)
    } else {
        WorktreeUnpushedState::Unknown
    };

    let mut blockers: Vec<LifecycleReason> = Vec::new();
    let mut unknowns: Vec<LifecycleReason> = Vec::new();
    unknowns.extend(project_reasons.iter().cloned());
    unknowns.extend(agent_reasons.iter().cloned());
    unknowns.extend(task_reasons);

    if lifecycle.is_none() {
        unknowns.push(LifecycleReason::new(
            LifecycleReasonCode::MissingLifecycleMetadata,
            "publisher snapshot does not include optional worktree lifecycle metadata",
        ));
    } else if let Some(lifecycle) = lifecycle {
        if lifecycle.integration_branch_source
            == moto_dev_center_core::IntegrationBranchSource::Unresolved
            || lifecycle.integration_branch.is_none()
        {
            unknowns.push(LifecycleReason::new(
                LifecycleReasonCode::IntegrationBranchUnresolved,
                lifecycle
                    .integration_branch_reason
                    .clone()
                    .unwrap_or_else(|| {
                        "project integration branch could not be resolved".to_owned()
                    }),
            ));
        }
        match merge_state {
            WorktreeMergeState::Merged => {}
            WorktreeMergeState::Unmerged => blockers.push(LifecycleReason::new(
                LifecycleReasonCode::UnmergedBranch,
                lifecycle.merge_reason.clone().unwrap_or_else(|| {
                    "worktree branch is not merged into the resolved integration branch".to_owned()
                }),
            )),
            WorktreeMergeState::Unknown => unknowns.push(LifecycleReason::new(
                LifecycleReasonCode::MergeStatusUnknown,
                lifecycle.merge_reason.clone().unwrap_or_else(|| {
                    "merge status against the integration branch is unknown".to_owned()
                }),
            )),
        }
        match unpushed_state {
            WorktreeUnpushedState::None => {}
            WorktreeUnpushedState::Some => blockers.push(LifecycleReason::new(
                LifecycleReasonCode::UnpushedCommits,
                format!(
                    "{} local commit(s) are not known to be pushed to the local upstream tracking ref{}",
                    lifecycle.unpushed_commits.unwrap_or(0),
                    if lifecycle.unpushed_commits_truncated { " (bounded count)" } else { "" }
                ),
            )),
            WorktreeUnpushedState::Unknown => unknowns.push(LifecycleReason::new(
                LifecycleReasonCode::UnpushedStatusUnknown,
                lifecycle
                    .unpushed_reason
                    .clone()
                    .unwrap_or_else(|| "local unpushed status is unknown".to_owned()),
            )),
        }
    }
    if worktree.detached_head {
        blockers.push(LifecycleReason::new(
            LifecycleReasonCode::DetachedHead,
            "detached HEAD linked worktrees require manual review",
        ));
    }
    match git_state {
        WorktreeGitState::Clean | WorktreeGitState::Unknown => {}
        WorktreeGitState::Conflicted => blockers.push(LifecycleReason::new(
            LifecycleReasonCode::MergeConflicts,
            "worktree has unresolved merge conflicts",
        )),
        WorktreeGitState::Dirty => {
            if worktree.working_tree.staged > 0 || worktree.working_tree.unstaged > 0 {
                blockers.push(LifecycleReason::new(
                    LifecycleReasonCode::UncommittedChanges,
                    format!(
                        "worktree has {} staged and {} unstaged change(s)",
                        worktree.working_tree.staged, worktree.working_tree.unstaged
                    ),
                ));
            }
            if worktree.working_tree.untracked > 0 {
                blockers.push(LifecycleReason::new(
                    LifecycleReasonCode::UntrackedFiles,
                    format!(
                        "worktree has {} untracked file(s)",
                        worktree.working_tree.untracked
                    ),
                ));
            }
        }
    }
    let active_task_count = tasks.iter().filter(|task| !task.archived).count();
    if active_task_count > 0 {
        blockers.push(LifecycleReason::new(
            LifecycleReasonCode::AssociatedTask,
            format!("{active_task_count} non-archived task(s) are associated with this worktree"),
        ));
    }
    for state in [
        AgentState::Working,
        AgentState::Waiting,
        AgentState::Idle,
        AgentState::Stale,
        AgentState::Unknown,
    ] {
        let count = associated_agents
            .iter()
            .filter(|agent| agent.state == state)
            .count();
        if count > 0 {
            let (code, message) = reason_codes_for_agent_state(state);
            blockers.push(LifecycleReason::new(
                code,
                format!("{message} ({count} associated agent record(s))"),
            ));
        }
    }

    let cleanup = if blockers.is_empty() && unknowns.is_empty() {
        CleanupReadiness {
            state: CleanupReadinessState::Ready,
            reasons: vec![LifecycleReason::new(
                LifecycleReasonCode::ReadOnlyCleanupCandidate,
                "read-only candidate only; no cleanup action is available or automatic",
            )],
        }
    } else if !blockers.is_empty() {
        let mut reasons = blockers;
        reasons.extend(unknowns);
        CleanupReadiness {
            state: CleanupReadinessState::Blocked,
            reasons,
        }
    } else {
        CleanupReadiness {
            state: CleanupReadinessState::Unknown,
            reasons: unknowns,
        }
    };

    WorktreeLifecycleAssessment {
        kind: LifecycleWorkspaceKind::LinkedWorktree,
        project_name: project.name.clone(),
        project_path: project.path.clone(),
        worktree_path: worktree.path.clone(),
        branch: worktree.branch.clone(),
        detached_head: worktree.detached_head,
        head_commit: worktree.head_commit.clone(),
        working_tree: worktree.working_tree.clone(),
        environment,
        lifecycle: worktree.lifecycle.clone(),
        git_state,
        merge_state,
        unpushed_state,
        activity_state,
        activity_reasons,
        cleanup,
        associated_tasks: tasks,
        associated_agents: agent_labels(&associated_agents),
    }
}

fn combined_context_reasons(
    project_reasons: &[LifecycleReason],
    agent_reasons: &[LifecycleReason],
    _task_usable: bool,
) -> Vec<LifecycleReason> {
    let mut reasons = Vec::new();
    reasons.extend(project_reasons.iter().cloned());
    reasons.extend(agent_reasons.iter().cloned());
    reasons
}

fn agent_labels(agents: &[&AgentRecord]) -> Vec<String> {
    agents
        .iter()
        .map(|agent| format!("{}:{}", agent.agent_type, agent.session_id))
        .collect()
}

/// Build a lifecycle response from a project snapshot without agent/task context for tests.
#[must_use]
pub fn assess_projects_only(
    now_unix_ms: u64,
    status: &ProjectsStatusResponse,
) -> WorkspaceLifecycleResponse {
    let empty_agents = AgentsStatusResponse {
        collector: moto_dev_center_core::CollectorConnectivity {
            connected: false,
            last_attempt_unix_ms: None,
            last_success_unix_ms: None,
            last_error: Some("agent context not configured".to_owned()),
        },
        freshness: SnapshotFreshness::Unavailable,
        snapshot_age_seconds: None,
        snapshot: None,
        workspace_metadata: None,
    };
    assess_workspace_lifecycle(
        now_unix_ms,
        status,
        &empty_agents,
        LifecycleTaskInput::Disabled,
    )
}

use moto_dev_center_api::lifecycle::{LifecycleTaskInput, assess_workspace_lifecycle};
use moto_dev_center_core::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch, AgentsStatusResponse,
    CleanupReadinessState, CollectionEnvironment, CollectorConnectivity, DiscoveredProject,
    IntegrationBranchSource, LifecycleReasonCode, LifecycleTaskRecord, LifecycleWorkspaceKind,
    ProjectDiscoverySnapshot, ProjectWorktree, ProjectsStatusResponse, RemoteInfo, RemoteProvider,
    SnapshotFreshness, TaskStatus, WorkingTreeStatus, WorkspaceDomainName, WorkspaceDomainState,
    WorkspaceDomainStatus, WorkspaceLifecycleResponse, WorkspaceMetadataSource,
    WorkspaceMetadataStatus, WorktreeActivityState, WorktreeGitState, WorktreeLifecycle,
    WorktreeMergeState, WorktreeUnpushedState,
};

const NOW: u64 = 1_800_000_000_000;
const PROJECT_PATH: &str = "/tmp/lifecycle-project";
const WORKTREE_PATH: &str = "/tmp/lifecycle-worktree";

type DirtyCase = (
    fn(&mut DiscoveredProject),
    WorktreeGitState,
    LifecycleReasonCode,
);

fn working_tree() -> WorkingTreeStatus {
    WorkingTreeStatus {
        clean: true,
        staged: 0,
        unstaged: 0,
        untracked: 0,
        conflicted: 0,
        has_conflicts: false,
    }
}

fn lifecycle() -> WorktreeLifecycle {
    WorktreeLifecycle {
        integration_branch: Some("develop".to_owned()),
        integration_branch_source: IntegrationBranchSource::WorkmuxBaseBranch,
        integration_branch_reason: None,
        merge_state: WorktreeMergeState::Merged,
        merge_reason: None,
        unpushed_state: WorktreeUnpushedState::None,
        unpushed_commits: None,
        unpushed_commits_truncated: false,
        upstream_ref: Some("refs/remotes/origin/feature".to_owned()),
        unpushed_reason: None,
        last_observed_activity_unix_ms: Some(NOW - 2 * 24 * 60 * 60 * 1000),
        activity_reason: None,
    }
}

fn project() -> DiscoveredProject {
    DiscoveredProject {
        name: "lifecycle-project".to_owned(),
        path: PROJECT_PATH.to_owned(),
        branch: Some("develop".to_owned()),
        detached_head: false,
        head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        working_tree: working_tree(),
        remote: RemoteInfo {
            provider: RemoteProvider::Unknown,
            sanitized_url: None,
        },
        worktrees: vec![ProjectWorktree {
            path: WORKTREE_PATH.to_owned(),
            branch: Some("feature".to_owned()),
            detached_head: false,
            head_commit: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
            working_tree: working_tree(),
            lifecycle: Some(lifecycle()),
        }],
    }
}

fn projects_status() -> ProjectsStatusResponse {
    ProjectsStatusResponse {
        collector: CollectorConnectivity {
            connected: true,
            last_attempt_unix_ms: Some(NOW),
            last_success_unix_ms: Some(NOW),
            last_error: None,
        },
        freshness: SnapshotFreshness::Fresh,
        snapshot_age_seconds: Some(1),
        snapshot: Some(ProjectDiscoverySnapshot {
            collected_at_unix_ms: NOW - 1_000,
            environment: CollectionEnvironment::Host,
            projects: vec![project()],
            truncated: false,
        }),
        workspace_metadata: None,
    }
}

fn agents_status(records: Vec<AgentRecord>) -> AgentsStatusResponse {
    AgentsStatusResponse {
        collector: CollectorConnectivity {
            connected: true,
            last_attempt_unix_ms: Some(NOW),
            last_success_unix_ms: Some(NOW),
            last_error: None,
        },
        freshness: SnapshotFreshness::Fresh,
        snapshot_age_seconds: Some(1),
        snapshot: Some(AgentMonitoringSnapshot {
            collected_at_unix_ms: NOW - 1_000,
            environment: CollectionEnvironment::Host,
            stale_after_seconds: 30,
            retention_seconds: 3600,
            integrations: vec![AgentIntegration {
                kind: AgentIntegrationKind::PiProjectStatusBridge,
                status: AgentIntegrationStatus::Active,
            }],
            agents: records,
            truncated: false,
        }),
        workspace_metadata: None,
    }
}

fn agent(state: AgentState) -> AgentRecord {
    AgentRecord {
        agent_type: "pi".to_owned(),
        session_id: format!("{state:?}-session"),
        reported_state: if state == AgentState::Stale {
            AgentState::Working
        } else {
            state
        },
        state,
        status_updated_at_unix_ms: NOW - 1_000,
        heartbeat_unix_ms: NOW - 1_000,
        workspace: AgentWorkspaceAssociation {
            workspace_path: WORKTREE_PATH.to_owned(),
            match_kind: AgentWorkspaceMatch::Worktree,
            project_name: Some("lifecycle-project".to_owned()),
            project_path: Some(PROJECT_PATH.to_owned()),
            worktree_path: Some(WORKTREE_PATH.to_owned()),
            branch: Some("feature".to_owned()),
        },
    }
}

fn available_tasks(records: Vec<LifecycleTaskRecord>) -> LifecycleTaskInput {
    LifecycleTaskInput::Available {
        records,
        truncated: false,
    }
}

fn assess(tasks: LifecycleTaskInput) -> WorkspaceLifecycleResponse {
    assess_workspace_lifecycle(NOW, &projects_status(), &agents_status(Vec::new()), tasks)
}

fn assess_with(
    projects: &ProjectsStatusResponse,
    agents: &AgentsStatusResponse,
    tasks: LifecycleTaskInput,
) -> WorkspaceLifecycleResponse {
    assess_workspace_lifecycle(NOW, projects, agents, tasks)
}

fn linked(
    response: &WorkspaceLifecycleResponse,
) -> &moto_dev_center_core::WorktreeLifecycleAssessment {
    response
        .worktrees
        .iter()
        .find(|worktree| worktree.kind == LifecycleWorkspaceKind::LinkedWorktree)
        .expect("linked worktree assessment")
}

fn task(status: TaskStatus, archived: bool) -> LifecycleTaskRecord {
    LifecycleTaskRecord {
        id: "task-1".to_owned(),
        status,
        project_path: Some(PROJECT_PATH.to_owned()),
        worktree_path: Some(WORKTREE_PATH.to_owned()),
        archived,
    }
}

fn has_reason(response: &WorkspaceLifecycleResponse, code: LifecycleReasonCode) -> bool {
    linked(response)
        .cleanup
        .reasons
        .iter()
        .any(|reason| reason.code == code)
}

#[test]
fn ready_candidate_is_read_only_and_main_worktree_is_not_applicable() {
    let response = assess(available_tasks(Vec::new()));
    assert_eq!(
        response.context.projects.environment,
        Some(CollectionEnvironment::Host)
    );
    assert_eq!(response.context.agents.stale_after_seconds, Some(30));
    assert_eq!(linked(&response).git_state, WorktreeGitState::Clean);
    assert_eq!(linked(&response).merge_state, WorktreeMergeState::Merged);
    assert_eq!(
        linked(&response).unpushed_state,
        WorktreeUnpushedState::None
    );
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Inactive
    );
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::ReadOnlyCleanupCandidate
    ));
    assert!(
        linked(&response).cleanup.reasons[0]
            .message
            .contains("no cleanup action")
    );

    let main = response
        .worktrees
        .iter()
        .find(|worktree| worktree.kind == LifecycleWorkspaceKind::MainWorktree)
        .expect("main worktree");
    assert_eq!(main.cleanup.state, CleanupReadinessState::NotApplicable);
    assert_eq!(main.activity_state, WorktreeActivityState::Unknown);
    assert_eq!(
        main.cleanup.reasons[0].code,
        LifecycleReasonCode::MainWorktreeOnly
    );
}

#[test]
fn dirty_conflicted_unmerged_unpushed_unresolved_and_detached_states_block_conservatively() {
    let mut response = assess(available_tasks(Vec::new()));
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    let cases: Vec<DirtyCase> = vec![
        (
            |project| {
                project.worktrees[0].working_tree.clean = false;
                project.worktrees[0].working_tree.staged = 1;
            },
            WorktreeGitState::Dirty,
            LifecycleReasonCode::UncommittedChanges,
        ),
        (
            |project| {
                project.worktrees[0].working_tree.clean = false;
                project.worktrees[0].working_tree.untracked = 2;
            },
            WorktreeGitState::Dirty,
            LifecycleReasonCode::UntrackedFiles,
        ),
        (
            |project| {
                project.worktrees[0].working_tree.clean = false;
                project.worktrees[0].working_tree.has_conflicts = true;
                project.worktrees[0].working_tree.conflicted = 1;
            },
            WorktreeGitState::Conflicted,
            LifecycleReasonCode::MergeConflicts,
        ),
    ];
    for (mutate, expected_state, expected_code) in cases {
        let mut projects = projects_status();
        mutate(
            projects
                .snapshot
                .as_mut()
                .unwrap()
                .projects
                .first_mut()
                .unwrap(),
        );
        response = assess_with(
            &projects,
            &agents_status(Vec::new()),
            available_tasks(Vec::new()),
        );
        assert_eq!(linked(&response).git_state, expected_state);
        assert_eq!(
            linked(&response).cleanup.state,
            CleanupReadinessState::Blocked
        );
        assert!(has_reason(&response, expected_code));
    }

    let mut projects = projects_status();
    projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap()
        .merge_state = WorktreeMergeState::Unmerged;
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Blocked
    );
    assert!(has_reason(&response, LifecycleReasonCode::UnmergedBranch));

    let mut projects = projects_status();
    let lifecycle = projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap();
    lifecycle.unpushed_state = WorktreeUnpushedState::Some;
    lifecycle.unpushed_commits = Some(3);
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(&response, LifecycleReasonCode::UnpushedCommits));

    let mut projects = projects_status();
    let lifecycle = projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap();
    lifecycle.unpushed_state = WorktreeUnpushedState::Unknown;
    lifecycle.unpushed_reason = Some("missing upstream".to_owned());
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Unknown
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::UnpushedStatusUnknown
    ));

    let mut projects = projects_status();
    let lifecycle = projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap();
    lifecycle.integration_branch = None;
    lifecycle.integration_branch_source = IntegrationBranchSource::Unresolved;
    lifecycle.integration_branch_reason = Some("no integration branch".to_owned());
    lifecycle.merge_state = WorktreeMergeState::Unknown;
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::IntegrationBranchUnresolved
    ));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::MergeStatusUnknown
    ));

    let mut projects = projects_status();
    let worktree = &mut projects.snapshot.as_mut().unwrap().projects[0].worktrees[0];
    worktree.detached_head = true;
    worktree.branch = None;
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(&response, LifecycleReasonCode::DetachedHead));

    let mut projects = projects_status();
    projects.snapshot.as_mut().unwrap().projects[0].worktrees[0].lifecycle = None;
    response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(linked(&response).merge_state, WorktreeMergeState::Unknown);
    assert_eq!(
        linked(&response).unpushed_state,
        WorktreeUnpushedState::Unknown
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::MissingLifecycleMetadata
    ));
}

#[test]
fn every_agent_lifecycle_state_preserves_identity_and_idle_stale_unknown_block_cleanup() {
    for (state, code) in [
        (AgentState::Working, LifecycleReasonCode::WorkingAgent),
        (AgentState::Waiting, LifecycleReasonCode::WaitingAgent),
        (AgentState::Idle, LifecycleReasonCode::IdleAgent),
        (AgentState::Stale, LifecycleReasonCode::StaleAgent),
        (AgentState::Unknown, LifecycleReasonCode::UnknownAgent),
    ] {
        let response = assess_with(
            &projects_status(),
            &agents_status(vec![agent(state)]),
            available_tasks(Vec::new()),
        );
        assert_eq!(
            linked(&response).cleanup.state,
            CleanupReadinessState::Blocked
        );
        assert!(has_reason(&response, code));
        assert_eq!(response.agents[0].state, state);
        assert!(response.agents[0].cleanup.blocks_cleanup);
        if matches!(state, AgentState::Working | AgentState::Waiting) {
            assert_eq!(
                linked(&response).activity_state,
                WorktreeActivityState::Active
            );
        }
        if state == AgentState::Idle {
            assert!(
                response.agents[0]
                    .cleanup
                    .reason
                    .as_deref()
                    .unwrap()
                    .contains("not safe to terminate")
            );
        }
        if state == AgentState::Stale {
            assert_eq!(response.agents[0].reported_state, AgentState::Working);
        }
    }

    for state in [AgentState::Completed, AgentState::Error] {
        let response = assess_with(
            &projects_status(),
            &agents_status(vec![agent(state)]),
            available_tasks(Vec::new()),
        );
        assert_eq!(
            linked(&response).cleanup.state,
            CleanupReadinessState::Ready
        );
        assert!(!response.agents[0].cleanup.blocks_cleanup);
        assert_eq!(response.agents[0].state, state);
    }
}

#[test]
fn canonical_agent_association_never_uses_prefix_or_case_folding() {
    let mut unmatched = agent(AgentState::Working);
    unmatched.workspace = AgentWorkspaceAssociation {
        workspace_path: WORKTREE_PATH.to_uppercase(),
        match_kind: AgentWorkspaceMatch::Unmatched,
        project_name: None,
        project_path: None,
        worktree_path: None,
        branch: None,
    };
    let response = assess_with(
        &projects_status(),
        &agents_status(vec![unmatched]),
        available_tasks(Vec::new()),
    );
    assert!(linked(&response).associated_agents.is_empty());
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    assert_eq!(
        response.agents[0].workspace.match_kind,
        AgentWorkspaceMatch::Unmatched
    );
}

#[test]
fn task_associations_active_signals_archives_and_truncation_are_conservative() {
    let response = assess(available_tasks(vec![task(TaskStatus::Todo, false)]));
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Blocked
    );
    assert!(has_reason(&response, LifecycleReasonCode::AssociatedTask));
    assert_eq!(linked(&response).associated_tasks.len(), 1);

    for status in [TaskStatus::InProgress, TaskStatus::Review] {
        let response = assess(available_tasks(vec![task(status, false)]));
        assert_eq!(
            linked(&response).activity_state,
            WorktreeActivityState::Active
        );
    }

    let response = assess(available_tasks(vec![task(TaskStatus::Done, true)]));
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    assert!(linked(&response).associated_tasks[0].archived);

    let response = assess(LifecycleTaskInput::Available {
        records: Vec::new(),
        truncated: true,
    });
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Unknown
    );
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Unknown
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::TaskContextTruncated
    ));

    for (input, code) in [
        (
            LifecycleTaskInput::Disabled,
            LifecycleReasonCode::TaskContextDisabled,
        ),
        (
            LifecycleTaskInput::Unavailable,
            LifecycleReasonCode::TaskContextUnavailable,
        ),
        (
            LifecycleTaskInput::Incompatible,
            LifecycleReasonCode::TaskContextIncompatible,
        ),
    ] {
        let response = assess(input);
        assert_eq!(
            linked(&response).activity_state,
            WorktreeActivityState::Unknown
        );
        assert_eq!(
            linked(&response).cleanup.state,
            CleanupReadinessState::Unknown
        );
        assert!(has_reason(&response, code));
    }
}

#[test]
fn activity_thresholds_and_degraded_project_agent_context_never_fabricate_ready() {
    let mut projects = projects_status();
    projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap()
        .last_observed_activity_unix_ms = Some(NOW - 15 * 24 * 60 * 60 * 1000);
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::PotentiallyAbandoned
    );
    assert!(
        linked(&response)
            .activity_reasons
            .iter()
            .any(|reason| reason.code == LifecycleReasonCode::AbandonedThresholdExceeded)
    );

    let mut projects = projects_status();
    projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap()
        .last_observed_activity_unix_ms = Some(NOW - 1_000);
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Active
    );

    let mut projects = projects_status();
    projects.snapshot.as_mut().unwrap().projects[0].worktrees[0]
        .lifecycle
        .as_mut()
        .unwrap()
        .last_observed_activity_unix_ms = None;
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Unknown
    );

    let mut projects = projects_status();
    projects.freshness = SnapshotFreshness::Stale;
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Unknown
    );
    assert_eq!(linked(&response).git_state, WorktreeGitState::Unknown);
    assert!(has_reason(
        &response,
        LifecycleReasonCode::ProjectContextStale
    ));

    let mut projects = projects_status();
    projects.collector.connected = false;
    projects.snapshot.as_mut().unwrap().truncated = true;
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::ProjectContextDisconnected
    ));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::ProjectContextTruncated
    ));
    assert_ne!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );

    let mut agents = agents_status(Vec::new());
    agents.snapshot.as_mut().unwrap().integrations[0].status = AgentIntegrationStatus::Disabled;
    let response = assess_with(&projects_status(), &agents, available_tasks(Vec::new()));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::AgentContextDisabled
    ));
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Unknown
    );

    let mut agents = agents_status(Vec::new());
    agents.freshness = SnapshotFreshness::Stale;
    agents.snapshot.as_mut().unwrap().truncated = true;
    let response = assess_with(&projects_status(), &agents, available_tasks(Vec::new()));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::AgentContextStale
    ));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::AgentContextTruncated
    ));
    assert_ne!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );

    let mut projects = projects_status();
    projects.freshness = SnapshotFreshness::Unavailable;
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::ProjectContextUnavailable
    ));
    assert_ne!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );

    let mut projects = projects_status();
    projects.workspace_metadata = Some(WorkspaceMetadataStatus {
        source: WorkspaceMetadataSource::Bridge,
        freshness: SnapshotFreshness::Fresh,
        published_at_unix_ms: Some(NOW),
        snapshot_age_seconds: Some(1),
        sequence: Some(1),
        publisher_version: Some("fixture".to_owned()),
        partial: true,
        truncated: true,
        error: None,
        domains: vec![WorkspaceDomainState {
            domain: WorkspaceDomainName::Projects,
            status: WorkspaceDomainStatus::Partial,
            truncated: true,
            error: Some("partial fixture".to_owned()),
        }],
    });
    let response = assess_with(
        &projects,
        &agents_status(Vec::new()),
        available_tasks(Vec::new()),
    );
    assert!(has_reason(
        &response,
        LifecycleReasonCode::WorkspaceMetadataUnavailable
    ));
    assert_ne!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );

    let mut agents = agents_status(Vec::new());
    agents.freshness = SnapshotFreshness::Unavailable;
    agents.snapshot = None;
    let response = assess_with(&projects_status(), &agents, available_tasks(Vec::new()));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::AgentContextUnavailable
    ));
    assert_eq!(
        linked(&response).activity_state,
        WorktreeActivityState::Unknown
    );

    for (status, code) in [
        (
            AgentIntegrationStatus::Unavailable,
            LifecycleReasonCode::AgentContextUnavailable,
        ),
        (
            AgentIntegrationStatus::Unsupported,
            LifecycleReasonCode::AgentContextUnsupported,
        ),
    ] {
        let mut agents = agents_status(Vec::new());
        agents.snapshot.as_mut().unwrap().integrations[0].status = status;
        let response = assess_with(&projects_status(), &agents, available_tasks(Vec::new()));
        assert!(has_reason(&response, code));
        assert_ne!(
            linked(&response).cleanup.state,
            CleanupReadinessState::Ready
        );
    }

    let mut agents = agents_status(Vec::new());
    agents.collector.connected = false;
    let response = assess_with(&projects_status(), &agents, available_tasks(Vec::new()));
    assert!(has_reason(
        &response,
        LifecycleReasonCode::AgentContextDisconnected
    ));
}

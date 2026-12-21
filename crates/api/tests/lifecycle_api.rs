use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use moto_dev_center_api::tasks::store::{NewTask, TaskStore};
use moto_dev_center_api::{
    AgentCache, AiUsageCache, CollectorCache, ContainerCache, OpenSpecCache, ProjectCache,
    SystemCache, TaskService, TasksConfig, app, app_with_all_domain_caches_tasks_and_static_assets,
};
use moto_dev_center_core::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    CleanupReadinessState, CollectionEnvironment, DiscoveredProject, IntegrationBranchSource,
    LifecycleWorkspaceKind, ProjectDiscoverySnapshot, ProjectWorktree, RemoteInfo, RemoteProvider,
    TaskPriority, TaskStatus, WorkingTreeStatus, WorkspaceLifecycleResponse, WorktreeLifecycle,
    WorktreeMergeState, WorktreeUnpushedState,
};
use tower::ServiceExt;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
const PROJECT_PATH: &str = "/tmp/api-lifecycle-project";
const WORKTREE_PATH: &str = "/tmp/api-lifecycle-worktree";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-lifecycle-api-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn service(&self) -> TaskService {
        TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            self.0.to_str(),
            Some("http://localhost:5173"),
        ))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clean() -> WorkingTreeStatus {
    WorkingTreeStatus {
        clean: true,
        staged: 0,
        unstaged: 0,
        untracked: 0,
        conflicted: 0,
        has_conflicts: false,
    }
}

fn projects(environment: CollectionEnvironment) -> ProjectDiscoverySnapshot {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: now,
        environment,
        projects: vec![DiscoveredProject {
            name: "api-lifecycle-project".to_owned(),
            path: PROJECT_PATH.to_owned(),
            branch: Some("develop".to_owned()),
            detached_head: false,
            head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            working_tree: clean(),
            remote: RemoteInfo {
                provider: RemoteProvider::Unknown,
                sanitized_url: None,
            },
            worktrees: vec![ProjectWorktree {
                path: WORKTREE_PATH.to_owned(),
                branch: Some("feature".to_owned()),
                detached_head: false,
                head_commit: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
                working_tree: clean(),
                lifecycle: Some(WorktreeLifecycle {
                    integration_branch: Some("develop".to_owned()),
                    integration_branch_source: IntegrationBranchSource::MainWorktreeBranch,
                    integration_branch_reason: None,
                    merge_state: WorktreeMergeState::Merged,
                    merge_reason: None,
                    unpushed_state: WorktreeUnpushedState::None,
                    unpushed_commits: None,
                    unpushed_commits_truncated: false,
                    upstream_ref: Some("refs/remotes/origin/feature".to_owned()),
                    unpushed_reason: None,
                    last_observed_activity_unix_ms: Some(now),
                    activity_reason: None,
                }),
            }],
        }],
        truncated: false,
    }
}

fn agents(
    environment: CollectionEnvironment,
    status: AgentIntegrationStatus,
) -> AgentMonitoringSnapshot {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    AgentMonitoringSnapshot {
        collected_at_unix_ms: now,
        environment,
        stale_after_seconds: 30,
        retention_seconds: 3600,
        integrations: vec![AgentIntegration {
            kind: AgentIntegrationKind::PiProjectStatusBridge,
            status,
        }],
        agents: Vec::new(),
        truncated: false,
    }
}

async fn lifecycle_router(tasks: TaskService) -> axum::Router {
    let stale_after = Duration::from_secs(30);
    let collector = CollectorCache::new(stale_after);
    let project_cache = ProjectCache::new(stale_after);
    let agent_cache = AgentCache::new(stale_after);
    let now = SystemTime::now();
    project_cache
        .record_success_at(projects(CollectionEnvironment::Host), now)
        .await;
    agent_cache
        .record_success_at(
            agents(CollectionEnvironment::Host, AgentIntegrationStatus::Active),
            now,
        )
        .await;
    app_with_all_domain_caches_tasks_and_static_assets(
        collector,
        project_cache,
        agent_cache,
        OpenSpecCache::new(stale_after),
        SystemCache::new(stale_after),
        ContainerCache::new(stale_after),
        AiUsageCache::new(stale_after),
        tasks,
        None,
    )
}

async fn request(router: axum::Router, method: &str, uri: &str) -> (StatusCode, Vec<u8>) {
    let response = router
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("router responds");
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, body)
}

fn linked(
    response: &WorkspaceLifecycleResponse,
) -> &moto_dev_center_core::WorktreeLifecycleAssessment {
    response
        .worktrees
        .iter()
        .find(|worktree| worktree.kind == LifecycleWorkspaceKind::LinkedWorktree)
        .expect("linked worktree")
}

#[tokio::test]
async fn lifecycle_get_head_and_methods_are_read_only_and_existing_routes_remain_compatible() {
    let (status, body) = request(app(), "GET", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::OK);
    let lifecycle: WorkspaceLifecycleResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        lifecycle.context.tasks.availability,
        moto_dev_center_core::TaskContextAvailability::Disabled
    );
    assert!(lifecycle.worktrees.is_empty());
    assert!(lifecycle.agents.is_empty());

    let (status, body) = request(app(), "HEAD", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    let (status, _) = request(app(), "POST", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, _) = request(app(), "DELETE", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    for uri in [
        "/api/health",
        "/api/version",
        "/api/collector/status",
        "/api/projects",
        "/api/agents",
        "/api/openspec",
    ] {
        let (status, _) = request(app(), "GET", uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    let (status, body) = request(app(), "GET", "/api/not-a-route").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(String::from_utf8(body).unwrap().contains("not_found"));
}

#[tokio::test]
async fn lifecycle_endpoint_returns_ready_blocked_and_not_applicable_with_content_free_task_context()
 {
    let empty = TempDir::new("ready");
    let (status, body) = request(
        lifecycle_router(empty.service()).await,
        "GET",
        "/api/workspace-lifecycle",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let response: WorkspaceLifecycleResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    assert_eq!(
        response.context.projects.environment,
        Some(CollectionEnvironment::Host)
    );
    assert_eq!(
        response.context.agents.source.environment,
        Some(CollectionEnvironment::Host)
    );
    assert_eq!(response.worktrees.len(), 2);
    assert!(response.worktrees.iter().any(|worktree| {
        worktree.kind == LifecycleWorkspaceKind::MainWorktree
            && worktree.cleanup.state == CleanupReadinessState::NotApplicable
    }));

    let associated = TempDir::new("associated");
    let store = TaskStore::open(&associated.0).unwrap();
    let task = store
        .create(
            NewTask {
                title: "Sensitive lifecycle task title".to_owned(),
                description: "Sensitive lifecycle task description".to_owned(),
                status: TaskStatus::InProgress,
                priority: TaskPriority::High,
                due_date: None,
                project_path: Some(PROJECT_PATH.to_owned()),
                worktree_path: Some(WORKTREE_PATH.to_owned()),
                openspec_change_name: None,
                openspec_workspace_path: None,
            },
            1_000,
        )
        .unwrap();
    drop(store);
    let database = associated.0.join("tasks.sqlite3");
    let before = fs::read(&database).unwrap();
    let router = lifecycle_router(associated.service()).await;
    let (status, body) = request(router.clone(), "GET", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(body.clone()).unwrap();
    assert!(!text.contains("Sensitive lifecycle task title"));
    assert!(!text.contains("Sensitive lifecycle task description"));
    assert!(!text.contains(associated.0.to_str().unwrap()));
    let response: WorkspaceLifecycleResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Blocked
    );
    assert_eq!(linked(&response).associated_tasks.len(), 1);
    assert_eq!(linked(&response).associated_tasks[0].id, task.id);
    assert_eq!(
        linked(&response).associated_tasks[0].status,
        TaskStatus::InProgress
    );
    assert_eq!(fs::read(&database).unwrap(), before);

    let (status, body) = request(router.clone(), "HEAD", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    let (status, _) = request(router.clone(), "POST", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(fs::read(&database).unwrap(), before);

    let (status, _) = request(router, "GET", "/api/tasks").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fs::read(&database).unwrap(), before);
}

#[test]
fn lifecycle_handler_has_no_repository_process_network_or_mutation_boundary() {
    let source = include_str!("../src/lifecycle.rs");
    for forbidden in [
        "std::fs",
        "std::process::Command",
        "tokio::process",
        "gix::",
        "TcpStream",
        "UnixStream",
        "reqwest",
        "delete_worktree",
        "delete_branch",
        "terminate_agent",
        "execute_task",
        "fetch(",
    ] {
        assert!(
            !source.contains(forbidden),
            "forbidden boundary: {forbidden}"
        );
    }
    let routes = include_str!("../src/lib.rs");
    assert_eq!(routes.matches("/api/workspace-lifecycle").count(), 1);
    assert!(routes.contains("get(lifecycle::workspace_lifecycle)"));
}

#[tokio::test]
async fn stale_disconnected_truncated_disabled_context_preserves_provenance_and_never_reports_ready()
 {
    let stale_after = Duration::from_secs(30);
    let collector = CollectorCache::new(stale_after);
    let project_cache = ProjectCache::new(stale_after);
    let agent_cache = AgentCache::new(stale_after);
    let now = SystemTime::now();
    let mut project_snapshot = projects(CollectionEnvironment::Container);
    project_snapshot.truncated = true;
    project_cache
        .record_success_at(project_snapshot, now - Duration::from_secs(60))
        .await;
    project_cache
        .record_failure_at("fixture disconnected", now)
        .await;
    agent_cache
        .record_success_at(
            agents(
                CollectionEnvironment::Container,
                AgentIntegrationStatus::Disabled,
            ),
            now,
        )
        .await;
    let router = app_with_all_domain_caches_tasks_and_static_assets(
        collector,
        project_cache,
        agent_cache,
        OpenSpecCache::new(stale_after),
        SystemCache::new(stale_after),
        ContainerCache::new(stale_after),
        AiUsageCache::new(stale_after),
        TaskService::disabled(),
        None,
    );
    let (status, body) = request(router, "GET", "/api/workspace-lifecycle").await;
    assert_eq!(status, StatusCode::OK);
    let response: WorkspaceLifecycleResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        response.context.projects.environment,
        Some(CollectionEnvironment::Container)
    );
    assert_eq!(
        response.context.agents.source.environment,
        Some(CollectionEnvironment::Container)
    );
    assert!(response.context.projects.truncated);
    assert!(!response.context.projects.connected);
    assert!(
        response
            .context
            .projects
            .last_error
            .as_deref()
            .unwrap()
            .contains("disconnected")
    );
    assert_ne!(
        linked(&response).cleanup.state,
        CleanupReadinessState::Ready
    );
    assert_eq!(
        linked(&response).activity_state,
        moto_dev_center_core::WorktreeActivityState::Unknown
    );
    assert_eq!(linked(&response).merge_state, WorktreeMergeState::Unknown);
    assert_eq!(
        linked(&response).unpushed_state,
        WorktreeUnpushedState::Unknown
    );
    assert_eq!(
        response.context.tasks.availability,
        moto_dev_center_core::TaskContextAvailability::Disabled
    );
}

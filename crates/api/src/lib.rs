//! HTTP API for Moto Dev Center.
//!
//! The router is constructed in this library so integration tests can exercise
//! it in-process without binding a network socket.

pub mod agents;
pub mod ai_usage;
pub mod collector;
pub mod config;
pub mod containers;
pub mod jobs;
pub mod lifecycle;
pub mod logging;
pub mod openspec;
pub mod projects;
pub mod system;
pub mod tasks;

use std::path::PathBuf;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{any, get};
use axum::{Json, Router};
use moto_dev_center_core::{
    AgentsStatusResponse, AiUsageStatusResponse, CollectorStatusResponse, ContainersStatusResponse,
    HealthResponse, OpenSpecStatusResponse, ProjectsStatusResponse, SystemStatusResponse,
    VersionResponse,
};
use tokio::net::TcpListener;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

pub use agents::AgentCache;
pub use ai_usage::AiUsageCache;
pub use collector::{CollectorCache, CollectorClient, CollectorConfig};
pub use config::{Config, ConfigError};
pub use containers::ContainerCache;
pub use jobs::{JobsConfig, JobsService};
pub use logging::init_tracing;
pub use openspec::OpenSpecCache;
pub use projects::ProjectCache;
pub use system::SystemCache;
pub use tasks::{TaskService, TasksConfig};

#[derive(Clone)]
pub(crate) struct AppState {
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
    ai_usage: AiUsageCache,
    tasks: TaskService,
    jobs: JobsService,
}

/// Build the API router with offline collector, project, agent, and OpenSpec caches.
pub fn app() -> Router {
    let stale_after = CollectorConfig::default().stale_after;
    app_with_complete_caches(
        CollectorCache::new(stale_after),
        ProjectCache::new(stale_after),
        AgentCache::new(stale_after),
        OpenSpecCache::new(stale_after),
    )
}

/// Build the API router with a specific collector cache and empty domain caches.
pub fn app_with_collector(cache: CollectorCache) -> Router {
    let stale_after = cache.stale_after();
    app_with_complete_caches(
        cache,
        ProjectCache::new(stale_after),
        AgentCache::new(stale_after),
        OpenSpecCache::new(stale_after),
    )
}

/// Build the API router with specific collector and project caches and empty remaining caches.
pub fn app_with_caches(collector: CollectorCache, projects: ProjectCache) -> Router {
    let stale_after = collector.stale_after();
    app_with_complete_caches(
        collector,
        projects,
        AgentCache::new(stale_after),
        OpenSpecCache::new(stale_after),
    )
}

/// Build the API router with specific collector, project, and agent caches and an empty OpenSpec cache.
pub fn app_with_all_caches(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
) -> Router {
    let stale_after = collector.stale_after();
    app_with_complete_caches(collector, projects, agents, OpenSpecCache::new(stale_after))
}

/// Build the API router with specific collector, project, agent, and OpenSpec caches.
pub fn app_with_complete_caches(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
) -> Router {
    let stale_after = collector.stale_after();
    app_with_system_cache(
        collector,
        projects,
        agents,
        openspec,
        SystemCache::new(stale_after),
    )
}

/// Build the API router with specific existing caches and a system cache.
pub fn app_with_system_cache(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
) -> Router {
    let stale_after = collector.stale_after();
    app_with_infrastructure_caches(
        collector,
        projects,
        agents,
        openspec,
        system,
        ContainerCache::new(stale_after),
    )
}

/// Build the API router with all six domain caches.
pub fn app_with_infrastructure_caches(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
) -> Router {
    app_with_infrastructure_caches_and_static_assets(
        collector, projects, agents, openspec, system, containers, None,
    )
}

/// Build the API router with all six caches and an optional static SPA directory.
pub fn app_with_infrastructure_caches_and_static_assets(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
    static_dir: Option<PathBuf>,
) -> Router {
    let stale_after = collector.stale_after();
    app_with_all_domain_caches_and_static_assets(
        collector,
        projects,
        agents,
        openspec,
        system,
        containers,
        AiUsageCache::new(stale_after),
        static_dir,
    )
}

/// Build the API router with all domain caches including hybrid AI usage.
#[allow(clippy::too_many_arguments)]
pub fn app_with_all_domain_caches_and_static_assets(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
    ai_usage: AiUsageCache,
    static_dir: Option<PathBuf>,
) -> Router {
    app_with_all_domain_caches_tasks_and_static_assets(
        collector,
        projects,
        agents,
        openspec,
        system,
        containers,
        ai_usage,
        TaskService::disabled(),
        static_dir,
    )
}

/// Build the API router with all domain caches, validated task service, and optional static SPA.
#[allow(clippy::too_many_arguments)]
pub fn app_with_all_domain_caches_tasks_and_static_assets(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
    ai_usage: AiUsageCache,
    tasks: TaskService,
    static_dir: Option<PathBuf>,
) -> Router {
    app_with_all_domain_caches_tasks_jobs_and_static_assets(
        collector,
        projects,
        agents,
        openspec,
        system,
        containers,
        ai_usage,
        tasks,
        JobsService::disabled(),
        static_dir,
    )
}

/// Build the API router with all domain caches, task service, job service, and optional static SPA.
#[allow(clippy::too_many_arguments)]
pub fn app_with_all_domain_caches_tasks_jobs_and_static_assets(
    collector: CollectorCache,
    projects: ProjectCache,
    agents: AgentCache,
    openspec: OpenSpecCache,
    system: SystemCache,
    containers: ContainerCache,
    ai_usage: AiUsageCache,
    tasks: TaskService,
    jobs: JobsService,
    static_dir: Option<PathBuf>,
) -> Router {
    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
        .on_response(DefaultOnResponse::new().level(Level::INFO));

    let routes = Router::new()
        .route("/api/health", get(health))
        .route("/api/version", get(version))
        .route("/api/collector/status", get(collector_status))
        .route("/api/projects", get(projects_status))
        .route("/api/agents", get(agents_status))
        .route("/api/openspec", get(openspec_status))
        .route("/api/system", get(system_status))
        .route("/api/containers", get(containers_status))
        .route("/api/ai-usage", get(ai_usage_status))
        .route(
            "/api/workspace-lifecycle",
            get(lifecycle::workspace_lifecycle),
        )
        .merge(tasks::router(tasks.clone()))
        .merge(jobs::router(jobs.clone()))
        .route("/api", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found));

    let router = if let Some(dir) = static_dir {
        let index = dir.join("index.html");
        routes.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
    } else {
        routes
    };

    router.layer(trace_layer).with_state(AppState {
        collector,
        projects,
        agents,
        openspec,
        system,
        containers,
        ai_usage,
        tasks,
        jobs,
    })
}

async fn api_not_found() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"error": "not_found", "message": "API route not found"})),
    )
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse::ok())
}

async fn version() -> Json<VersionResponse> {
    Json(VersionResponse::current())
}

async fn collector_status(State(state): State<AppState>) -> Json<CollectorStatusResponse> {
    Json(state.collector.status().await)
}

async fn projects_status(State(state): State<AppState>) -> Json<ProjectsStatusResponse> {
    Json(state.projects.status().await)
}

async fn agents_status(State(state): State<AppState>) -> Json<AgentsStatusResponse> {
    Json(state.agents.status().await)
}

async fn openspec_status(State(state): State<AppState>) -> Json<OpenSpecStatusResponse> {
    Json(state.openspec.status().await)
}

async fn system_status(State(state): State<AppState>) -> Json<SystemStatusResponse> {
    Json(state.system.status().await)
}

async fn containers_status(State(state): State<AppState>) -> Json<ContainersStatusResponse> {
    Json(state.containers.status().await)
}

async fn ai_usage_status(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<AiUsageStatusResponse>, (StatusCode, Json<serde_json::Value>)> {
    let query = ai_usage::parse_query(params)?;
    Ok(Json(
        state
            .ai_usage
            .status_for_query(query, std::time::SystemTime::now())
            .await,
    ))
}

/// Resolve when the process receives SIGINT or SIGTERM.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, shutting down"),
        () = terminate => tracing::info!("received SIGTERM, shutting down"),
    }
}

/// Run the API server until a shutdown signal is received.
pub async fn run(config: Config) -> Result<(), String> {
    config
        .validate_bind_policy()
        .map_err(|error| error.to_string())?;
    let static_dir = config
        .validated_static_dir()
        .map_err(|error| error.to_string())?;
    let task_service = TaskService::from_config(&config.tasks);
    let jobs_service = JobsService::from_config(&config.jobs);
    let bind_addr = config.bind_addr();
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|error| format!("failed to bind {bind_addr}: {error}"))?;
    let local_addr = listener
        .local_addr()
        .map_err(|error| format!("failed to read local address: {error}"))?;

    let collector_config = config.collector.clone();
    let cache = CollectorCache::new(collector_config.stale_after);
    let project_cache = ProjectCache::new(collector_config.stale_after);
    let agent_cache = AgentCache::new(collector_config.stale_after);
    let openspec_cache = OpenSpecCache::new(collector_config.stale_after);
    let system_cache = SystemCache::new(collector_config.stale_after);
    let container_cache = ContainerCache::new(collector_config.stale_after);
    let ai_usage_cache = AiUsageCache::new(collector_config.stale_after);
    let client = CollectorClient::new(
        collector_config.socket_path.clone(),
        collector_config.request_timeout,
    );

    let static_dir_display = static_dir
        .as_deref()
        .map_or_else(|| "disabled".to_owned(), |path| path.display().to_string());
    tracing::info!(
        address = %local_addr,
        host = %config.host,
        port = config.port,
        service = moto_dev_center_core::SERVICE_NAME,
        version = moto_dev_center_core::SERVICE_VERSION,
        collector_socket = %collector_config.socket_path.display(),
        static_dir = %static_dir_display,
        collector_refresh_interval_secs = collector_config.refresh_interval.as_secs(),
        collector_request_timeout_ms = collector_config.request_timeout.as_millis() as u64,
        collector_stale_after_secs = collector_config.stale_after.as_secs(),
        task_state = task_service.state_code(),
        jobs_state = jobs_service.state_code(),
        "starting Moto Dev Center API"
    );

    let refresh_handle = collector::spawn_refresh_task(
        client.clone(),
        cache.clone(),
        collector_config.refresh_interval,
    );
    let project_refresh_handle = projects::spawn_project_refresh_task(
        client.clone(),
        project_cache.clone(),
        collector_config.refresh_interval,
    );
    let agent_refresh_handle = agents::spawn_agent_refresh_task(
        client.clone(),
        agent_cache.clone(),
        collector_config.refresh_interval,
    );
    let openspec_refresh_handle = openspec::spawn_openspec_refresh_task(
        client.clone(),
        openspec_cache.clone(),
        collector_config.refresh_interval,
    );
    let system_refresh_handle = system::spawn_system_refresh_task(
        client.clone(),
        system_cache.clone(),
        collector_config.refresh_interval,
    );
    let container_refresh_handle = containers::spawn_container_refresh_task(
        client.clone(),
        container_cache.clone(),
        collector_config.refresh_interval,
    );
    let ai_usage_refresh_handle = ai_usage::spawn_ai_usage_refresh_task(
        client,
        ai_usage_cache.clone(),
        collector_config.refresh_interval,
    );

    let serve_result = axum::serve(
        listener,
        app_with_all_domain_caches_tasks_jobs_and_static_assets(
            cache,
            project_cache,
            agent_cache,
            openspec_cache,
            system_cache,
            container_cache,
            ai_usage_cache,
            task_service,
            jobs_service,
            static_dir,
        ),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    refresh_handle.abort();
    let _ = refresh_handle.await;
    project_refresh_handle.abort();
    let _ = project_refresh_handle.await;
    agent_refresh_handle.abort();
    let _ = agent_refresh_handle.await;
    openspec_refresh_handle.abort();
    let _ = openspec_refresh_handle.await;
    system_refresh_handle.abort();
    let _ = system_refresh_handle.await;
    container_refresh_handle.abort();
    let _ = container_refresh_handle.await;
    ai_usage_refresh_handle.abort();
    let _ = ai_usage_refresh_handle.await;
    tracing::info!("collector refresh tasks stopped");

    serve_result.map_err(|error| format!("server error: {error}"))?;

    tracing::info!("Moto Dev Center API stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use moto_dev_center_core::{
        AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
        AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch,
        CollectionEnvironment, DiscoveredProject, HostSnapshot, OpenSpecArtifactAvailability,
        OpenSpecChange, OpenSpecChangeState, OpenSpecSnapshot, OpenSpecWorkspaceAssociation,
        OpenSpecWorkspaceKind, ProjectDiscoverySnapshot, RemoteInfo, RemoteProvider,
        SnapshotFreshness, WorkingTreeStatus,
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use super::{
        AgentCache, CollectorCache, OpenSpecCache, ProjectCache, app, app_with_all_caches,
        app_with_caches, app_with_collector, app_with_complete_caches,
    };

    async fn get_json_from(router: axum::Router, uri: &str) -> (StatusCode, Value) {
        let response = router
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("request is valid"),
            )
            .await
            .expect("router responds");
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body is readable");
        let json: Value = serde_json::from_slice(&body).expect("body is JSON");
        (status, json)
    }

    async fn get_json(uri: &str) -> (StatusCode, Value) {
        get_json_from(app(), uri).await
    }

    fn sample_snapshot() -> HostSnapshot {
        HostSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            hostname: "dev-container".to_owned(),
            os_name: "Test Linux".to_owned(),
            os_version: Some("1".to_owned()),
            uptime_seconds: 321,
        }
    }

    #[tokio::test]
    async fn health_returns_ok() {
        let (status, body) = get_json("/api/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["service"], "moto-dev-center");
    }

    #[tokio::test]
    async fn version_returns_name_and_version() {
        let (status, body) = get_json("/api/version").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["name"], "moto-dev-center");
        assert!(
            body["version"]
                .as_str()
                .is_some_and(|version| !version.is_empty()),
            "version should be a non-empty string"
        );
    }

    #[tokio::test]
    async fn collector_status_unavailable_without_snapshot() {
        let (status, body) = get_json("/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["freshness"], "unavailable");
        assert!(body["snapshot"].is_null());
        assert!(body["snapshot_age_seconds"].is_null());
    }

    #[tokio::test]
    async fn collector_status_reports_connected_fresh_snapshot() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        cache
            .record_success_at(sample_snapshot(), SystemTime::now())
            .await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], true);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
        assert_eq!(body["snapshot"]["environment"], "container");
        assert_eq!(body["snapshot"]["uptime_seconds"], 321);
        assert!(body["snapshot_age_seconds"].is_u64());
    }

    #[tokio::test]
    async fn collector_status_reports_disconnected_with_last_error() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        cache.record_success_at(sample_snapshot(), now).await;
        cache.record_failure_at("connection refused", now).await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["collector"]["last_error"], "connection refused");
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
    }

    #[tokio::test]
    async fn collector_status_reports_stale_snapshot() {
        let cache = CollectorCache::new(Duration::from_secs(1));
        let old = SystemTime::now() - Duration::from_secs(10);
        cache.record_success_at(sample_snapshot(), old).await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["freshness"], "stale");
        assert!(
            body["snapshot_age_seconds"]
                .as_u64()
                .is_some_and(|age| age >= 10)
        );
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
    }

    #[tokio::test]
    async fn collector_status_freshness_enum_matches_contract() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        cache.record_success_at(sample_snapshot(), now).await;
        let status = cache.status_at(now).await;
        assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    }

    fn sample_projects() -> ProjectDiscoverySnapshot {
        ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            projects: vec![DiscoveredProject {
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
                remote: RemoteInfo {
                    provider: RemoteProvider::Github,
                    sanitized_url: Some("github.com/example/demo".to_owned()),
                },
                worktrees: Vec::new(),
            }],
            truncated: false,
        }
    }

    #[tokio::test]
    async fn projects_unavailable_without_snapshot() {
        let (status, body) = get_json("/api/projects").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["freshness"], "unavailable");
        assert!(body["snapshot"].is_null());
        assert!(body["snapshot_age_seconds"].is_null());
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
                session_id: "session-demo".to_owned(),
                reported_state: AgentState::Unknown,
                state: AgentState::Unknown,
                status_updated_at_unix_ms: 1_700_000_000_000,
                heartbeat_unix_ms: 1_700_000_000_000,
                workspace: AgentWorkspaceAssociation {
                    workspace_path: "/tmp/demo".to_owned(),
                    match_kind: AgentWorkspaceMatch::Project,
                    project_name: Some("demo".to_owned()),
                    project_path: Some("/tmp/demo".to_owned()),
                    worktree_path: None,
                    branch: Some("main".to_owned()),
                },
            }],
            truncated: false,
        }
    }

    #[tokio::test]
    async fn agents_report_unavailable_fresh_stale_disconnected_and_preserve_unknown() {
        let (status, body) = get_json("/api/agents").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["freshness"], "unavailable");
        assert!(body["snapshot"].is_null());
        assert!(body["snapshot_age_seconds"].is_null());

        let collector_cache = CollectorCache::new(Duration::from_secs(30));
        let project_cache = ProjectCache::new(Duration::from_secs(30));
        let agent_cache = AgentCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        agent_cache.record_success_at(sample_agents(), now).await;

        let (status, body) = get_json_from(
            app_with_all_caches(
                collector_cache.clone(),
                project_cache.clone(),
                agent_cache.clone(),
            ),
            "/api/agents",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], true);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["environment"], "container");
        assert_eq!(body["snapshot"]["agents"][0]["state"], "unknown");
        assert_eq!(body["snapshot"]["integrations"][1]["status"], "unsupported");
        assert!(body["snapshot_age_seconds"].is_u64());

        agent_cache
            .record_failure_at("collector disconnected", now)
            .await;
        let (status, body) = get_json_from(
            app_with_all_caches(collector_cache.clone(), project_cache.clone(), agent_cache),
            "/api/agents",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["collector"]["last_error"], "collector disconnected");
        assert_eq!(body["snapshot"]["agents"][0]["session_id"], "session-demo");
        assert_eq!(body["snapshot"]["agents"][0]["state"], "unknown");
        assert_eq!(body["freshness"], "fresh");

        let old_cache = AgentCache::new(Duration::from_secs(1));
        let old = SystemTime::now() - Duration::from_secs(10);
        old_cache.record_success_at(sample_agents(), old).await;
        let (status, body) = get_json_from(
            app_with_all_caches(collector_cache, project_cache, old_cache),
            "/api/agents",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["freshness"], "stale");
        assert!(
            body["snapshot_age_seconds"]
                .as_u64()
                .is_some_and(|age| age >= 10)
        );
        assert_eq!(body["snapshot"]["agents"][0]["state"], "unknown");
    }

    fn sample_openspec() -> OpenSpecSnapshot {
        OpenSpecSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            changes: vec![OpenSpecChange {
                name: "add-demo".to_owned(),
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
                    project_name: "demo".to_owned(),
                    project_path: "/tmp/demo".to_owned(),
                    workspace_path: "/tmp/demo-worktree".to_owned(),
                    workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                    branch: Some("feature".to_owned()),
                    detached_head: false,
                },
            }],
            truncated: false,
        }
    }

    #[tokio::test]
    async fn openspec_reports_unavailable_fresh_stale_disconnected_and_excludes_content() {
        let (status, body) = get_json("/api/openspec").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["freshness"], "unavailable");
        assert!(body["snapshot"].is_null());
        assert!(body["snapshot_age_seconds"].is_null());

        let collector_cache = CollectorCache::new(Duration::from_secs(30));
        let project_cache = ProjectCache::new(Duration::from_secs(30));
        let agent_cache = AgentCache::new(Duration::from_secs(30));
        let openspec_cache = OpenSpecCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        openspec_cache
            .record_success_at(sample_openspec(), now)
            .await;

        let router = app_with_complete_caches(
            collector_cache.clone(),
            project_cache.clone(),
            agent_cache.clone(),
            openspec_cache.clone(),
        );
        let (status, body) = get_json_from(router.clone(), "/api/openspec").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], true);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["environment"], "container");
        assert_eq!(body["snapshot"]["changes"][0]["name"], "add-demo");
        assert_eq!(body["snapshot"]["changes"][0]["state"], "implementation");
        assert_eq!(body["snapshot"]["changes"][0]["progress_percent"], 50);
        assert_eq!(
            body["snapshot"]["changes"][0]["workspace"]["workspace_kind"],
            "linked_worktree"
        );
        assert!(body["snapshot_age_seconds"].is_u64());
        let change_object = body["snapshot"]["changes"][0]
            .as_object()
            .expect("change is object");
        assert!(!change_object.contains_key("description"));
        assert!(!change_object.contains_key("task_descriptions"));
        assert!(!change_object.contains_key("specification"));

        let (health_code, health) = get_json_from(router.clone(), "/api/health").await;
        assert_eq!(health_code, StatusCode::OK);
        assert_eq!(health["status"], "ok");
        let (projects_code, projects_body) = get_json_from(router.clone(), "/api/projects").await;
        assert_eq!(projects_code, StatusCode::OK);
        assert_eq!(projects_body["freshness"], "unavailable");
        let (agents_code, agents_body) = get_json_from(router.clone(), "/api/agents").await;
        assert_eq!(agents_code, StatusCode::OK);
        assert_eq!(agents_body["freshness"], "unavailable");

        openspec_cache
            .record_failure_at("collector disconnected", now)
            .await;
        let (status, body) = get_json_from(router, "/api/openspec").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["collector"]["last_error"], "collector disconnected");
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["changes"][0]["name"], "add-demo");

        let old_cache = OpenSpecCache::new(Duration::from_secs(1));
        let old = SystemTime::now() - Duration::from_secs(10);
        old_cache.record_success_at(sample_openspec(), old).await;
        let (status, body) = get_json_from(
            app_with_complete_caches(collector_cache, project_cache, agent_cache, old_cache),
            "/api/openspec",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["freshness"], "stale");
        assert!(
            body["snapshot_age_seconds"]
                .as_u64()
                .is_some_and(|age| age >= 10)
        );
    }

    #[tokio::test]
    async fn projects_report_fresh_stale_disconnected_and_provenance() {
        let collector_cache = CollectorCache::new(Duration::from_secs(30));
        let project_cache = ProjectCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        project_cache
            .record_success_at(sample_projects(), now)
            .await;

        let (status, body) = get_json_from(
            app_with_caches(collector_cache.clone(), project_cache.clone()),
            "/api/projects",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], true);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["environment"], "container");
        assert_eq!(body["snapshot"]["projects"][0]["name"], "demo");
        assert_eq!(
            body["snapshot"]["projects"][0]["remote"]["sanitized_url"],
            "github.com/example/demo"
        );
        assert!(body["snapshot_age_seconds"].is_u64());

        project_cache
            .record_failure_at("collector disconnected", now)
            .await;
        let (status, body) = get_json_from(
            app_with_caches(collector_cache.clone(), project_cache.clone()),
            "/api/projects",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["collector"]["last_error"], "collector disconnected");
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["projects"][0]["name"], "demo");

        let old_cache = ProjectCache::new(Duration::from_secs(1));
        let old = SystemTime::now() - Duration::from_secs(10);
        old_cache.record_success_at(sample_projects(), old).await;
        let (status, body) =
            get_json_from(app_with_caches(collector_cache, old_cache), "/api/projects").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["freshness"], "stale");
        assert!(
            body["snapshot_age_seconds"]
                .as_u64()
                .is_some_and(|age| age >= 10)
        );
    }
}

#[cfg(test)]
mod workspace_endpoint_tests {
    use super::*;
    use crate::collector::CollectorCache;
    use crate::projects::ProjectCache;
    use axum::body::to_bytes;
    use axum::http::Request;
    use moto_dev_center_core::{
        CollectionEnvironment, ProjectDiscoverySnapshot, ProjectsStatusResponse, SnapshotFreshness,
        WorkspaceDomainName, WorkspaceDomainState, WorkspaceDomainStatus, WorkspaceMetadataSource,
        WorkspaceMetadataStatus,
    };
    use std::time::{Duration, SystemTime};
    use tower::ServiceExt;

    fn status(freshness: SnapshotFreshness) -> WorkspaceMetadataStatus {
        WorkspaceMetadataStatus {
            source: WorkspaceMetadataSource::Bridge,
            freshness,
            published_at_unix_ms: Some(1_000),
            snapshot_age_seconds: Some(90),
            sequence: Some(1),
            publisher_version: Some("0.1.0".to_owned()),
            partial: false,
            truncated: false,
            error: (freshness == SnapshotFreshness::Unavailable)
                .then(|| "publisher unavailable".to_owned()),
            domains: vec![WorkspaceDomainState {
                domain: WorkspaceDomainName::Projects,
                status: if freshness == SnapshotFreshness::Unavailable {
                    WorkspaceDomainStatus::Unavailable
                } else {
                    WorkspaceDomainStatus::Available
                },
                truncated: false,
                error: None,
            }],
        }
    }

    fn snapshot() -> ProjectDiscoverySnapshot {
        ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1_000,
            environment: CollectionEnvironment::Host,
            projects: Vec::new(),
            truncated: false,
        }
    }

    async fn get_json(
        router: axum::Router,
        uri: &str,
    ) -> (axum::http::StatusCode, serde_json::Value) {
        let response = router
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn projects_endpoint_preserves_additive_status_and_no_false_zero() {
        let now = SystemTime::now();
        let cache = ProjectCache::new(Duration::from_secs(30));
        cache
            .record_success_with_status_at(snapshot(), Some(status(SnapshotFreshness::Stale)), now)
            .await;
        let router = app_with_caches(CollectorCache::new(Duration::from_secs(30)), cache.clone());
        let (code, body) = get_json(router, "/api/projects").await;
        assert_eq!(code, axum::http::StatusCode::OK);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["projects"], serde_json::json!([]));
        assert_eq!(body["workspace_metadata"]["source"], "bridge");
        assert_eq!(body["workspace_metadata"]["freshness"], "stale");
        let parsed: ProjectsStatusResponse = serde_json::from_value(body).unwrap();
        assert_eq!(
            parsed.workspace_metadata.unwrap().freshness,
            SnapshotFreshness::Stale
        );

        cache
            .record_metadata_unavailable_at(
                status(SnapshotFreshness::Unavailable),
                now + Duration::from_secs(1),
            )
            .await;
        let router = app_with_caches(CollectorCache::new(Duration::from_secs(30)), cache.clone());
        let (_, body) = get_json(router, "/api/projects").await;
        assert_eq!(body["workspace_metadata"]["freshness"], "unavailable");
        assert_eq!(body["workspace_metadata"]["error"], "publisher unavailable");
        assert!(body["snapshot"].is_object());
    }
}

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use moto_dev_center_api::agents::{AgentCache, refresh_agents_once, spawn_agent_refresh_task};
use moto_dev_center_api::collector::{
    CollectorCache, CollectorClient, CollectorClientError, refresh_once, spawn_refresh_task,
};
use moto_dev_center_api::containers::{
    ContainerCache, refresh_containers_once, spawn_container_refresh_task,
};
use moto_dev_center_api::openspec::{
    OpenSpecCache, refresh_openspec_once, spawn_openspec_refresh_task,
};
use moto_dev_center_api::projects::{
    ProjectCache, refresh_projects_once, spawn_project_refresh_task,
};
use moto_dev_center_api::system::{SystemCache, refresh_system_once, spawn_system_refresh_task};
use moto_dev_center_api::{
    CollectorConfig, app, app_with_all_caches, app_with_caches, app_with_collector,
    app_with_complete_caches, app_with_infrastructure_caches, app_with_system_cache,
};
use moto_dev_center_core::{
    AgentIntegration, AgentIntegrationKind, AgentIntegrationStatus, AgentMonitoringSnapshot,
    AgentRecord, AgentState, AgentWorkspaceAssociation, AgentWorkspaceMatch, CollectionEnvironment,
    ContainerHealth, ContainerPort, ContainerRecord, ContainerSnapshot, ContainerState,
    ContainerStatistics, CpuMetrics, DiscoveredProject, DiskUsage, DockerAvailability,
    DockerMetadataSource, DockerMetadataStatus, DockerStatus, HostSnapshot, LoadAverages,
    MAX_RESPONSE_BYTES, MemoryUsage, MetricStatus, MetricValue, MountMetrics,
    OpenSpecArtifactAvailability, OpenSpecChange, OpenSpecChangeState, OpenSpecSnapshot,
    OpenSpecWorkspaceAssociation, OpenSpecWorkspaceKind, PortProtocol, ProjectDiscoverySnapshot,
    ProjectWorktree, ProtocolErrorCode, ProtocolMethod, ProtocolRequest, ProtocolResponse,
    ProtocolResult, RemoteInfo, RemoteProvider, SharedServiceKind, SnapshotFreshness, SwapUsage,
    SystemSnapshot, WorkingTreeStatus,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};
use tower::ServiceExt;

static NEXT_SOCKET: AtomicU64 = AtomicU64::new(0);

struct TempSocket {
    path: PathBuf,
}

impl TempSocket {
    fn new(label: &str) -> Self {
        let id = NEXT_SOCKET.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-api-it-{}-{}-{}.sock",
            std::process::id(),
            id,
            label
        ));
        let _ = std::fs::remove_file(&path);
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSocket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Clone)]
enum FakeBehavior {
    Success(HostSnapshot),
    Containers(ContainerSnapshot),
    ContainersWithMetadata(ContainerSnapshot, DockerMetadataStatus),
    InfrastructureUnsupported(HostSnapshot),
    LegacyCollector(HostSnapshot),
    Malformed,
    Oversized,
    UnsupportedVersion(u32),
    ProtocolError(ProtocolErrorCode, &'static str),
    Silent(Duration),
}

struct FakeServer {
    socket: TempSocket,
    shutdown: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl FakeServer {
    async fn start(label: &str, behavior: FakeBehavior) -> Self {
        let socket = TempSocket::new(label);
        let listener = UnixListener::bind(socket.path()).expect("fake collector binds");
        let (shutdown, mut receiver) = oneshot::channel::<()>();

        let handle = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            loop {
                tokio::select! {
                    _ = &mut receiver => break,
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _peer)) => {
                                let behavior = behavior.clone();
                                tasks.spawn(async move {
                                    handle_fake_connection(stream, behavior).await;
                                });
                            }
                            Err(_) => break,
                        }
                    }
                    Some(joined) = tasks.join_next(), if !tasks.is_empty() => {
                        let _ = joined;
                    }
                }
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        });

        Self {
            socket,
            shutdown: Some(shutdown),
            handle,
        }
    }

    fn path(&self) -> &Path {
        self.socket.path()
    }

    async fn stop(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        timeout(Duration::from_secs(2), self.handle)
            .await
            .expect("fake collector shutdown timed out")
            .expect("fake collector task joined");
    }
}

async fn handle_fake_connection(mut stream: UnixStream, behavior: FakeBehavior) {
    let request_line = {
        let mut reader = BufReader::new(&mut stream);
        let mut line = String::new();
        match timeout(Duration::from_secs(1), reader.read_line(&mut line)).await {
            Ok(Ok(_)) => line,
            _ => return,
        }
    };
    let parsed = serde_json::from_str::<ProtocolRequest>(&request_line).ok();
    let request_id = parsed.as_ref().map(|request| request.request_id.clone());
    let method = parsed.as_ref().map(|request| request.method);

    match behavior {
        FakeBehavior::Success(snapshot) => {
            let response = match method {
                Some(ProtocolMethod::GetProjects) => {
                    ProtocolResponse::ok_projects(request_id.unwrap_or_default(), sample_projects())
                }
                Some(ProtocolMethod::GetAgents) => {
                    ProtocolResponse::ok_agents(request_id.unwrap_or_default(), sample_agents())
                }
                Some(ProtocolMethod::GetOpenspec) => {
                    ProtocolResponse::ok_openspec(request_id.unwrap_or_default(), sample_openspec())
                }
                Some(ProtocolMethod::GetSystem) => {
                    ProtocolResponse::ok_system(request_id.unwrap_or_default(), sample_system())
                }
                Some(ProtocolMethod::GetContainers) => ProtocolResponse::ok_containers(
                    request_id.unwrap_or_default(),
                    sample_containers(),
                ),
                _ => ProtocolResponse::ok(request_id.unwrap_or_default(), snapshot),
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::Containers(containers) => {
            let response = match method {
                Some(ProtocolMethod::GetContainers) => {
                    ProtocolResponse::ok_containers(request_id.unwrap_or_default(), containers)
                }
                Some(ProtocolMethod::GetSystem) => {
                    ProtocolResponse::ok_system(request_id.unwrap_or_default(), sample_system())
                }
                _ => ProtocolResponse::ok(request_id.unwrap_or_default(), sample_snapshot()),
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::ContainersWithMetadata(containers, metadata) => {
            let response = match method {
                Some(ProtocolMethod::GetContainers) => {
                    ProtocolResponse::ok_containers_with_metadata(
                        request_id.unwrap_or_default(),
                        containers,
                        Some(metadata),
                    )
                }
                Some(ProtocolMethod::GetSystem) => {
                    ProtocolResponse::ok_system(request_id.unwrap_or_default(), sample_system())
                }
                _ => ProtocolResponse::ok(request_id.unwrap_or_default(), sample_snapshot()),
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::InfrastructureUnsupported(snapshot) => {
            let response = match method {
                Some(ProtocolMethod::GetSystem) | Some(ProtocolMethod::GetContainers) => {
                    ProtocolResponse::error(
                        request_id,
                        ProtocolErrorCode::UnsupportedMethod,
                        "infrastructure methods are unavailable",
                    )
                }
                Some(ProtocolMethod::GetProjects) => {
                    ProtocolResponse::ok_projects(request_id.unwrap_or_default(), sample_projects())
                }
                Some(ProtocolMethod::GetAgents) => {
                    ProtocolResponse::ok_agents(request_id.unwrap_or_default(), sample_agents())
                }
                Some(ProtocolMethod::GetOpenspec) => {
                    ProtocolResponse::ok_openspec(request_id.unwrap_or_default(), sample_openspec())
                }
                _ => ProtocolResponse::ok(request_id.unwrap_or_default(), snapshot),
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::LegacyCollector(snapshot) => {
            let response = match method {
                Some(ProtocolMethod::GetProjects) => ProtocolResponse::error(
                    request_id,
                    ProtocolErrorCode::UnsupportedMethod,
                    "unsupported method \"get_projects\"",
                ),
                Some(ProtocolMethod::GetAgents) => ProtocolResponse::error(
                    request_id,
                    ProtocolErrorCode::UnsupportedMethod,
                    "unsupported method \"get_agents\"",
                ),
                Some(ProtocolMethod::GetOpenspec) => ProtocolResponse::error(
                    request_id,
                    ProtocolErrorCode::UnsupportedMethod,
                    "unsupported method \"get_openspec\"",
                ),
                Some(ProtocolMethod::GetSystem) => ProtocolResponse::error(
                    request_id,
                    ProtocolErrorCode::UnsupportedMethod,
                    "unsupported method \"get_system\"",
                ),
                Some(ProtocolMethod::GetContainers) => ProtocolResponse::error(
                    request_id,
                    ProtocolErrorCode::UnsupportedMethod,
                    "unsupported method \"get_containers\"",
                ),
                _ => ProtocolResponse::ok(request_id.unwrap_or_default(), snapshot),
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::Malformed => {
            let _ = stream.write_all(b"this is not json\n").await;
            let _ = stream.flush().await;
        }
        FakeBehavior::Oversized => {
            let payload = vec![b'a'; MAX_RESPONSE_BYTES + 64];
            let _ = stream.write_all(&payload).await;
            let _ = stream.write_all(b"\n").await;
            let _ = stream.flush().await;
        }
        FakeBehavior::UnsupportedVersion(version) => {
            let response = ProtocolResponse {
                protocol_version: version,
                request_id,
                result: ProtocolResult::Ok {
                    snapshot: Some(Box::new(sample_snapshot())),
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
            };
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::ProtocolError(code, message) => {
            let response = ProtocolResponse::error(request_id, code, message);
            write_protocol_response(&mut stream, &response).await;
        }
        FakeBehavior::Silent(duration) => {
            sleep(duration).await;
        }
    }
}

async fn write_protocol_response(stream: &mut UnixStream, response: &ProtocolResponse) {
    let bytes = serde_json::to_vec(response).expect("response serializes");
    let _ = stream.write_all(&bytes).await;
    let _ = stream.write_all(b"\n").await;
    let _ = stream.flush().await;
}

fn sample_snapshot() -> HostSnapshot {
    HostSnapshot {
        collected_at_unix_ms: 1_700_000_000_000,
        environment: CollectionEnvironment::Container,
        hostname: "container-test-host".to_owned(),
        os_name: "Test Linux".to_owned(),
        os_version: Some("1".to_owned()),
        uptime_seconds: 42,
    }
}

fn sample_system() -> SystemSnapshot {
    SystemSnapshot {
        host: sample_snapshot(),
        sample_started_at_unix_ms: 1_699_999_999_900,
        sample_completed_at_unix_ms: 1_700_000_000_000,
        cpu: CpuMetrics {
            model: Some("Fixture CPU".to_owned()),
            logical_cores: MetricValue::available(4),
            usage_percent: MetricValue::available(25.0),
            load_averages: MetricValue::available(LoadAverages {
                one: 0.25,
                five: 0.5,
                fifteen: 0.75,
            }),
        },
        memory: MetricValue::available(MemoryUsage {
            total_bytes: 4_000,
            available_bytes: 1_000,
            used_bytes: 3_000,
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
            "no supported sensor",
        ),
        mounts: vec![MountMetrics {
            path: "/".to_owned(),
            usage: MetricValue::available(DiskUsage {
                total_bytes: 10_000,
                available_bytes: 2_500,
                used_bytes: 7_500,
                used_percent: 75.0,
            }),
        }],
        truncated: false,
    }
}

fn sample_containers() -> ContainerSnapshot {
    sample_containers_with_status(DockerStatus::Disabled)
}

fn sample_containers_with_status(status: DockerStatus) -> ContainerSnapshot {
    ContainerSnapshot {
        collected_at_unix_ms: 1_700_000_000_000,
        environment: CollectionEnvironment::Host,
        docker: DockerAvailability {
            status,
            reason: Some("fixture Docker state".to_owned()),
        },
        containers: Vec::new(),
        running_count: None,
        stopped_count: None,
        truncated: false,
    }
}

fn sample_populated_containers() -> ContainerSnapshot {
    ContainerSnapshot {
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
                sampled_at_unix_ms: Some(1_700_000_000_000),
                cpu_percent: MetricValue::available(125.0),
                memory_used_bytes: MetricValue::available(750),
                memory_limit_bytes: MetricValue::available(2_000),
                memory_usage_percent: MetricValue::available(37.5),
            },
        }],
        running_count: Some(1),
        stopped_count: Some(0),
        ..sample_containers_with_status(DockerStatus::Available)
    }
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
                clean: false,
                staged: 0,
                unstaged: 1,
                untracked: 0,
                conflicted: 0,
                has_conflicts: false,
            },
            remote: RemoteInfo {
                provider: RemoteProvider::Github,
                sanitized_url: Some("github.com/example/demo".to_owned()),
            },
            worktrees: vec![ProjectWorktree {
                path: "/tmp/demo-worktree".to_owned(),
                branch: Some("feature".to_owned()),
                detached_head: false,
                head_commit: Some("abcdef0123456789abcdef0123456789abcdef01".to_owned()),
                working_tree: WorkingTreeStatus {
                    clean: true,
                    staged: 0,
                    unstaged: 0,
                    untracked: 0,
                    conflicted: 0,
                    has_conflicts: false,
                },
                lifecycle: None,
            }],
        }],
        truncated: false,
    }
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
                specs: true,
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
            reported_state: AgentState::Idle,
            state: AgentState::Idle,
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

async fn get_json_from(router: axum::Router, uri: &str) -> (StatusCode, Value) {
    get_json(router, uri).await
}

fn infrastructure_router(system: SystemCache, containers: ContainerCache) -> axum::Router {
    app_with_infrastructure_caches(
        CollectorCache::new(Duration::from_secs(30)),
        ProjectCache::new(Duration::from_secs(30)),
        AgentCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
        system,
        containers,
    )
}

async fn get_json(router: axum::Router, uri: &str) -> (StatusCode, Value) {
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

#[tokio::test]
async fn client_handles_success_timeout_and_invalid_protocol_responses() {
    let success = FakeServer::start("success", FakeBehavior::Success(sample_snapshot())).await;
    let client = CollectorClient::new(success.path(), Duration::from_millis(300));
    let snapshot = client.fetch_snapshot().await.expect("successful fetch");
    assert_eq!(snapshot.hostname, "container-test-host");
    assert_eq!(snapshot.environment, CollectionEnvironment::Container);
    success.stop().await;

    let timeout_server =
        FakeServer::start("timeout", FakeBehavior::Silent(Duration::from_millis(500))).await;
    let timeout_client = CollectorClient::new(timeout_server.path(), Duration::from_millis(50));
    let error = timeout_client
        .fetch_snapshot()
        .await
        .expect_err("request times out");
    assert!(matches!(error, CollectorClientError::Timeout));
    timeout_server.stop().await;

    let malformed = FakeServer::start("malformed", FakeBehavior::Malformed).await;
    let malformed_client = CollectorClient::new(malformed.path(), Duration::from_millis(300));
    let error = malformed_client
        .fetch_snapshot()
        .await
        .expect_err("malformed response rejected");
    assert!(matches!(error, CollectorClientError::InvalidResponse(_)));
    malformed.stop().await;

    let oversized = FakeServer::start("oversized", FakeBehavior::Oversized).await;
    let oversized_client = CollectorClient::new(oversized.path(), Duration::from_millis(300));
    let error = oversized_client
        .fetch_snapshot()
        .await
        .expect_err("oversized response rejected");
    assert!(matches!(error, CollectorClientError::ResponseTooLarge));
    oversized.stop().await;

    let unsupported = FakeServer::start("version", FakeBehavior::UnsupportedVersion(9)).await;
    let version_client = CollectorClient::new(unsupported.path(), Duration::from_millis(300));
    let error = version_client
        .fetch_snapshot()
        .await
        .expect_err("unsupported version rejected");
    assert!(matches!(
        error,
        CollectorClientError::UnsupportedProtocolVersion(9)
    ));
    unsupported.stop().await;

    let protocol_error = FakeServer::start(
        "protocol-error",
        FakeBehavior::ProtocolError(ProtocolErrorCode::CollectionFailed, "missing host file"),
    )
    .await;
    let protocol_client = CollectorClient::new(protocol_error.path(), Duration::from_millis(300));
    let error = protocol_client
        .fetch_snapshot()
        .await
        .expect_err("protocol error surfaced");
    assert!(matches!(
        error,
        CollectorClientError::Protocol {
            code: ProtocolErrorCode::CollectionFailed,
            ..
        }
    ));
    protocol_error.stop().await;
}

#[tokio::test]
async fn refresh_flow_reports_connected_then_disconnected_and_keeps_api_available() {
    let server = FakeServer::start("refresh-flow", FakeBehavior::Success(sample_snapshot())).await;
    let cache = CollectorCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));

    refresh_once(&client, &cache).await;
    let status = cache.status().await;
    assert!(status.collector.connected);
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert_eq!(
        status.snapshot.as_ref().map(|s| s.hostname.as_str()),
        Some("container-test-host")
    );
    assert_eq!(status.collector.last_error, None);

    let router = app_with_collector(cache.clone());
    let (code, body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["hostname"], "container-test-host");
    assert_eq!(body["snapshot"]["environment"], "container");
    let (health_code, health) = get_json(router.clone(), "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);
    assert_eq!(health["status"], "ok");
    let (version_code, version) = get_json(router, "/api/version").await;
    assert_eq!(version_code, StatusCode::OK);
    assert_eq!(version["name"], "moto-dev-center");

    server.stop().await;
    refresh_once(&client, &cache).await;
    let status = cache.status().await;
    assert!(!status.collector.connected);
    assert!(status.collector.last_error.is_some());
    assert_eq!(
        status.snapshot.as_ref().map(|s| s.hostname.as_str()),
        Some("container-test-host")
    );
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);

    let router = app_with_collector(cache.clone());
    let (code, body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], false);
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["hostname"], "container-test-host");
    let (health_code, _) = get_json(router.clone(), "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);
    let (version_code, _) = get_json(router, "/api/version").await;
    assert_eq!(version_code, StatusCode::OK);

    let stale = cache
        .status_at(SystemTime::now() + Duration::from_secs(31))
        .await;
    assert_eq!(stale.freshness, SnapshotFreshness::Stale);
    assert!(stale.snapshot.is_some());
}

#[tokio::test]
async fn refresh_task_handles_missing_collector_without_stopping_api() {
    let socket = TempSocket::new("absent");
    let cache = CollectorCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(socket.path(), Duration::from_millis(100));
    let handle = spawn_refresh_task(client, cache.clone(), Duration::from_millis(20));

    let mut connected_once = false;
    for _ in 0..50 {
        let status = cache.status().await;
        if status.collector.last_attempt_unix_ms.is_some() {
            connected_once = true;
            assert!(!status.collector.connected);
            assert!(status.collector.last_error.is_some());
            assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
            assert_eq!(status.snapshot, None);
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(connected_once, "refresh task records failed attempt");

    let router = app_with_collector(cache);
    let (status_code, body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(status_code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], false);
    assert_eq!(body["freshness"], "unavailable");
    assert!(body["snapshot"].is_null());
    assert!(body["snapshot_age_seconds"].is_null());
    let (health_code, _) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);

    handle.abort();
    let _ = handle.await;
}

#[tokio::test]
async fn background_refresh_task_connects_and_stops_on_abort() {
    let server = FakeServer::start("background", FakeBehavior::Success(sample_snapshot())).await;
    let cache = CollectorCache::new(Duration::from_secs(30));
    let config = CollectorConfig::from_values(
        Some(server.path().to_str().expect("utf-8 path")),
        Some("1"),
        Some("30"),
        Some("250"),
    )
    .expect("config valid");
    let client = CollectorClient::new(&config.socket_path, config.request_timeout);
    let handle = spawn_refresh_task(client, cache.clone(), Duration::from_millis(20));

    let mut connected = false;
    for _ in 0..100 {
        if cache.status().await.collector.connected {
            connected = true;
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(connected, "background refresh connects to collector");

    handle.abort();
    let _ = handle.await;
    server.stop().await;
}

#[tokio::test]
async fn all_refresh_domains_start_independently_and_stop_on_shutdown() {
    let server = FakeServer::start(
        "all-refresh-domains",
        FakeBehavior::InfrastructureUnsupported(sample_snapshot()),
    )
    .await;
    let client = CollectorClient::new(server.path(), Duration::from_millis(100));
    let collector = CollectorCache::new(Duration::from_secs(30));
    let projects = ProjectCache::new(Duration::from_secs(30));
    let agents = AgentCache::new(Duration::from_secs(30));
    let openspec = OpenSpecCache::new(Duration::from_secs(30));
    let system = SystemCache::new(Duration::from_secs(30));
    let containers = ContainerCache::new(Duration::from_secs(30));
    let interval = Duration::from_millis(10);
    let handles = vec![
        spawn_refresh_task(client.clone(), collector.clone(), interval),
        spawn_project_refresh_task(client.clone(), projects.clone(), interval),
        spawn_agent_refresh_task(client.clone(), agents.clone(), interval),
        spawn_openspec_refresh_task(client.clone(), openspec.clone(), interval),
        spawn_system_refresh_task(client.clone(), system.clone(), interval),
        spawn_container_refresh_task(client, containers.clone(), interval),
    ];

    let mut ready = false;
    for _ in 0..100 {
        if collector.status().await.collector.connected
            && projects.status().await.collector.connected
            && agents.status().await.collector.connected
            && openspec.status().await.collector.connected
            && system.status().await.collector.last_error.is_some()
            && containers.status().await.collector.last_error.is_some()
        {
            ready = true;
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(ready, "all refresh domains attempted independently");
    assert!(!system.status().await.collector.connected);
    assert!(!containers.status().await.collector.connected);

    let router =
        app_with_infrastructure_caches(collector, projects, agents, openspec, system, containers);
    for uri in ["/api/projects", "/api/agents", "/api/openspec"] {
        let (status, body) = get_json(router.clone(), uri).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body["collector"]["connected"].as_bool().unwrap());
        assert!(body["snapshot"].is_object());
    }
    for uri in ["/api/system", "/api/containers"] {
        let (status, body) = get_json(router.clone(), uri).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!body["collector"]["connected"].as_bool().unwrap());
        assert!(body["snapshot"].is_null());
    }

    for handle in handles {
        handle.abort();
        let _ = handle.await;
    }
    server.stop().await;
}

#[tokio::test]
async fn client_fetches_infrastructure_and_surfaces_all_failure_modes() {
    let success = FakeServer::start(
        "infrastructure-client-success",
        FakeBehavior::Success(sample_snapshot()),
    )
    .await;
    let client = CollectorClient::new(success.path(), Duration::from_millis(300));
    let system = client.fetch_system().await.expect("system fetch succeeds");
    assert_eq!(system.cpu.usage_percent.value, Some(25.0));
    assert_eq!(system.host.environment, CollectionEnvironment::Container);
    let containers = client
        .fetch_containers()
        .await
        .expect("containers fetch succeeds");
    assert_eq!(containers.docker.status, DockerStatus::Disabled);
    let host = client
        .fetch_snapshot()
        .await
        .expect("legacy fetch still works");
    assert_eq!(host.hostname, "container-test-host");
    success.stop().await;

    let legacy = FakeServer::start(
        "infrastructure-client-legacy",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let client = CollectorClient::new(legacy.path(), Duration::from_millis(300));
    for error in [
        client.fetch_system().await.expect_err("system unsupported"),
        client
            .fetch_containers()
            .await
            .expect_err("containers unsupported"),
    ] {
        assert!(matches!(
            error,
            CollectorClientError::Protocol {
                code: ProtocolErrorCode::UnsupportedMethod,
                ..
            }
        ));
    }
    legacy.stop().await;

    let malformed =
        FakeServer::start("infrastructure-client-malformed", FakeBehavior::Malformed).await;
    let client = CollectorClient::new(malformed.path(), Duration::from_millis(300));
    assert!(matches!(
        client.fetch_system().await.expect_err("malformed system"),
        CollectorClientError::InvalidResponse(_)
    ));
    assert!(matches!(
        client
            .fetch_containers()
            .await
            .expect_err("malformed containers"),
        CollectorClientError::InvalidResponse(_)
    ));
    malformed.stop().await;

    let oversized =
        FakeServer::start("infrastructure-client-oversized", FakeBehavior::Oversized).await;
    let client = CollectorClient::new(oversized.path(), Duration::from_millis(300));
    assert!(matches!(
        client.fetch_system().await.expect_err("oversized system"),
        CollectorClientError::ResponseTooLarge
    ));
    assert!(matches!(
        client
            .fetch_containers()
            .await
            .expect_err("oversized containers"),
        CollectorClientError::ResponseTooLarge
    ));
    oversized.stop().await;

    let silent = FakeServer::start(
        "infrastructure-client-timeout",
        FakeBehavior::Silent(Duration::from_millis(500)),
    )
    .await;
    let client = CollectorClient::new(silent.path(), Duration::from_millis(30));
    assert!(matches!(
        client.fetch_system().await.expect_err("system timeout"),
        CollectorClientError::Timeout
    ));
    assert!(matches!(
        client
            .fetch_containers()
            .await
            .expect_err("containers timeout"),
        CollectorClientError::Timeout
    ));
    silent.stop().await;
}

#[tokio::test]
async fn system_api_reports_fresh_stale_disconnected_and_partial_metrics() {
    let (status, body) = get_json(app(), "/api/system").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["freshness"], "unavailable");
    assert!(body["snapshot"].is_null());

    let server = FakeServer::start(
        "system-api-success",
        FakeBehavior::Success(sample_snapshot()),
    )
    .await;
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));
    let system_cache = SystemCache::new(Duration::from_secs(30));
    refresh_system_once(&client, &system_cache).await;
    let router = app_with_system_cache(
        CollectorCache::new(Duration::from_secs(30)),
        ProjectCache::new(Duration::from_secs(30)),
        AgentCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
        system_cache.clone(),
    );
    let (status, body) = get_json_from(router.clone(), "/api/system").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["collector"]["connected"].as_bool().unwrap());
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["environment"], "container");
    assert_eq!(
        body["snapshot"]["sample_started_at_unix_ms"],
        1_699_999_999_900_u64
    );
    assert_eq!(body["snapshot"]["cpu"]["usage_percent"]["value"], 25.0);
    assert_eq!(
        body["snapshot"]["temperature_celsius"]["status"],
        "unsupported"
    );
    assert!(body["snapshot"]["temperature_celsius"]["value"].is_null());

    let (status, projects) = get_json_from(router.clone(), "/api/projects").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(projects["freshness"], "unavailable");
    let (status, agents) = get_json_from(router.clone(), "/api/agents").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(agents["freshness"], "unavailable");
    let (status, openspec) = get_json_from(router.clone(), "/api/openspec").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(openspec["freshness"], "unavailable");

    server.stop().await;
    refresh_system_once(&client, &system_cache).await;
    let (status, body) = get_json_from(router.clone(), "/api/system").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["collector"]["connected"].as_bool().unwrap());
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["cpu"]["usage_percent"]["value"], 25.0);

    let old_cache = SystemCache::new(Duration::from_secs(1));
    old_cache
        .record_success_at(sample_system(), SystemTime::now() - Duration::from_secs(10))
        .await;
    let stale_router = app_with_system_cache(
        CollectorCache::new(Duration::from_secs(30)),
        ProjectCache::new(Duration::from_secs(30)),
        AgentCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
        old_cache,
    );
    let (status, body) = get_json_from(stale_router, "/api/system").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["freshness"], "stale");
    assert!(
        body["snapshot_age_seconds"]
            .as_u64()
            .is_some_and(|age| age >= 10)
    );
}

#[tokio::test]
async fn system_refresh_isolates_timeout_malformed_and_unsupported_failures() {
    for (label, behavior) in [
        (
            "system-refresh-timeout",
            FakeBehavior::Silent(Duration::from_millis(500)),
        ),
        ("system-refresh-malformed", FakeBehavior::Malformed),
        (
            "system-refresh-unsupported",
            FakeBehavior::LegacyCollector(sample_snapshot()),
        ),
    ] {
        let server = FakeServer::start(label, behavior).await;
        let cache = SystemCache::new(Duration::from_secs(30));
        let client = CollectorClient::new(server.path(), Duration::from_millis(30));
        refresh_system_once(&client, &cache).await;
        let status = cache.status().await;
        assert!(!status.collector.connected);
        assert!(status.collector.last_error.is_some());
        assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
        server.stop().await;
    }
}

#[tokio::test]
async fn containers_api_distinguishes_docker_states_from_collector_failures() {
    let (status, body) = get_json(app(), "/api/containers").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["freshness"], "unavailable");
    assert!(body["snapshot"].is_null());

    for (docker_status, expected) in [
        (DockerStatus::Disabled, "disabled"),
        (DockerStatus::Unsupported, "unsupported"),
        (DockerStatus::Unavailable, "unavailable"),
    ] {
        let server = FakeServer::start(
            "containers-api-docker-state",
            FakeBehavior::Containers(sample_containers_with_status(docker_status)),
        )
        .await;
        let cache = ContainerCache::new(Duration::from_secs(30));
        let client = CollectorClient::new(server.path(), Duration::from_millis(300));
        refresh_containers_once(&client, &cache).await;
        let router = infrastructure_router(SystemCache::new(Duration::from_secs(30)), cache);
        let (status, body) = get_json_from(router, "/api/containers").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body["collector"]["connected"].as_bool().unwrap());
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["docker"]["status"], expected);
        assert_eq!(body["snapshot"]["environment"], "host");
        server.stop().await;
    }

    let server = FakeServer::start(
        "containers-api-disconnect",
        FakeBehavior::Containers(sample_populated_containers()),
    )
    .await;
    let cache = ContainerCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));
    refresh_containers_once(&client, &cache).await;
    let router = infrastructure_router(SystemCache::new(Duration::from_secs(30)), cache.clone());
    let (status, body) = get_json_from(router.clone(), "/api/containers").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["snapshot"]["docker"]["status"], "available");
    assert_eq!(body["snapshot"]["containers"][0]["state"], "running");
    assert_eq!(body["snapshot"]["containers"][0]["health"], "healthy");
    assert_eq!(
        body["snapshot"]["containers"][0]["shared_service"],
        "postgresql"
    );
    assert_eq!(
        body["snapshot"]["containers"][0]["statistics"]["cpu_percent"]["value"],
        125.0
    );
    let encoded = serde_json::to_string(&body).unwrap();
    for forbidden in [
        "environment_variables",
        "mounts",
        "logs",
        "labels",
        "secrets",
    ] {
        assert!(!encoded.contains(forbidden));
    }
    let (status, system) = get_json_from(router.clone(), "/api/system").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(system["freshness"], "unavailable");
    let (status, projects) = get_json_from(router.clone(), "/api/projects").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(projects["freshness"], "unavailable");

    server.stop().await;
    refresh_containers_once(&client, &cache).await;
    let (_, body) = get_json_from(router.clone(), "/api/containers").await;
    assert!(!body["collector"]["connected"].as_bool().unwrap());
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["containers"][0]["name"], "shared-postgres");

    let old_cache = ContainerCache::new(Duration::from_secs(1));
    old_cache
        .record_success_at(
            sample_populated_containers(),
            SystemTime::now() - Duration::from_secs(10),
        )
        .await;
    let stale_router = infrastructure_router(SystemCache::new(Duration::from_secs(30)), old_cache);
    let (_, body) = get_json_from(stale_router, "/api/containers").await;
    assert_eq!(body["freshness"], "stale");
    assert!(
        body["snapshot_age_seconds"]
            .as_u64()
            .is_some_and(|age| age >= 10)
    );
}

#[tokio::test]
async fn containers_api_preserves_bridge_metadata_stale_partial_and_minimizes_ports() {
    let mut snapshot = sample_populated_containers();
    snapshot.truncated = true;
    snapshot.running_count = Some(3);
    snapshot.stopped_count = Some(2);
    let metadata = DockerMetadataStatus {
        source: DockerMetadataSource::Bridge,
        freshness: SnapshotFreshness::Stale,
        published_at_unix_ms: Some(1_000),
        snapshot_age_seconds: Some(45),
        sequence: Some(7),
        publisher_version: Some("0.1.0".to_owned()),
        partial: true,
        truncated: true,
        error: Some("daemon partial".to_owned()),
    };
    let server = FakeServer::start(
        "containers-api-bridge-metadata",
        FakeBehavior::ContainersWithMetadata(snapshot, metadata),
    )
    .await;
    let cache = ContainerCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));
    refresh_containers_once(&client, &cache).await;
    let router = infrastructure_router(SystemCache::new(Duration::from_secs(30)), cache.clone());
    let (status, body) = get_json_from(router.clone(), "/api/containers").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["running_count"], 3);
    assert_eq!(body["snapshot"]["stopped_count"], 2);
    assert_eq!(
        body["snapshot"]["containers"][0]["ports"][0]["container_port"],
        5432
    );
    assert_eq!(
        body["snapshot"]["containers"][0]["ports"][0]["host_port"],
        15432
    );
    assert_eq!(body["docker_metadata"]["source"], "bridge");
    assert_eq!(body["docker_metadata"]["freshness"], "stale");
    assert_eq!(body["docker_metadata"]["snapshot_age_seconds"], 45);
    assert_eq!(body["docker_metadata"]["partial"], true);
    assert_eq!(body["docker_metadata"]["sequence"], 7);
    let encoded = serde_json::to_string(&body).unwrap();
    for forbidden in [
        "0.0.0.0",
        "127.0.0.1",
        "bind_address",
        "environment_variables",
        "SECRET",
    ] {
        assert!(!encoded.contains(forbidden), "leaked {forbidden}");
    }
    // Disconnect retains cached snapshot and metadata.
    server.stop().await;
    refresh_containers_once(&client, &cache).await;
    let (_, retained) = get_json_from(router, "/api/containers").await;
    assert_eq!(retained["collector"]["connected"], false);
    assert_eq!(
        retained["snapshot"]["containers"][0]["name"],
        "shared-postgres"
    );
    assert_eq!(retained["docker_metadata"]["freshness"], "stale");
}

#[tokio::test]
async fn container_refresh_isolates_timeout_malformed_and_unsupported_failures() {
    for (label, behavior) in [
        (
            "container-refresh-timeout",
            FakeBehavior::Silent(Duration::from_millis(500)),
        ),
        ("container-refresh-malformed", FakeBehavior::Malformed),
        (
            "container-refresh-unsupported",
            FakeBehavior::LegacyCollector(sample_snapshot()),
        ),
    ] {
        let server = FakeServer::start(label, behavior).await;
        let cache = ContainerCache::new(Duration::from_secs(30));
        let client = CollectorClient::new(server.path(), Duration::from_millis(30));
        refresh_containers_once(&client, &cache).await;
        let status = cache.status().await;
        assert!(!status.collector.connected);
        assert!(status.collector.last_error.is_some());
        assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
        server.stop().await;
    }
}

#[tokio::test]
async fn client_fetches_projects_and_surfaces_project_errors() {
    let success =
        FakeServer::start("projects-success", FakeBehavior::Success(sample_snapshot())).await;
    let client = CollectorClient::new(success.path(), Duration::from_millis(300));
    let projects = client
        .fetch_projects()
        .await
        .expect("project fetch succeeds");
    assert_eq!(projects.projects.len(), 1);
    assert_eq!(projects.projects[0].name, "demo");
    assert_eq!(projects.projects[0].worktrees.len(), 1);
    assert_eq!(projects.environment, CollectionEnvironment::Container);
    let snapshot = client.fetch_snapshot().await.expect("snapshot still works");
    assert_eq!(snapshot.hostname, "container-test-host");
    success.stop().await;

    let legacy = FakeServer::start(
        "projects-legacy",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let legacy_client = CollectorClient::new(legacy.path(), Duration::from_millis(300));
    let error = legacy_client
        .fetch_projects()
        .await
        .expect_err("legacy collector rejects project method");
    assert!(matches!(
        error,
        CollectorClientError::Protocol {
            code: ProtocolErrorCode::UnsupportedMethod,
            ..
        }
    ));
    let legacy_snapshot = legacy_client
        .fetch_snapshot()
        .await
        .expect("legacy snapshot still works");
    assert_eq!(legacy_snapshot.hostname, "container-test-host");
    legacy.stop().await;

    let timeout_server = FakeServer::start(
        "projects-timeout",
        FakeBehavior::Silent(Duration::from_millis(500)),
    )
    .await;
    let timeout_client = CollectorClient::new(timeout_server.path(), Duration::from_millis(50));
    assert!(matches!(
        timeout_client.fetch_projects().await.expect_err("timeout"),
        CollectorClientError::Timeout
    ));
    timeout_server.stop().await;

    let malformed = FakeServer::start("projects-malformed", FakeBehavior::Malformed).await;
    let malformed_client = CollectorClient::new(malformed.path(), Duration::from_millis(300));
    assert!(matches!(
        malformed_client
            .fetch_projects()
            .await
            .expect_err("malformed"),
        CollectorClientError::InvalidResponse(_)
    ));
    malformed.stop().await;

    let oversized = FakeServer::start("projects-oversized", FakeBehavior::Oversized).await;
    let oversized_client = CollectorClient::new(oversized.path(), Duration::from_millis(300));
    assert!(matches!(
        oversized_client
            .fetch_projects()
            .await
            .expect_err("oversized"),
        CollectorClientError::ResponseTooLarge
    ));
    oversized.stop().await;
}

#[tokio::test]
async fn project_refresh_flow_reports_states_and_retains_cache() {
    let server =
        FakeServer::start("projects-refresh", FakeBehavior::Success(sample_snapshot())).await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));

    refresh_projects_once(&client, &project_cache).await;
    let status = project_cache.status().await;
    assert!(status.collector.connected);
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.collector.last_error.is_none());
    assert_eq!(
        status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.projects.len()),
        Some(1)
    );

    let router = app_with_caches(collector_cache.clone(), project_cache.clone());
    let (code, body) = get_json(router.clone(), "/api/projects").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["environment"], "container");
    assert_eq!(body["snapshot"]["projects"][0]["name"], "demo");
    assert_eq!(
        body["snapshot"]["projects"][0]["remote"]["sanitized_url"],
        "github.com/example/demo"
    );
    let (status_code, projects_body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(status_code, StatusCode::OK);
    assert_eq!(projects_body["collector"]["connected"], false);
    assert_eq!(projects_body["freshness"], "unavailable");
    let (health_code, health) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    server.stop().await;
    refresh_projects_once(&client, &project_cache).await;
    let status = project_cache.status().await;
    assert!(!status.collector.connected);
    assert!(status.collector.last_error.is_some());
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.snapshot.is_some());

    let stale = project_cache
        .status_at(SystemTime::now() + Duration::from_secs(31))
        .await;
    assert_eq!(stale.freshness, SnapshotFreshness::Stale);
    assert!(stale.snapshot.is_some());

    let router = app_with_caches(collector_cache, project_cache);
    let (code, body) = get_json(router, "/api/projects").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], false);
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["projects"][0]["name"], "demo");
}

#[tokio::test]
async fn legacy_collector_leaves_projects_unavailable_without_breaking_host_status() {
    let legacy = FakeServer::start(
        "projects-legacy-flow",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(legacy.path(), Duration::from_millis(300));

    refresh_once(&client, &collector_cache).await;
    refresh_projects_once(&client, &project_cache).await;
    let host_status = collector_cache.status().await;
    assert!(host_status.collector.connected);
    assert_eq!(host_status.freshness, SnapshotFreshness::Fresh);
    let project_status = project_cache.status().await;
    assert!(!project_status.collector.connected);
    assert!(project_status.collector.last_error.is_some());
    assert_eq!(project_status.freshness, SnapshotFreshness::Unavailable);
    assert!(project_status.snapshot.is_none());

    let router = app_with_caches(collector_cache, project_cache);
    let (code, body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    let (project_code, project_body) = get_json(router.clone(), "/api/projects").await;
    assert_eq!(project_code, StatusCode::OK);
    assert_eq!(project_body["freshness"], "unavailable");
    assert!(project_body["snapshot"].is_null());
    let (health_code, _) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);

    legacy.stop().await;
}

#[tokio::test]
async fn project_refresh_task_handles_missing_collector_and_stops_on_abort() {
    let socket = TempSocket::new("projects-absent");
    let cache = ProjectCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(socket.path(), Duration::from_millis(100));
    let handle = spawn_project_refresh_task(client, cache.clone(), Duration::from_millis(20));

    let mut attempted = false;
    for _ in 0..50 {
        let status = cache.status().await;
        if status.collector.last_attempt_unix_ms.is_some() {
            attempted = true;
            assert!(!status.collector.connected);
            assert!(status.collector.last_error.is_some());
            assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
            assert!(status.snapshot.is_none());
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(attempted, "project refresh task records failed attempt");
    handle.abort();
    let _ = handle.await;
}

#[tokio::test]
async fn client_fetches_agents_and_surfaces_errors() {
    let success =
        FakeServer::start("agents-success", FakeBehavior::Success(sample_snapshot())).await;
    let client = CollectorClient::new(success.path(), Duration::from_millis(300));
    let agents = client.fetch_agents().await.expect("agent fetch succeeds");
    assert_eq!(agents.agents.len(), 1);
    assert_eq!(agents.agents[0].session_id, "session-demo");
    assert_eq!(agents.environment, CollectionEnvironment::Container);
    assert_eq!(
        agents.integrations[1].status,
        AgentIntegrationStatus::Unsupported
    );
    let snapshot = client.fetch_snapshot().await.expect("snapshot still works");
    assert_eq!(snapshot.hostname, "container-test-host");
    let projects = client.fetch_projects().await.expect("projects still works");
    assert_eq!(projects.projects.len(), 1);
    success.stop().await;

    let legacy = FakeServer::start(
        "agents-legacy",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let legacy_client = CollectorClient::new(legacy.path(), Duration::from_millis(300));
    let error = legacy_client
        .fetch_agents()
        .await
        .expect_err("legacy collector rejects agent method");
    assert!(matches!(
        error,
        CollectorClientError::Protocol {
            code: ProtocolErrorCode::UnsupportedMethod,
            ..
        }
    ));
    assert!(
        legacy_client
            .fetch_snapshot()
            .await
            .expect("legacy snapshot works")
            .hostname
            .eq("container-test-host")
    );
    legacy.stop().await;

    let timeout_server = FakeServer::start(
        "agents-timeout",
        FakeBehavior::Silent(Duration::from_millis(500)),
    )
    .await;
    let timeout_client = CollectorClient::new(timeout_server.path(), Duration::from_millis(50));
    assert!(matches!(
        timeout_client.fetch_agents().await.expect_err("timeout"),
        CollectorClientError::Timeout
    ));
    timeout_server.stop().await;

    let malformed = FakeServer::start("agents-malformed", FakeBehavior::Malformed).await;
    let malformed_client = CollectorClient::new(malformed.path(), Duration::from_millis(300));
    assert!(matches!(
        malformed_client
            .fetch_agents()
            .await
            .expect_err("malformed"),
        CollectorClientError::InvalidResponse(_)
    ));
    malformed.stop().await;

    let oversized = FakeServer::start("agents-oversized", FakeBehavior::Oversized).await;
    let oversized_client = CollectorClient::new(oversized.path(), Duration::from_millis(300));
    assert!(matches!(
        oversized_client
            .fetch_agents()
            .await
            .expect_err("oversized"),
        CollectorClientError::ResponseTooLarge
    ));
    oversized.stop().await;
}

#[tokio::test]
async fn client_fetches_openspec_and_surfaces_errors() {
    let success =
        FakeServer::start("openspec-success", FakeBehavior::Success(sample_snapshot())).await;
    let client = CollectorClient::new(success.path(), Duration::from_millis(300));
    let openspec = client
        .fetch_openspec()
        .await
        .expect("openspec fetch succeeds");
    assert_eq!(openspec.changes.len(), 1);
    assert_eq!(openspec.changes[0].name, "add-demo");
    assert_eq!(openspec.changes[0].progress_percent, 50);
    assert_eq!(openspec.environment, CollectionEnvironment::Container);
    assert_eq!(
        client
            .fetch_snapshot()
            .await
            .expect("snapshot still works")
            .hostname,
        "container-test-host"
    );
    assert_eq!(
        client
            .fetch_projects()
            .await
            .expect("projects still works")
            .projects
            .len(),
        1
    );
    assert_eq!(
        client
            .fetch_agents()
            .await
            .expect("agents still works")
            .agents
            .len(),
        1
    );
    success.stop().await;

    let legacy = FakeServer::start(
        "openspec-legacy",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let legacy_client = CollectorClient::new(legacy.path(), Duration::from_millis(300));
    let error = legacy_client
        .fetch_openspec()
        .await
        .expect_err("legacy collector rejects openspec method");
    assert!(matches!(
        error,
        CollectorClientError::Protocol {
            code: ProtocolErrorCode::UnsupportedMethod,
            ..
        }
    ));
    assert_eq!(
        legacy_client
            .fetch_snapshot()
            .await
            .expect("legacy snapshot works")
            .hostname,
        "container-test-host"
    );
    legacy.stop().await;

    let timeout_server = FakeServer::start(
        "openspec-timeout",
        FakeBehavior::Silent(Duration::from_millis(500)),
    )
    .await;
    let timeout_client = CollectorClient::new(timeout_server.path(), Duration::from_millis(50));
    assert!(matches!(
        timeout_client.fetch_openspec().await.expect_err("timeout"),
        CollectorClientError::Timeout
    ));
    timeout_server.stop().await;

    let malformed = FakeServer::start("openspec-malformed", FakeBehavior::Malformed).await;
    let malformed_client = CollectorClient::new(malformed.path(), Duration::from_millis(300));
    assert!(matches!(
        malformed_client
            .fetch_openspec()
            .await
            .expect_err("malformed"),
        CollectorClientError::InvalidResponse(_)
    ));
    malformed.stop().await;

    let oversized = FakeServer::start("openspec-oversized", FakeBehavior::Oversized).await;
    let oversized_client = CollectorClient::new(oversized.path(), Duration::from_millis(300));
    assert!(matches!(
        oversized_client
            .fetch_openspec()
            .await
            .expect_err("oversized"),
        CollectorClientError::ResponseTooLarge
    ));
    oversized.stop().await;
}

#[tokio::test]
async fn agent_refresh_flow_reports_states_and_retains_cache() {
    let server =
        FakeServer::start("agents-refresh", FakeBehavior::Success(sample_snapshot())).await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let agent_cache = AgentCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));

    refresh_agents_once(&client, &agent_cache).await;
    let status = agent_cache.status().await;
    assert!(status.collector.connected);
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.collector.last_error.is_none());
    assert_eq!(status.snapshot.as_ref().map(|s| s.agents.len()), Some(1));

    let router = app_with_all_caches(
        collector_cache.clone(),
        project_cache.clone(),
        agent_cache.clone(),
    );
    let (code, body) = get_json(router.clone(), "/api/agents").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["environment"], "container");
    assert_eq!(body["snapshot"]["agents"][0]["session_id"], "session-demo");
    assert_eq!(body["snapshot"]["agents"][0]["state"], "idle");
    assert_eq!(body["snapshot"]["integrations"][1]["status"], "unsupported");
    let (host_code, host_body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(host_code, StatusCode::OK);
    assert_eq!(host_body["freshness"], "unavailable");
    let (project_code, project_body) = get_json(router.clone(), "/api/projects").await;
    assert_eq!(project_code, StatusCode::OK);
    assert_eq!(project_body["freshness"], "unavailable");
    let (health_code, health) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    server.stop().await;
    refresh_agents_once(&client, &agent_cache).await;
    let status = agent_cache.status().await;
    assert!(!status.collector.connected);
    assert!(status.collector.last_error.is_some());
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.snapshot.is_some());

    let stale = agent_cache
        .status_at(SystemTime::now() + Duration::from_secs(31))
        .await;
    assert_eq!(stale.freshness, SnapshotFreshness::Stale);
    assert!(stale.snapshot.is_some());

    let router = app_with_all_caches(collector_cache, project_cache, agent_cache);
    let (code, body) = get_json(router, "/api/agents").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], false);
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["agents"][0]["session_id"], "session-demo");
}

#[tokio::test]
async fn legacy_collector_leaves_agents_unavailable_without_breaking_other_status() {
    let legacy = FakeServer::start(
        "agents-legacy-flow",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let agent_cache = AgentCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(legacy.path(), Duration::from_millis(300));

    refresh_once(&client, &collector_cache).await;
    refresh_projects_once(&client, &project_cache).await;
    refresh_agents_once(&client, &agent_cache).await;

    let host_status = collector_cache.status().await;
    assert!(host_status.collector.connected);
    assert_eq!(host_status.freshness, SnapshotFreshness::Fresh);
    let agent_status = agent_cache.status().await;
    assert!(!agent_status.collector.connected);
    assert!(agent_status.collector.last_error.is_some());
    assert_eq!(agent_status.freshness, SnapshotFreshness::Unavailable);
    assert!(agent_status.snapshot.is_none());

    let router = app_with_all_caches(collector_cache, project_cache, agent_cache);
    let (host_code, host_body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(host_code, StatusCode::OK);
    assert_eq!(host_body["collector"]["connected"], true);
    let (project_code, project_body) = get_json(router.clone(), "/api/projects").await;
    assert_eq!(project_code, StatusCode::OK);
    assert_eq!(project_body["freshness"], "unavailable");
    let (agent_code, agent_body) = get_json(router, "/api/agents").await;
    assert_eq!(agent_code, StatusCode::OK);
    assert_eq!(agent_body["freshness"], "unavailable");
    assert!(agent_body["snapshot"].is_null());

    legacy.stop().await;
}

#[tokio::test]
async fn openspec_refresh_flow_reports_states_and_retains_cache() {
    let server =
        FakeServer::start("openspec-refresh", FakeBehavior::Success(sample_snapshot())).await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let agent_cache = AgentCache::new(Duration::from_secs(30));
    let openspec_cache = OpenSpecCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(server.path(), Duration::from_millis(300));

    refresh_openspec_once(&client, &openspec_cache).await;
    let status = openspec_cache.status().await;
    assert!(status.collector.connected);
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.collector.last_error.is_none());
    assert_eq!(
        status
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.changes.len()),
        Some(1)
    );

    let router = app_with_complete_caches(
        collector_cache.clone(),
        project_cache.clone(),
        agent_cache.clone(),
        openspec_cache.clone(),
    );
    let (code, body) = get_json(router.clone(), "/api/openspec").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], true);
    assert_eq!(body["freshness"], "fresh");
    assert_eq!(body["snapshot"]["environment"], "container");
    assert_eq!(body["snapshot"]["changes"][0]["name"], "add-demo");
    assert_eq!(body["snapshot"]["changes"][0]["progress_percent"], 50);
    let (host_code, host_body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(host_code, StatusCode::OK);
    assert_eq!(host_body["freshness"], "unavailable");
    let (health_code, health) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    server.stop().await;
    refresh_openspec_once(&client, &openspec_cache).await;
    let status = openspec_cache.status().await;
    assert!(!status.collector.connected);
    assert!(status.collector.last_error.is_some());
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert!(status.snapshot.is_some());

    let stale = openspec_cache
        .status_at(SystemTime::now() + Duration::from_secs(31))
        .await;
    assert_eq!(stale.freshness, SnapshotFreshness::Stale);
    assert!(stale.snapshot.is_some());

    let router =
        app_with_complete_caches(collector_cache, project_cache, agent_cache, openspec_cache);
    let (code, body) = get_json(router, "/api/openspec").await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["collector"]["connected"], false);
    assert!(body["collector"]["last_error"].is_string());
    assert_eq!(body["snapshot"]["changes"][0]["name"], "add-demo");
}

async fn assert_openspec_refresh_failure(
    server: FakeServer,
    timeout: Duration,
    expected_fragment: &str,
) {
    let client = CollectorClient::new(server.path(), timeout);
    let cache = OpenSpecCache::new(Duration::from_secs(30));
    refresh_openspec_once(&client, &cache).await;
    let status = cache.status().await;
    assert!(!status.collector.connected);
    assert!(
        status
            .collector
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains(expected_fragment)),
        "expected error containing {expected_fragment:?}, got {:?}",
        status.collector.last_error
    );
    assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
    assert!(status.snapshot.is_none());
    server.stop().await;
}

#[tokio::test]
async fn openspec_refresh_records_timeout_malformed_oversized_and_unsupported_failures() {
    assert_openspec_refresh_failure(
        FakeServer::start(
            "openspec-timeout-refresh",
            FakeBehavior::Silent(Duration::from_millis(200)),
        )
        .await,
        Duration::from_millis(50),
        "timed out",
    )
    .await;
    assert_openspec_refresh_failure(
        FakeServer::start("openspec-malformed-refresh", FakeBehavior::Malformed).await,
        Duration::from_millis(300),
        "invalid collector response",
    )
    .await;
    assert_openspec_refresh_failure(
        FakeServer::start("openspec-oversized-refresh", FakeBehavior::Oversized).await,
        Duration::from_millis(300),
        "size limit",
    )
    .await;
    assert_openspec_refresh_failure(
        FakeServer::start(
            "openspec-legacy-refresh",
            FakeBehavior::LegacyCollector(sample_snapshot()),
        )
        .await,
        Duration::from_millis(300),
        "unsupported_method",
    )
    .await;
}

#[tokio::test]
async fn legacy_collector_leaves_openspec_unavailable_without_breaking_other_status() {
    let legacy = FakeServer::start(
        "openspec-legacy-flow",
        FakeBehavior::LegacyCollector(sample_snapshot()),
    )
    .await;
    let collector_cache = CollectorCache::new(Duration::from_secs(30));
    let project_cache = ProjectCache::new(Duration::from_secs(30));
    let agent_cache = AgentCache::new(Duration::from_secs(30));
    let openspec_cache = OpenSpecCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(legacy.path(), Duration::from_millis(300));

    refresh_once(&client, &collector_cache).await;
    refresh_projects_once(&client, &project_cache).await;
    refresh_agents_once(&client, &agent_cache).await;
    refresh_openspec_once(&client, &openspec_cache).await;

    let host_status = collector_cache.status().await;
    assert!(host_status.collector.connected);
    assert_eq!(host_status.freshness, SnapshotFreshness::Fresh);
    let openspec_status = openspec_cache.status().await;
    assert!(!openspec_status.collector.connected);
    assert!(openspec_status.collector.last_error.is_some());
    assert_eq!(openspec_status.freshness, SnapshotFreshness::Unavailable);
    assert!(openspec_status.snapshot.is_none());

    let router =
        app_with_complete_caches(collector_cache, project_cache, agent_cache, openspec_cache);
    let (host_code, host_body) = get_json(router.clone(), "/api/collector/status").await;
    assert_eq!(host_code, StatusCode::OK);
    assert_eq!(host_body["collector"]["connected"], true);
    let (openspec_code, openspec_body) = get_json(router.clone(), "/api/openspec").await;
    assert_eq!(openspec_code, StatusCode::OK);
    assert_eq!(openspec_body["freshness"], "unavailable");
    assert!(openspec_body["snapshot"].is_null());
    let (projects_code, _) = get_json(router.clone(), "/api/projects").await;
    assert_eq!(projects_code, StatusCode::OK);
    let (agents_code, _) = get_json(router.clone(), "/api/agents").await;
    assert_eq!(agents_code, StatusCode::OK);
    let (health_code, _) = get_json(router, "/api/health").await;
    assert_eq!(health_code, StatusCode::OK);

    legacy.stop().await;
}

#[tokio::test]
async fn openspec_refresh_task_handles_missing_collector_and_stops_on_abort() {
    let socket = TempSocket::new("openspec-absent");
    let cache = OpenSpecCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(socket.path(), Duration::from_millis(100));
    let handle = spawn_openspec_refresh_task(client, cache.clone(), Duration::from_millis(20));

    let mut attempted = false;
    for _ in 0..50 {
        let status = cache.status().await;
        if status.collector.last_attempt_unix_ms.is_some() {
            attempted = true;
            assert!(!status.collector.connected);
            assert!(status.collector.last_error.is_some());
            assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
            assert!(status.snapshot.is_none());
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(attempted, "openspec refresh task records failed attempt");
    handle.abort();
    let _ = handle.await;
}

#[tokio::test]
async fn agent_refresh_task_handles_missing_collector_and_stops_on_abort() {
    let socket = TempSocket::new("agents-absent");
    let cache = AgentCache::new(Duration::from_secs(30));
    let client = CollectorClient::new(socket.path(), Duration::from_millis(100));
    let handle = spawn_agent_refresh_task(client, cache.clone(), Duration::from_millis(20));

    let mut attempted = false;
    for _ in 0..50 {
        let status = cache.status().await;
        if status.collector.last_attempt_unix_ms.is_some() {
            attempted = true;
            assert!(!status.collector.connected);
            assert!(status.collector.last_error.is_some());
            assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
            assert!(status.snapshot.is_none());
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert!(attempted, "agent refresh task records failed attempt");
    handle.abort();
    let _ = handle.await;
}

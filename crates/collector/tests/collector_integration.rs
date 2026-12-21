mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_collector::{
    AgentMonitoringConfig, CollectorServer, DiscoveryLimits, ProjectDiscoveryConfig, ServerConfig,
    ServerError, detect_current_environment,
};
use moto_dev_center_core::{
    AgentIntegrationKind, AgentIntegrationStatus, AgentState, AgentWorkspaceMatch,
    MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OpenSpecChangeState, OpenSpecWorkspaceKind,
    PROTOCOL_VERSION, ProtocolErrorCode, ProtocolMethod, ProtocolRequest, ProtocolResponse,
    ProtocolResult,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use support::{TempDir, add_worktree, init_repo_at, set_remote, snapshot_tree, write_file};

static NEXT_SOCKET: AtomicU64 = AtomicU64::new(0);

struct TempSocket {
    path: PathBuf,
}

impl TempSocket {
    fn new(label: &str) -> Self {
        let id = NEXT_SOCKET.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-it-{}-{}-{}.sock",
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

struct RunningServer {
    shutdown: Option<oneshot::Sender<()>>,
    handle: JoinHandle<Result<(), ServerError>>,
}

impl RunningServer {
    async fn shutdown(mut self) {
        if let Some(sender) = self.shutdown.take() {
            let _ = sender.send(());
        }
        let result = timeout(Duration::from_secs(3), self.handle)
            .await
            .expect("server shutdown timed out")
            .expect("server task joined");
        result.expect("server returned Ok");
    }
}

fn start_server(config: ServerConfig) -> RunningServer {
    let server = CollectorServer::bind(config).expect("collector binds");
    let (shutdown, receiver) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        server
            .run(async move {
                let _ = receiver.await;
            })
            .await
    });
    RunningServer {
        shutdown: Some(shutdown),
        handle,
    }
}

async fn exchange_raw(path: &Path, payload: &[u8]) -> ProtocolResponse {
    timeout(Duration::from_secs(2), async {
        let mut stream = UnixStream::connect(path)
            .await
            .expect("connect to collector");
        stream.write_all(payload).await.expect("write request");
        stream.write_all(b"\n").await.expect("write newline");
        stream.flush().await.expect("flush request");

        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .await
            .expect("read response");
        serde_json::from_slice::<ProtocolResponse>(&response).expect("parse protocol response")
    })
    .await
    .expect("protocol exchange timed out")
}

async fn send_request(path: &Path, request: &ProtocolRequest) -> ProtocolResponse {
    let payload = serde_json::to_vec(request).expect("request serializes");
    exchange_raw(path, &payload).await
}

fn snapshot_request(request_id: &str) -> ProtocolRequest {
    ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: request_id.to_owned(),
        method: ProtocolMethod::GetSnapshot,
    }
}

fn error_code(response: &ProtocolResponse) -> ProtocolErrorCode {
    match response.result {
        ProtocolResult::Error { code, .. } => code,
        ProtocolResult::Ok { .. } => panic!("expected error response, got ok"),
    }
}

#[tokio::test]
async fn valid_snapshot_request_returns_host_information_and_shutdown_cleans_socket() {
    let socket = TempSocket::new("valid");
    let server = start_server(ServerConfig::new(socket.path()));

    let response = send_request(socket.path(), &snapshot_request("req-1")).await;
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id.as_deref(), Some("req-1"));
    let snapshot = match response.result {
        ProtocolResult::Ok {
            snapshot: Some(snapshot),
            ..
        } => snapshot,
        other => panic!("unexpected response: {other:?}"),
    };
    assert!(!snapshot.hostname.is_empty());
    assert!(!snapshot.os_name.is_empty());
    assert!(snapshot.collected_at_unix_ms > 0);
    assert_eq!(snapshot.environment, detect_current_environment());

    server.shutdown().await;
    assert!(!socket.path().exists(), "shutdown removes owned socket");
}

#[tokio::test]
async fn system_request_returns_only_system_payload_with_real_fixed_sources() {
    let socket = TempSocket::new("system");
    let server = start_server(ServerConfig::new(socket.path()));
    let request = ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: "system-1".to_owned(),
        method: ProtocolMethod::GetSystem,
    };
    let response = send_request(socket.path(), &request).await;
    assert_eq!(response.request_id.as_deref(), Some("system-1"));
    let system = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: None,
            agents: None,
            openspec: None,
            system: Some(system),
            containers: None,
            workspace_metadata: None,
            docker_metadata: None,
            ..
        } => system,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(system.host.environment, detect_current_environment());
    assert!(system.sample_completed_at_unix_ms >= system.sample_started_at_unix_ms);
    assert!(
        system
            .cpu
            .logical_cores
            .value
            .is_some_and(|cores| cores > 0)
    );
    assert!(system.cpu.usage_percent.value.is_some());
    assert!(
        system
            .memory
            .value
            .is_some_and(|memory| memory.total_bytes > 0)
    );
    assert_eq!(system.mounts.len(), 1);
    assert_eq!(system.mounts[0].path, "/");
    assert!(system.mounts[0].usage.value.is_some());
    server.shutdown().await;
}

#[tokio::test]
async fn containers_request_is_disabled_by_default_and_other_methods_survive() {
    let socket = TempSocket::new("containers-disabled");
    let server = start_server(ServerConfig::new(socket.path()));
    let request = ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: "containers-1".to_owned(),
        method: ProtocolMethod::GetContainers,
    };
    let response = send_request(socket.path(), &request).await;
    let containers = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: None,
            agents: None,
            openspec: None,
            system: None,
            containers: Some(containers),
            workspace_metadata: None,
            docker_metadata: Some(_),
            ..
        } => containers,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(
        containers.docker.status,
        moto_dev_center_core::DockerStatus::Disabled
    );
    assert!(containers.containers.is_empty());
    assert!(!containers.truncated);
    assert_eq!(containers.environment, detect_current_environment());

    let host = send_request(socket.path(), &snapshot_request("host-after-disabled")).await;
    assert!(matches!(
        host.result,
        ProtocolResult::Ok {
            snapshot: Some(_),
            ..
        }
    ));
    server.shutdown().await;
}

#[tokio::test]
async fn malformed_request_returns_error_and_server_survives() {
    let socket = TempSocket::new("malformed");
    let server = start_server(ServerConfig::new(socket.path()));

    let response = exchange_raw(socket.path(), b"this is not json").await;
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id, None);
    assert_eq!(error_code(&response), ProtocolErrorCode::InvalidRequest);

    let valid = send_request(socket.path(), &snapshot_request("after-malformed")).await;
    assert_eq!(valid.request_id.as_deref(), Some("after-malformed"));
    assert!(matches!(valid.result, ProtocolResult::Ok { .. }));

    server.shutdown().await;
}

#[tokio::test]
async fn unsupported_version_and_unknown_method_return_structured_errors() {
    let socket = TempSocket::new("errors");
    let server = start_server(ServerConfig::new(socket.path()));

    let version_response = exchange_raw(
        socket.path(),
        br#"{"protocol_version":2,"request_id":"v2","method":"get_snapshot"}"#,
    )
    .await;
    assert_eq!(version_response.request_id.as_deref(), Some("v2"));
    assert_eq!(
        error_code(&version_response),
        ProtocolErrorCode::UnsupportedProtocolVersion
    );

    let method_response = exchange_raw(
        socket.path(),
        br#"{"protocol_version":1,"request_id":"m1","method":"launch_rocket"}"#,
    )
    .await;
    assert_eq!(method_response.request_id.as_deref(), Some("m1"));
    assert_eq!(
        error_code(&method_response),
        ProtocolErrorCode::UnsupportedMethod
    );

    let valid = send_request(socket.path(), &snapshot_request("still-alive")).await;
    assert!(matches!(valid.result, ProtocolResult::Ok { .. }));

    server.shutdown().await;
}

#[tokio::test]
async fn oversized_request_is_rejected_and_server_survives() {
    let socket = TempSocket::new("oversized");
    let server = start_server(ServerConfig::new(socket.path()));

    let payload = vec![b'a'; MAX_REQUEST_BYTES + 64];
    let response = exchange_raw(socket.path(), &payload).await;
    assert_eq!(response.request_id, None);
    assert_eq!(error_code(&response), ProtocolErrorCode::RequestTooLarge);

    let valid = send_request(socket.path(), &snapshot_request("after-oversized")).await;
    assert!(matches!(valid.result, ProtocolResult::Ok { .. }));

    server.shutdown().await;
}

#[tokio::test]
async fn idle_connection_times_out_without_blocking_other_requests() {
    let socket = TempSocket::new("timeout");
    let server = start_server(
        ServerConfig::new(socket.path())
            .with_io_timeout(Duration::from_millis(200))
            .with_drain_timeout(Duration::from_millis(500)),
    );

    let mut idle = UnixStream::connect(socket.path())
        .await
        .expect("idle connection connects");

    let valid = send_request(socket.path(), &snapshot_request("concurrent")).await;
    assert!(matches!(valid.result, ProtocolResult::Ok { .. }));

    let mut buffer = [0_u8; 1];
    let read = timeout(Duration::from_secs(1), idle.read(&mut buffer))
        .await
        .expect("idle connection should be closed by timeout")
        .expect("read from idle connection");
    assert_eq!(read, 0, "server closes idle connection at EOF");

    server.shutdown().await;
}

#[tokio::test]
async fn client_disconnection_does_not_break_server() {
    let socket = TempSocket::new("disconnect");
    let server = start_server(ServerConfig::new(socket.path()));

    let closed = UnixStream::connect(socket.path())
        .await
        .expect("connection connects");
    drop(closed);

    let mut partial = UnixStream::connect(socket.path())
        .await
        .expect("partial connection connects");
    partial
        .write_all(br#"{"protocol_version":1"#)
        .await
        .expect("write partial request");
    drop(partial);

    tokio::time::sleep(Duration::from_millis(30)).await;

    let valid = send_request(socket.path(), &snapshot_request("after-disconnect")).await;
    assert!(matches!(valid.result, ProtocolResult::Ok { .. }));

    server.shutdown().await;
}

#[tokio::test]
async fn shutdown_is_bounded_even_with_open_idle_connection() {
    let socket = TempSocket::new("drain");
    let server = start_server(
        ServerConfig::new(socket.path())
            .with_io_timeout(Duration::from_secs(5))
            .with_drain_timeout(Duration::from_millis(100)),
    );

    let _idle = UnixStream::connect(socket.path())
        .await
        .expect("idle connection connects");

    timeout(Duration::from_secs(1), server.shutdown())
        .await
        .expect("shutdown drain is bounded");
    assert!(!socket.path().exists(), "shutdown removes owned socket");
}

fn projects_request(request_id: &str) -> ProtocolRequest {
    ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: request_id.to_owned(),
        method: ProtocolMethod::GetProjects,
    }
}

fn agents_request(request_id: &str) -> ProtocolRequest {
    ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: request_id.to_owned(),
        method: ProtocolMethod::GetAgents,
    }
}

fn openspec_request(request_id: &str) -> ProtocolRequest {
    ProtocolRequest {
        protocol_version: PROTOCOL_VERSION,
        request_id: request_id.to_owned(),
        method: ProtocolMethod::GetOpenspec,
    }
}

fn agent_config(dir: &Path, max_records: usize) -> AgentMonitoringConfig {
    AgentMonitoringConfig::new(
        Some(dir.to_path_buf()),
        Duration::from_secs(30),
        Duration::from_secs(3600),
        max_records,
        4096,
        Duration::from_millis(500),
    )
}

fn write_agent_record(
    dir: &Path,
    file_name: &str,
    session_id: &str,
    workspace_path: &str,
    state: &str,
    timestamp_ms: u64,
) {
    let record = serde_json::json!({
        "schema_version": 1,
        "agent_type": "pi",
        "session_id": session_id,
        "workspace_path": workspace_path,
        "state": state,
        "status_updated_at_unix_ms": timestamp_ms,
        "heartbeat_unix_ms": timestamp_ms,
    });
    fs::write(dir.join(file_name), record.to_string()).expect("write agent record");
}

#[tokio::test]
async fn projects_request_returns_discovered_repositories_and_preserves_snapshot_compatibility() {
    let root = TempDir::new("socket-projects");
    let main = root.child("main");
    init_repo_at(&main);
    set_remote(
        &main,
        "origin",
        "https://user:secret@github.com/example/main.git",
    );
    let linked = root.child("linked");
    add_worktree(&main, &linked, "feature");

    let socket = TempSocket::new("projects");
    let server = start_server(ServerConfig::new(socket.path()).with_project_discovery(
        ProjectDiscoveryConfig::new(
            vec![root.path().to_path_buf()],
            vec!["gitlab.internal".to_owned()],
            DiscoveryLimits::default(),
        ),
    ));

    let before = snapshot_tree(root.path());
    let response = send_request(socket.path(), &projects_request("projects-1")).await;
    assert_eq!(snapshot_tree(root.path()), before);
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id.as_deref(), Some("projects-1"));
    let snapshot = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: Some(projects),
            agents: None,
            ..
        } => projects,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(snapshot.projects.len(), 1);
    let project = &snapshot.projects[0];
    assert_eq!(project.path, main.to_string_lossy());
    assert_eq!(project.branch.as_deref(), Some("main"));
    assert_eq!(project.worktrees.len(), 1);
    let lifecycle = project.worktrees[0]
        .lifecycle
        .as_ref()
        .expect("direct collector protocol includes lifecycle metadata");
    assert_eq!(lifecycle.integration_branch.as_deref(), Some("main"));
    assert_eq!(
        lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Merged
    );
    assert!(lifecycle.last_observed_activity_unix_ms.is_some());
    assert_eq!(
        project.remote.sanitized_url.as_deref(),
        Some("github.com/example/main")
    );
    assert_eq!(snapshot.environment, detect_current_environment());

    let host_response = send_request(socket.path(), &snapshot_request("snapshot-after")).await;
    assert!(matches!(
        host_response.result,
        ProtocolResult::Ok {
            snapshot: Some(_),
            projects: None,
            agents: None,
            ..
        }
    ));

    server.shutdown().await;
}

#[tokio::test]
async fn agents_request_returns_snapshot_with_association_and_preserves_legacy_methods() {
    let repo_root = TempDir::new("socket-agents-repos");
    let main = repo_root.child("main");
    init_repo_at(&main);
    let canonical_main = fs::canonicalize(&main)
        .expect("canonical main")
        .to_string_lossy()
        .into_owned();

    let status_root = TempDir::new("socket-agents-status");
    let status_dir = status_root.child("status");
    fs::create_dir_all(&status_dir).expect("create status dir");
    fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o700))
        .expect("restrict status dir");
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_millis() as u64;
    write_agent_record(
        &status_dir,
        "agent.json",
        "socket-session",
        &canonical_main,
        "working",
        now_ms,
    );

    let socket = TempSocket::new("agents");
    let server = start_server(
        ServerConfig::new(socket.path())
            .with_project_discovery(ProjectDiscoveryConfig::new(
                vec![repo_root.path().to_path_buf()],
                Vec::new(),
                DiscoveryLimits::default(),
            ))
            .with_agent_monitoring(agent_config(&status_dir, 200)),
    );

    let response = send_request(socket.path(), &agents_request("agents-1")).await;
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id.as_deref(), Some("agents-1"));
    let snapshot = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: None,
            agents: Some(agents),
            ..
        } => agents,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(snapshot.environment, detect_current_environment());
    assert_eq!(
        snapshot.integrations[0].kind,
        AgentIntegrationKind::PiProjectStatusBridge
    );
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Active
    );
    assert_eq!(
        snapshot.integrations[1].kind,
        AgentIntegrationKind::WorkmuxNativeStatus
    );
    assert_eq!(
        snapshot.integrations[1].status,
        AgentIntegrationStatus::Unsupported
    );
    assert_eq!(snapshot.agents.len(), 1);
    let agent = &snapshot.agents[0];
    assert_eq!(agent.session_id, "socket-session");
    assert_eq!(agent.state, AgentState::Working);
    assert_eq!(agent.workspace.match_kind, AgentWorkspaceMatch::Project);
    assert_eq!(agent.workspace.project_name.as_deref(), Some("main"));
    assert_eq!(agent.workspace.branch.as_deref(), Some("main"));

    let host_response = send_request(socket.path(), &snapshot_request("host-legacy")).await;
    assert!(matches!(
        host_response.result,
        ProtocolResult::Ok {
            snapshot: Some(_),
            projects: None,
            agents: None,
            ..
        }
    ));
    let projects_response = send_request(socket.path(), &projects_request("projects-legacy")).await;
    assert!(matches!(
        projects_response.result,
        ProtocolResult::Ok {
            snapshot: None,
            projects: Some(_),
            agents: None,
            ..
        }
    ));

    server.shutdown().await;
}

#[tokio::test]
async fn openspec_request_returns_progress_associations_dedup_and_preserves_legacy_methods() {
    let repo_root = TempDir::new("socket-openspec-repos");
    let main = repo_root.child("main");
    init_repo_at(&main);
    let linked = repo_root.child("linked");
    add_worktree(&main, &linked, "feat-tracker");

    let canonical_main = fs::canonicalize(&main)
        .expect("canonical main")
        .to_string_lossy()
        .into_owned();
    let canonical_linked = fs::canonicalize(&linked)
        .expect("canonical linked")
        .to_string_lossy()
        .into_owned();

    write_file(
        &main.join("openspec/changes/active-change/tasks.md"),
        "# Tasks\n- [x] one\n- [ ] two\n- [ ] three\n- [ ] four\n",
    );
    write_file(
        &linked.join("openspec/changes/active-change/tasks.md"),
        "# Tasks\n- [x] one\n- [x] two\n",
    );
    write_file(
        &main.join("openspec/changes/archive/2026-01-01-old/tasks.md"),
        "# Tasks\n- [x] old\n- [ ] remaining\n",
    );
    write_file(
        &linked.join("openspec/changes/archive/2026-01-01-old/tasks.md"),
        "# Tasks\n- [x] old\n- [ ] remaining\n",
    );

    let socket = TempSocket::new("openspec");
    let server = start_server(
        ServerConfig::new(socket.path())
            .with_project_discovery(ProjectDiscoveryConfig::new(
                vec![repo_root.path().to_path_buf()],
                Vec::new(),
                DiscoveryLimits::default(),
            ))
            .with_openspec_collection(
                moto_dev_center_collector::OpenSpecCollectionConfig::default(),
            ),
    );

    let response = send_request(socket.path(), &openspec_request("openspec-1")).await;
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id.as_deref(), Some("openspec-1"));
    let snapshot = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: None,
            agents: None,
            openspec: Some(openspec),
            ..
        } => openspec,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(snapshot.environment, detect_current_environment());
    assert!(!snapshot.truncated);
    assert_eq!(snapshot.changes.len(), 3);

    let active_entries: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "active-change")
        .collect();
    assert_eq!(active_entries.len(), 2);
    let main_active = active_entries
        .iter()
        .find(|change| change.workspace.workspace_path == canonical_main)
        .expect("main active change present");
    assert_eq!(main_active.state, OpenSpecChangeState::Implementation);
    assert_eq!(main_active.total_tasks, 4);
    assert_eq!(main_active.completed_tasks, 1);
    assert_eq!(main_active.progress_percent, 25);
    assert_eq!(main_active.workspace.project_name, "main");
    assert_eq!(
        main_active.workspace.workspace_kind,
        OpenSpecWorkspaceKind::MainWorktree
    );

    let linked_active = active_entries
        .iter()
        .find(|change| change.workspace.workspace_path == canonical_linked)
        .expect("linked active change present");
    assert_eq!(linked_active.state, OpenSpecChangeState::TasksComplete);
    assert_eq!(linked_active.workspace.project_path, canonical_main);
    assert_eq!(
        linked_active.workspace.workspace_kind,
        OpenSpecWorkspaceKind::LinkedWorktree
    );
    assert_eq!(
        linked_active.workspace.branch.as_deref(),
        Some("feat-tracker")
    );

    let archived_entries: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "2026-01-01-old")
        .collect();
    assert_eq!(archived_entries.len(), 1);
    assert_eq!(archived_entries[0].state, OpenSpecChangeState::Archived);
    assert_eq!(archived_entries[0].workspace.workspace_path, canonical_main);

    let host_response = send_request(socket.path(), &snapshot_request("host-legacy")).await;
    assert!(matches!(
        host_response.result,
        ProtocolResult::Ok {
            snapshot: Some(_),
            projects: None,
            agents: None,
            openspec: None,
            ..
        }
    ));
    let projects_response = send_request(socket.path(), &projects_request("projects-legacy")).await;
    assert!(matches!(
        projects_response.result,
        ProtocolResult::Ok {
            snapshot: None,
            projects: Some(_),
            agents: None,
            openspec: None,
            ..
        }
    ));
    let agents_response = send_request(socket.path(), &agents_request("agents-legacy")).await;
    assert!(matches!(
        agents_response.result,
        ProtocolResult::Ok {
            snapshot: None,
            projects: None,
            agents: Some(_),
            openspec: None,
            ..
        }
    ));

    let unknown = exchange_raw(
        socket.path(),
        br#"{"protocol_version":1,"request_id":"unknown","method":"launch_rocket"}"#,
    )
    .await;
    assert_eq!(error_code(&unknown), ProtocolErrorCode::UnsupportedMethod);
    let malformed = exchange_raw(socket.path(), b"not json").await;
    assert_eq!(error_code(&malformed), ProtocolErrorCode::InvalidRequest);
    let oversized = exchange_raw(socket.path(), &vec![b'a'; MAX_REQUEST_BYTES + 64]).await;
    assert_eq!(error_code(&oversized), ProtocolErrorCode::RequestTooLarge);

    let still_alive = send_request(socket.path(), &openspec_request("openspec-2")).await;
    assert!(matches!(
        still_alive.result,
        ProtocolResult::Ok {
            openspec: Some(_),
            ..
        }
    ));

    server.shutdown().await;
}

#[tokio::test]
async fn oversized_agents_response_is_trimmed_over_socket() {
    let status_root = TempDir::new("socket-agents-trim-status");
    let status_dir = status_root.child("status");
    fs::create_dir_all(&status_dir).expect("create status dir");
    fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o700))
        .expect("restrict status dir");
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_millis() as u64;
    for index in 0..180 {
        let workspace = format!("/tmp/agent-workspace-{index}-{}", "x".repeat(600));
        write_agent_record(
            &status_dir,
            &format!("agent-{index:03}.json"),
            &format!("session-{index}"),
            &workspace,
            "idle",
            now_ms,
        );
    }

    let socket = TempSocket::new("agents-trim");
    let server = start_server(
        ServerConfig::new(socket.path()).with_agent_monitoring(agent_config(&status_dir, 200)),
    );
    let response = send_request(socket.path(), &agents_request("agents-trim")).await;
    let snapshot = match &response.result {
        ProtocolResult::Ok {
            agents: Some(agents),
            ..
        } => agents,
        other => panic!("unexpected response: {other:?}"),
    };
    assert!(snapshot.truncated);
    assert!(snapshot.agents.len() < 180);
    let encoded_len = serde_json::to_vec(&response)
        .expect("response encodes")
        .len();
    assert!(encoded_len <= MAX_RESPONSE_BYTES);

    server.shutdown().await;
}

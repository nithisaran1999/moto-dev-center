mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moto_dev_center_collector::{
    CollectorServer, DiscoveryLimits, ProjectDiscoveryConfig, ServerConfig, ServerError,
    detect_current_environment,
};
use moto_dev_center_core::{
    MAX_REQUEST_BYTES, PROTOCOL_VERSION, ProtocolErrorCode, ProtocolMethod, ProtocolRequest,
    ProtocolResponse, ProtocolResult,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use support::{TempDir, add_worktree, init_repo_at, set_remote};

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

    let response = send_request(socket.path(), &projects_request("projects-1")).await;
    assert_eq!(response.protocol_version, PROTOCOL_VERSION);
    assert_eq!(response.request_id.as_deref(), Some("projects-1"));
    let snapshot = match response.result {
        ProtocolResult::Ok {
            snapshot: None,
            projects: Some(projects),
        } => projects,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(snapshot.projects.len(), 1);
    let project = &snapshot.projects[0];
    assert_eq!(project.path, main.to_string_lossy());
    assert_eq!(project.branch.as_deref(), Some("main"));
    assert_eq!(project.worktrees.len(), 1);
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
            projects: None
        }
    ));

    server.shutdown().await;
}

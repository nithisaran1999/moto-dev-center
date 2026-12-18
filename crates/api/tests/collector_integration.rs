use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use moto_dev_center_api::collector::{
    CollectorCache, CollectorClient, CollectorClientError, refresh_once, spawn_refresh_task,
};
use moto_dev_center_api::{CollectorConfig, app_with_collector};
use moto_dev_center_core::{
    CollectionEnvironment, HostSnapshot, MAX_RESPONSE_BYTES, ProtocolErrorCode, ProtocolRequest,
    ProtocolResponse, ProtocolResult, SnapshotFreshness,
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
    let request_id = serde_json::from_str::<ProtocolRequest>(&request_line)
        .ok()
        .map(|request| request.request_id);

    match behavior {
        FakeBehavior::Success(snapshot) => {
            let response = ProtocolResponse::ok(request_id.unwrap_or_default(), snapshot);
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
                    snapshot: sample_snapshot(),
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

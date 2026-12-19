//! Bounded, read-only Docker API v1.41 access over a local Unix socket.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures_util::StreamExt;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Method, Request, StatusCode, Uri};
use hyper_util::client::legacy::Client;
use hyper_util::rt::{TokioExecutor, TokioIo};
use moto_dev_center_core::{
    CollectionEnvironment, ContainerHealth, ContainerRecord, ContainerSnapshot, ContainerState,
    ContainerStatistics, DockerAvailability, DockerStatus, MetricStatus, MetricValue,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::net::UnixStream;
use tokio::time::{Instant, timeout};
use tower::Service;

use crate::config::{DockerConfig, SharedServiceMapping};
use crate::host::detect_current_environment;

/// Maximum accepted body from any single Docker API operation.
pub const MAX_DOCKER_RESPONSE_BYTES: usize = 1024 * 1024;
/// Maximum containers returned before optional enrichment and protocol trimming.
pub const MAX_DOCKER_CONTAINERS: usize = 100;
/// Maximum concurrent inspect/statistics requests.
pub const DOCKER_REQUEST_CONCURRENCY: usize = 4;
const DOCKER_API_PREFIX: &str = "/v1.41";

/// Sanitized error from the fixed Docker API boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerClientError {
    message: String,
}

impl DockerClientError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DockerClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DockerClientError {}

#[derive(Clone, Debug)]
struct UnixConnector {
    socket_path: PathBuf,
}

impl Service<Uri> for UnixConnector {
    type Response = TokioIo<UnixStream>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(
        &mut self,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, _request: Uri) -> Self::Future {
        let socket_path = self.socket_path.clone();
        Box::pin(async move { UnixStream::connect(socket_path).await.map(TokioIo::new) })
    }
}

/// Fixed Docker operations; no arbitrary request path or method is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DockerOperation {
    Ping,
    List,
    Inspect(String),
    Stats(String),
}

impl DockerOperation {
    fn path(&self) -> String {
        match self {
            Self::Ping => format!("{DOCKER_API_PREFIX}/_ping"),
            Self::List => format!("{DOCKER_API_PREFIX}/containers/json?all=1"),
            Self::Inspect(id) => format!("{DOCKER_API_PREFIX}/containers/{id}/json"),
            Self::Stats(id) => {
                format!("{DOCKER_API_PREFIX}/containers/{id}/stats?stream=false&one-shot=true")
            }
        }
    }
}

/// Minimal Docker API client supporting only the approved read-only methods.
pub struct DockerClient {
    client: Client<UnixConnector, Full<Bytes>>,
    request_timeout: Duration,
}

impl DockerClient {
    /// Build a client for the fixed production path or a directly injected test mock.
    pub fn new(socket_path: PathBuf, request_timeout: Duration) -> Self {
        let connector = UnixConnector { socket_path };
        Self {
            client: Client::builder(TokioExecutor::new()).build(connector),
            request_timeout,
        }
    }

    /// Check Docker availability with `GET /v1.41/_ping`.
    pub async fn ping(&self) -> Result<(), DockerClientError> {
        self.get_bytes(DockerOperation::Ping).await.map(|_| ())
    }

    /// Fetch the syntactically valid JSON complete container list.
    pub async fn list(&self) -> Result<Vec<u8>, DockerClientError> {
        self.get_json(DockerOperation::List).await
    }

    /// Fetch state for one validated container ID.
    pub async fn inspect(&self, id: &str) -> Result<Vec<u8>, DockerClientError> {
        validate_container_id(id)?;
        self.get_json(DockerOperation::Inspect(id.to_owned())).await
    }

    /// Fetch one-shot statistics for one validated running container ID.
    pub async fn stats(&self, id: &str) -> Result<Vec<u8>, DockerClientError> {
        validate_container_id(id)?;
        self.get_json(DockerOperation::Stats(id.to_owned())).await
    }

    async fn get_json(&self, operation: DockerOperation) -> Result<Vec<u8>, DockerClientError> {
        let bytes = self.get_bytes(operation).await?;
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|_| DockerClientError::new("Docker returned malformed JSON"))?;
        Ok(bytes)
    }

    async fn get_bytes(&self, operation: DockerOperation) -> Result<Vec<u8>, DockerClientError> {
        let path = operation.path();
        let request = Request::builder()
            .method(Method::GET)
            .uri(format!("http://localhost{path}"))
            .header(hyper::header::HOST, "localhost")
            .body(Full::new(Bytes::new()))
            .map_err(|_| DockerClientError::new("failed to construct Docker GET request"))?;
        let response = timeout(self.request_timeout, self.client.request(request))
            .await
            .map_err(|_| DockerClientError::new("Docker request timed out"))?
            .map_err(|_| DockerClientError::new("Docker request failed"))?;
        if response.status() != StatusCode::OK {
            return Err(DockerClientError::new(format!(
                "Docker returned HTTP {}",
                response.status().as_u16()
            )));
        }
        let body = timeout(
            self.request_timeout,
            Limited::new(response.into_body(), MAX_DOCKER_RESPONSE_BYTES).collect(),
        )
        .await
        .map_err(|_| DockerClientError::new("Docker response timed out"))?
        .map_err(|_| DockerClientError::new("Docker response body was invalid or too large"))?;
        Ok(body.to_bytes().to_vec())
    }
}

/// Collect Docker inventory using the current process provenance.
pub async fn collect_containers(config: &DockerConfig) -> ContainerSnapshot {
    let environment = detect_current_environment();
    let mut snapshot = collect_containers_at(config, environment, 0).await;
    snapshot.collected_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    snapshot
}

/// Collect Docker inventory with explicit provenance and clock for deterministic tests.
pub async fn collect_containers_at(
    config: &DockerConfig,
    environment: CollectionEnvironment,
    now_unix_ms: u64,
) -> ContainerSnapshot {
    if !config.enabled {
        return empty_snapshot(
            environment,
            now_unix_ms,
            DockerStatus::Disabled,
            "Docker monitoring is disabled",
        );
    }
    if environment == CollectionEnvironment::Container {
        return empty_snapshot(
            environment,
            now_unix_ms,
            DockerStatus::Unsupported,
            "Docker monitoring is supported only by the native host collector",
        );
    }

    let started = Instant::now();
    let client = DockerClient::new(config.socket_path.clone(), config.timeout);
    match timeout(config.timeout, client.ping()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return unavailable_snapshot(environment, now_unix_ms, error),
        Err(_) => {
            return unavailable_snapshot(
                environment,
                now_unix_ms,
                DockerClientError::new("Docker availability check timed out"),
            );
        }
    }
    let remaining = config.timeout.saturating_sub(started.elapsed());
    let listed = match timeout(remaining, client.list()).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => return unavailable_snapshot(environment, now_unix_ms, error),
        Err(_) => {
            return unavailable_snapshot(
                environment,
                now_unix_ms,
                DockerClientError::new("Docker inventory request timed out"),
            );
        }
    };
    let mut containers = match parse_inventory(&listed, &config.shared_services) {
        Ok(containers) => containers,
        Err(error) => return unavailable_snapshot(environment, now_unix_ms, error),
    };
    containers.sort_by(|left, right| (&left.name, &left.id).cmp(&(&right.name, &right.id)));
    let mut truncated = containers.len() > MAX_DOCKER_CONTAINERS;
    containers.truncate(MAX_DOCKER_CONTAINERS);

    let remaining = config.timeout.saturating_sub(started.elapsed());
    let enrichment = futures_util::stream::iter(containers.iter_mut()).for_each_concurrent(
        DOCKER_REQUEST_CONCURRENCY,
        |container| async {
            if let Ok(bytes) = client.inspect(&container.id).await {
                let _ = apply_inspect_projection(container, &bytes, now_unix_ms);
            }
            if container.state == ContainerState::Running {
                match client.stats(&container.id).await {
                    Ok(bytes) => apply_statistics(container, &bytes),
                    Err(_) => {
                        container.statistics = unavailable_statistics(
                            container.state,
                            "container statistics request failed",
                        );
                    }
                }
            }
        },
    );
    if timeout(remaining, enrichment).await.is_err() {
        truncated = true;
    }

    ContainerSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment,
        docker: DockerAvailability {
            status: DockerStatus::Available,
            reason: None,
        },
        containers,
        truncated,
    }
}

fn empty_snapshot(
    environment: CollectionEnvironment,
    now_unix_ms: u64,
    status: DockerStatus,
    reason: &str,
) -> ContainerSnapshot {
    ContainerSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment,
        docker: DockerAvailability {
            status,
            reason: Some(reason.to_owned()),
        },
        containers: Vec::new(),
        truncated: false,
    }
}

fn unavailable_snapshot(
    environment: CollectionEnvironment,
    now_unix_ms: u64,
    error: DockerClientError,
) -> ContainerSnapshot {
    ContainerSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment,
        docker: DockerAvailability {
            status: DockerStatus::Unavailable,
            reason: Some(error.to_string()),
        },
        containers: Vec::new(),
        truncated: false,
    }
}

#[derive(Debug, Deserialize)]
struct DockerListEntry {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Names", default)]
    names: Vec<String>,
    #[serde(rename = "Image", default)]
    image: String,
    #[serde(rename = "Created", default)]
    created: i64,
    #[serde(rename = "State", default)]
    state: String,
    #[serde(rename = "Labels", default)]
    labels: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct InspectProjection {
    #[serde(rename = "State")]
    state: InspectState,
}

#[derive(Debug, Deserialize)]
struct InspectState {
    #[serde(rename = "StartedAt", default)]
    started_at: Option<String>,
    #[serde(rename = "Health", default)]
    health: Option<InspectHealth>,
}

#[derive(Debug, Deserialize)]
struct InspectHealth {
    #[serde(rename = "Status")]
    status: String,
}

/// Reduce a Docker list response to bounded, allowlisted inventory records.
pub fn parse_inventory(
    bytes: &[u8],
    shared_services: &[SharedServiceMapping],
) -> Result<Vec<ContainerRecord>, DockerClientError> {
    let entries: Vec<DockerListEntry> = serde_json::from_slice(bytes)
        .map_err(|_| DockerClientError::new("Docker inventory has an invalid shape"))?;
    entries
        .into_iter()
        .map(|entry| {
            validate_container_id(&entry.id)?;
            let name = entry
                .names
                .first()
                .map(|name| name.strip_prefix('/').unwrap_or(name).to_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| entry.id[..12].to_owned());
            let state = parse_container_state(&entry.state);
            let devcontainer = entry.labels.contains_key("devcontainer.local_folder")
                || entry.labels.contains_key("devcontainer.config_file");
            let shared_service = shared_services
                .iter()
                .find(|mapping| mapping.name == name)
                .map(|mapping| mapping.kind);
            let created_at_unix_ms = u64::try_from(entry.created)
                .ok()
                .and_then(|seconds| seconds.checked_mul(1000));
            Ok(ContainerRecord {
                id: entry.id,
                name,
                image: entry.image,
                state,
                health: ContainerHealth::Unknown,
                created_at_unix_ms,
                uptime_seconds: None,
                devcontainer,
                shared_service,
                statistics: empty_statistics(state),
            })
        })
        .collect()
}

fn parse_container_state(value: &str) -> ContainerState {
    match value {
        "created" => ContainerState::Created,
        "restarting" => ContainerState::Restarting,
        "running" => ContainerState::Running,
        "removing" => ContainerState::Removing,
        "paused" => ContainerState::Paused,
        "exited" => ContainerState::Exited,
        "dead" => ContainerState::Dead,
        _ => ContainerState::Unknown,
    }
}

pub(crate) fn empty_statistics(state: ContainerState) -> ContainerStatistics {
    let reason = if state == ContainerState::Running {
        "container statistics were not collected"
    } else {
        "container is not running"
    };
    unavailable_statistics(state, reason)
}

pub(crate) fn unavailable_statistics(
    state: ContainerState,
    reason: impl Into<String>,
) -> ContainerStatistics {
    let status = if state == ContainerState::Running {
        MetricStatus::Unavailable
    } else {
        MetricStatus::NotApplicable
    };
    let reason = reason.into();
    ContainerStatistics {
        sampled_at_unix_ms: None,
        cpu_percent: MetricValue::unavailable(status, reason.clone()),
        memory_used_bytes: MetricValue::unavailable(status, reason.clone()),
        memory_limit_bytes: MetricValue::unavailable(status, reason.clone()),
        memory_usage_percent: MetricValue::unavailable(status, reason),
    }
}

#[derive(Debug, Default, Deserialize)]
struct StatsProjection {
    #[serde(default)]
    read: Option<String>,
    #[serde(default)]
    cpu_stats: CpuStats,
    #[serde(default)]
    precpu_stats: CpuStats,
    #[serde(default)]
    memory_stats: MemoryStats,
}

#[derive(Debug, Default, Deserialize)]
struct CpuStats {
    #[serde(default)]
    cpu_usage: CpuUsage,
    #[serde(default)]
    system_cpu_usage: Option<u64>,
    #[serde(default)]
    online_cpus: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
struct CpuUsage {
    #[serde(default)]
    total_usage: Option<u64>,
    #[serde(default)]
    percpu_usage: Option<Vec<u64>>,
}

#[derive(Debug, Default, Deserialize)]
struct MemoryStats {
    #[serde(default)]
    usage: Option<u64>,
    #[serde(default)]
    limit: Option<u64>,
    #[serde(default)]
    stats: BTreeMap<String, u64>,
}

/// Apply one-shot Docker statistics without affecting other inventory fields.
pub fn apply_statistics(container: &mut ContainerRecord, bytes: &[u8]) {
    if container.state != ContainerState::Running {
        container.statistics = empty_statistics(container.state);
        return;
    }
    let projection: StatsProjection = match serde_json::from_slice(bytes) {
        Ok(projection) => projection,
        Err(_) => {
            container.statistics =
                unavailable_statistics(container.state, "Docker statistics have an invalid shape");
            return;
        }
    };
    let sampled_at_unix_ms = projection.read.as_deref().and_then(|value| {
        OffsetDateTime::parse(value, &Rfc3339)
            .ok()
            .and_then(|time| u64::try_from(time.unix_timestamp()).ok())
            .and_then(|seconds| seconds.checked_mul(1000))
    });
    let cpu_percent = calculate_container_cpu(&projection).map_or_else(
        |error| MetricValue::unavailable(MetricStatus::Unavailable, error),
        MetricValue::available,
    );
    let (memory_used_bytes, memory_limit_bytes, memory_usage_percent) =
        calculate_container_memory(&projection.memory_stats);
    container.statistics = ContainerStatistics {
        sampled_at_unix_ms,
        cpu_percent,
        memory_used_bytes,
        memory_limit_bytes,
        memory_usage_percent,
    };
}

fn calculate_container_cpu(projection: &StatsProjection) -> Result<f64, String> {
    let current_total = projection
        .cpu_stats
        .cpu_usage
        .total_usage
        .ok_or_else(|| "current container CPU total is missing".to_owned())?;
    let previous_total = projection
        .precpu_stats
        .cpu_usage
        .total_usage
        .ok_or_else(|| "previous container CPU total is missing".to_owned())?;
    let current_system = projection
        .cpu_stats
        .system_cpu_usage
        .ok_or_else(|| "current system CPU total is missing".to_owned())?;
    let previous_system = projection
        .precpu_stats
        .system_cpu_usage
        .ok_or_else(|| "previous system CPU total is missing".to_owned())?;
    let cpu_delta = current_total
        .checked_sub(previous_total)
        .filter(|delta| *delta > 0)
        .ok_or_else(|| "container CPU counters did not advance".to_owned())?;
    let system_delta = current_system
        .checked_sub(previous_system)
        .filter(|delta| *delta > 0)
        .ok_or_else(|| "system CPU counters did not advance".to_owned())?;
    let online_cpus = projection
        .cpu_stats
        .online_cpus
        .filter(|count| *count > 0)
        .or_else(|| {
            projection
                .cpu_stats
                .cpu_usage
                .percpu_usage
                .as_ref()
                .and_then(|values| u32::try_from(values.len()).ok())
                .filter(|count| *count > 0)
        })
        .or_else(|| {
            projection
                .precpu_stats
                .cpu_usage
                .percpu_usage
                .as_ref()
                .and_then(|values| u32::try_from(values.len()).ok())
                .filter(|count| *count > 0)
        })
        .ok_or_else(|| "container online CPU count is missing".to_owned())?;
    let percent = 100.0 * cpu_delta as f64 / system_delta as f64 * f64::from(online_cpus);
    if !percent.is_finite() || percent < 0.0 {
        return Err("container CPU utilization is invalid".to_owned());
    }
    Ok(percent)
}

fn calculate_container_memory(
    stats: &MemoryStats,
) -> (MetricValue<u64>, MetricValue<u64>, MetricValue<f64>) {
    let used = stats.usage.map(|usage| {
        let cache = stats
            .stats
            .get("total_inactive_file")
            .or_else(|| stats.stats.get("inactive_file"))
            .or_else(|| stats.stats.get("cache"))
            .copied()
            .unwrap_or(0);
        usage.saturating_sub(cache.min(usage))
    });
    let used_metric = used.map_or_else(
        || {
            MetricValue::unavailable(
                MetricStatus::Unavailable,
                "container memory usage is missing",
            )
        },
        MetricValue::available,
    );
    let limit = stats.limit.filter(|limit| *limit > 0);
    let limit_metric = limit.map_or_else(
        || {
            MetricValue::unavailable(
                MetricStatus::Unavailable,
                "container memory limit is missing or zero",
            )
        },
        MetricValue::available,
    );
    let percent_metric = match (used, limit) {
        (Some(used), Some(limit)) => MetricValue::available(100.0 * used as f64 / limit as f64),
        _ => MetricValue::unavailable(
            MetricStatus::Unavailable,
            "container memory percentage requires usage and a positive limit",
        ),
    };
    (used_metric, limit_metric, percent_metric)
}

/// Apply only health and start timing from a rich inspect response.
pub fn apply_inspect_projection(
    container: &mut ContainerRecord,
    bytes: &[u8],
    now_unix_ms: u64,
) -> Result<(), DockerClientError> {
    let projection: InspectProjection = serde_json::from_slice(bytes)
        .map_err(|_| DockerClientError::new("Docker inspect response has an invalid shape"))?;
    container.health = projection
        .state
        .health
        .map_or(ContainerHealth::None, |health| {
            match health.status.as_str() {
                "starting" => ContainerHealth::Starting,
                "healthy" => ContainerHealth::Healthy,
                "unhealthy" => ContainerHealth::Unhealthy,
                _ => ContainerHealth::Unknown,
            }
        });
    container.uptime_seconds = projection
        .state
        .started_at
        .as_deref()
        .and_then(|value| OffsetDateTime::parse(value, &Rfc3339).ok())
        .and_then(|started| {
            let started_ms = started.unix_timestamp_nanos() / 1_000_000;
            let now_ms = i128::from(now_unix_ms);
            if started_ms <= 0 || started_ms > now_ms + 5_000 {
                return None;
            }
            let uptime_ms = (now_ms - started_ms).max(0);
            u64::try_from(uptime_ms / 1000).ok()
        })
        .filter(|_| {
            matches!(
                container.state,
                ContainerState::Running | ContainerState::Paused | ContainerState::Restarting
            )
        });
    Ok(())
}

/// Validate IDs before they can be inserted into a fixed Docker path.
pub fn validate_container_id(id: &str) -> Result<(), DockerClientError> {
    if !(12..=64).contains(&id.len())
        || !id.chars().all(|ch| ch.is_ascii_hexdigit())
        || id.chars().any(|ch| ch.is_ascii_uppercase())
    {
        return Err(DockerClientError::new(
            "invalid Docker container identifier",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixListener;
    use tokio::task::JoinHandle;

    struct TestSocket(PathBuf);

    impl Drop for TestSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn socket_path(label: &str) -> PathBuf {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "moto-docker-client-{}-{id}-{label}.sock",
            std::process::id()
        ))
    }

    async fn mock_response(
        label: &str,
        expected_request: &'static str,
        status: u16,
        body: String,
        chunked: bool,
        delay: Duration,
    ) -> (TestSocket, JoinHandle<String>) {
        let path = socket_path(label);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("mock socket binds");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let mut buffer = vec![0_u8; 4096];
            let read = stream.read(&mut buffer).await.expect("read request");
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            assert!(
                request.starts_with(expected_request),
                "unexpected request: {request}"
            );
            tokio::time::sleep(delay).await;
            let headers = if chunked {
                format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                )
            } else {
                format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
            };
            stream.write_all(headers.as_bytes()).await.unwrap();
            if chunked {
                let midpoint = body.len() / 2;
                for chunk in [&body[..midpoint], &body[midpoint..]] {
                    stream
                        .write_all(format!("{:X}\r\n{}\r\n", chunk.len(), chunk).as_bytes())
                        .await
                        .unwrap();
                }
                stream.write_all(b"0\r\n\r\n").await.unwrap();
            } else {
                stream.write_all(body.as_bytes()).await.unwrap();
            }
            stream.shutdown().await.unwrap();
            request
        });
        (TestSocket(path), handle)
    }

    #[tokio::test]
    async fn supports_only_fixed_ping_list_inspect_and_stats_gets() {
        let id = "0123456789abcdef";
        let (socket, ping) = mock_response(
            "ping",
            "GET /v1.41/_ping HTTP/1.1",
            200,
            "OK".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .ping()
            .await
            .unwrap();
        ping.await.unwrap();

        let (socket, list) = mock_response(
            "list",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "[]".to_owned(),
            true,
            Duration::ZERO,
        )
        .await;
        assert_eq!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .unwrap(),
            b"[]"
        );
        list.await.unwrap();

        let (socket, inspect) = mock_response(
            "inspect",
            "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
            200,
            "{}".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .inspect(id)
            .await
            .unwrap();
        inspect.await.unwrap();

        let (socket, stats) = mock_response(
            "stats",
            "GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1",
            200,
            "{}".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .stats(id)
            .await
            .unwrap();
        stats.await.unwrap();
    }

    async fn mock_sequence(
        label: &str,
        responses: Vec<(&'static str, String)>,
    ) -> (TestSocket, JoinHandle<Vec<String>>) {
        let path = socket_path(label);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("mock Docker socket binds");
        let handle = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (expected, body) in responses {
                let (mut stream, _) = listener.accept().await.expect("accept Docker request");
                let mut buffer = vec![0_u8; 4096];
                let read = stream.read(&mut buffer).await.expect("read Docker request");
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                assert!(
                    request.starts_with(expected),
                    "unexpected request: {request}"
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
                requests.push(request);
            }
            requests
        });
        (TestSocket(path), handle)
    }

    #[tokio::test]
    async fn orchestration_is_disabled_unsupported_or_unavailable_without_retrying() {
        let disabled = DockerConfig {
            socket_path: socket_path("disabled-no-io"),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&disabled, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Disabled);

        let unsupported = DockerConfig {
            enabled: true,
            socket_path: socket_path("unsupported-no-io"),
            ..DockerConfig::default()
        };
        let snapshot =
            collect_containers_at(&unsupported, CollectionEnvironment::Container, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Unsupported);

        let snapshot = collect_containers_at(&unsupported, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Unavailable);
        assert!(snapshot.containers.is_empty());
    }

    #[tokio::test]
    async fn mock_daemon_supports_inventory_enrichment_and_recovery() {
        let unavailable_config = DockerConfig {
            enabled: true,
            socket_path: socket_path("recovery"),
            ..DockerConfig::default()
        };
        let first =
            collect_containers_at(&unavailable_config, CollectionEnvironment::Host, 1).await;
        assert_eq!(first.docker.status, DockerStatus::Unavailable);

        let path = unavailable_config.socket_path.clone();
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = tokio::spawn(async move {
            for (expected, body) in [
                ("GET /v1.41/_ping HTTP/1.1", "OK"),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", "[]"),
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0_u8; 2048];
                let read = stream.read(&mut buffer).await.unwrap();
                assert!(String::from_utf8_lossy(&buffer[..read]).starts_with(expected));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });
        let recovered =
            collect_containers_at(&unavailable_config, CollectionEnvironment::Host, 2).await;
        assert_eq!(recovered.docker.status, DockerStatus::Available);
        assert!(recovered.containers.is_empty());
        server.await.unwrap();
        let _ = std::fs::remove_file(&path);

        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/shared-postgres"],
            "Image": "postgres:18",
            "Created": 100,
            "State": "running",
            "Labels": { "devcontainer.local_folder": "/secret/workspace" }
        }])
        .to_string();
        let inspect = serde_json::json!({
            "State": {
                "StartedAt": "1970-01-01T00:16:40Z",
                "Health": { "Status": "healthy" }
            },
            "Config": { "Env": ["SECRET=DO-NOT-EXPOSE"] },
            "Mounts": [{ "Source": "/secret/mount" }]
        })
        .to_string();
        let (socket, server) = mock_sequence(
            "full-inventory",
            vec![
                ("GET /v1.41/_ping HTTP/1.1", "OK".to_owned()),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", list),
                (
                    "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
                    inspect,
                ),
                (
                    "GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1",
                    String::from_utf8(valid_stats()).unwrap(),
                ),
            ],
        )
        .await;
        let config = DockerConfig {
            enabled: true,
            shared_services: vec![SharedServiceMapping {
                name: "shared-postgres".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::PostgreSql,
            }],
            socket_path: socket.0.clone(),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&config, CollectionEnvironment::Host, 1_100_000).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Available);
        assert_eq!(snapshot.containers.len(), 1);
        let container = &snapshot.containers[0];
        assert_eq!(container.health, ContainerHealth::Healthy);
        assert_eq!(container.uptime_seconds, Some(100));
        assert_eq!(container.statistics.cpu_percent.value, Some(160.0));
        assert!(container.devcontainer);
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 4);
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("DO-NOT-EXPOSE"));
        assert!(!encoded.contains("/secret/mount"));
        assert!(!encoded.contains("/secret/workspace"));
    }

    #[tokio::test]
    async fn enrichment_timeout_preserves_inventory_and_marks_truncation() {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/slow"],
            "Image": "fixture",
            "Created": 100,
            "State": "running",
            "Labels": {}
        }])
        .to_string();
        let path = socket_path("slow-enrichment");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = tokio::spawn(async move {
            for (expected, body, delay) in [
                ("GET /v1.41/_ping HTTP/1.1", "OK".to_owned(), 0),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", list, 0),
                (
                    "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
                    "{\"State\":{}}".to_owned(),
                    200,
                ),
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0_u8; 2048];
                let read = stream.read(&mut buffer).await.unwrap();
                assert!(String::from_utf8_lossy(&buffer[..read]).starts_with(expected));
                tokio::time::sleep(Duration::from_millis(delay)).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        let config = DockerConfig {
            enabled: true,
            timeout: Duration::from_millis(30),
            socket_path: path.clone(),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&config, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Available);
        assert_eq!(snapshot.containers.len(), 1);
        assert!(snapshot.truncated);
        assert_eq!(
            snapshot.containers[0].statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        server.abort();
        let _ = std::fs::remove_file(path);
    }

    fn running_record() -> ContainerRecord {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/stats-test"],
            "Image": "fixture",
            "Created": 100,
            "State": "running",
            "Labels": {}
        }]);
        parse_inventory(&serde_json::to_vec(&list).unwrap(), &[])
            .unwrap()
            .remove(0)
    }

    fn valid_stats() -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "read": "2023-05-18T14:00:00.000000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 2000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 20000,
                "online_cpus": 16
            },
            "precpu_stats": {
                "cpu_usage": { "total_usage": 1000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 10000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        }))
        .unwrap()
    }

    #[test]
    fn calculates_multicore_cpu_and_cgroup_memory_with_sample_time() {
        let mut container = running_record();
        apply_statistics(&mut container, &valid_stats());
        assert_eq!(container.statistics.cpu_percent.value, Some(160.0));
        assert_eq!(container.statistics.memory_used_bytes.value, Some(750));
        assert_eq!(container.statistics.memory_limit_bytes.value, Some(2000));
        assert_eq!(container.statistics.memory_usage_percent.value, Some(37.5));
        assert!(container.statistics.sampled_at_unix_ms.is_some());
    }

    #[test]
    fn stats_fail_independently_and_preserve_memory_when_cpu_is_invalid() {
        let mut first = running_record();
        apply_statistics(&mut first, &valid_stats());
        let mut second = running_record();
        apply_statistics(&mut second, b"not-json");
        assert_eq!(first.statistics.cpu_percent.value, Some(160.0));
        assert_eq!(
            second.statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        assert_eq!(
            second.statistics.memory_used_bytes.status,
            MetricStatus::Unavailable
        );

        let invalid_cpu: serde_json::Value = serde_json::from_slice(&valid_stats()).unwrap();
        let mut value = invalid_cpu;
        value["cpu_stats"]["cpu_usage"]["total_usage"] = serde_json::json!(1000);
        value["memory_stats"]["limit"] = serde_json::json!(0);
        value["memory_stats"]["stats"] = serde_json::json!({ "inactive_file": 5000 });
        apply_statistics(&mut second, &serde_json::to_vec(&value).unwrap());
        assert_eq!(
            second.statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        // Cache greater than usage is clamped rather than underflowing.
        assert_eq!(second.statistics.memory_used_bytes.value, Some(0));
        assert_eq!(
            second.statistics.memory_limit_bytes.status,
            MetricStatus::Unavailable
        );
        assert_eq!(
            second.statistics.memory_usage_percent.status,
            MetricStatus::Unavailable
        );
    }

    #[test]
    fn stopped_containers_do_not_report_usage() {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/stopped"],
            "Image": "fixture",
            "Created": 100,
            "State": "exited",
            "Labels": {}
        }]);
        let mut container = parse_inventory(&serde_json::to_vec(&list).unwrap(), &[])
            .unwrap()
            .remove(0);
        apply_statistics(&mut container, &valid_stats());
        assert_eq!(
            container.statistics.cpu_percent.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(
            container.statistics.memory_used_bytes.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(container.statistics.sampled_at_unix_ms, None);
    }

    #[test]
    fn inventory_and_inspect_are_normalized_and_sensitive_metadata_is_dropped() {
        let mappings = vec![
            SharedServiceMapping {
                name: "shared-postgres".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::PostgreSql,
            },
            SharedServiceMapping {
                name: "cache".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::Redis,
            },
        ];
        let list = serde_json::json!([
            {
                "Id": "0123456789abcdef",
                "Names": ["/shared-postgres"],
                "Image": "postgres:18",
                "Created": 100,
                "State": "running",
                "Labels": {
                    "devcontainer.local_folder": "/secret/workspace",
                    "arbitrary": "SECRET-LABEL-VALUE"
                }
            },
            {
                "Id": "fedcba9876543210",
                "Names": ["/cache"],
                "Image": "redis:8",
                "Created": 200,
                "State": "exited",
                "Labels": {}
            },
            {
                "Id": "aaaaaaaaaaaaaaaa",
                "Names": ["/shared-postgres-child"],
                "Image": "custom",
                "Created": 300,
                "State": "paused",
                "Labels": {}
            },
            {
                "Id": "bbbbbbbbbbbbbbbb",
                "Names": [],
                "Image": "unknown",
                "Created": 400,
                "State": "future-state",
                "Labels": {}
            }
        ]);
        let mut containers =
            parse_inventory(&serde_json::to_vec(&list).unwrap(), &mappings).unwrap();
        assert_eq!(containers.len(), 4);
        assert_eq!(containers[0].name, "shared-postgres");
        assert_eq!(containers[0].state, ContainerState::Running);
        assert!(containers[0].devcontainer);
        assert_eq!(
            containers[0].shared_service,
            Some(moto_dev_center_core::SharedServiceKind::PostgreSql)
        );
        assert_eq!(containers[0].created_at_unix_ms, Some(100_000));
        assert_eq!(
            containers[1].statistics.cpu_percent.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(containers[2].shared_service, None);
        assert_eq!(containers[3].state, ContainerState::Unknown);
        assert_eq!(containers[3].name, "bbbbbbbbbbbb");

        let inspect = serde_json::json!({
            "State": {
                "StartedAt": "1970-01-01T00:16:40Z",
                "Health": { "Status": "healthy" }
            },
            "Config": { "Env": ["PASSWORD=SECRET-INSPECT-VALUE"] },
            "Mounts": [{ "Source": "/secret/mount", "Contents": "SECRET-MOUNT-CONTENT" }]
        });
        apply_inspect_projection(
            &mut containers[0],
            &serde_json::to_vec(&inspect).unwrap(),
            1_100_000,
        )
        .unwrap();
        assert_eq!(containers[0].health, ContainerHealth::Healthy);
        assert_eq!(containers[0].uptime_seconds, Some(100));

        let no_health = serde_json::json!({
            "State": { "StartedAt": "2999-01-01T00:00:00Z" }
        });
        apply_inspect_projection(
            &mut containers[0],
            &serde_json::to_vec(&no_health).unwrap(),
            1_100_000,
        )
        .unwrap();
        assert_eq!(containers[0].health, ContainerHealth::None);
        assert_eq!(containers[0].uptime_seconds, None);

        let encoded = serde_json::to_string(&containers).unwrap();
        for forbidden in [
            "SECRET-LABEL-VALUE",
            "SECRET-INSPECT-VALUE",
            "SECRET-MOUNT-CONTENT",
            "/secret/workspace",
            "/secret/mount",
            "Labels",
            "Mounts",
            "Env",
        ] {
            assert!(!encoded.contains(forbidden));
        }
    }

    #[tokio::test]
    async fn rejects_invalid_ids_without_opening_a_socket() {
        let client = DockerClient::new(socket_path("invalid-id"), Duration::from_secs(1));
        for id in [
            "short",
            "0123456789ABCD",
            "../0123456789ab",
            "0123456789ab/",
        ] {
            assert!(client.inspect(id).await.is_err());
            assert!(client.stats(id).await.is_err());
        }
    }

    #[tokio::test]
    async fn rejects_status_malformed_json_timeout_oversize_and_refusal() {
        let (socket, server) = mock_response(
            "status",
            "GET /v1.41/_ping HTTP/1.1",
            500,
            "secret daemon detail".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        let error = DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .ping()
            .await
            .expect_err("non-200 fails");
        assert_eq!(error.to_string(), "Docker returned HTTP 500");
        assert!(!error.to_string().contains("secret"));
        server.await.unwrap();

        let (socket, server) = mock_response(
            "malformed",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "not-json".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .is_err()
        );
        server.await.unwrap();

        let (socket, server) = mock_response(
            "timeout",
            "GET /v1.41/_ping HTTP/1.1",
            200,
            "OK".to_owned(),
            false,
            Duration::from_millis(200),
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_millis(10))
                .ping()
                .await
                .is_err()
        );
        server.abort();

        let (socket, server) = mock_response(
            "oversize",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "x".repeat(MAX_DOCKER_RESPONSE_BYTES + 1),
            false,
            Duration::ZERO,
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .is_err()
        );
        server.abort();

        let error = DockerClient::new(socket_path("refused"), Duration::from_millis(20))
            .list()
            .await
            .expect_err("missing socket fails");
        assert_eq!(error.to_string(), "Docker request failed");
    }
}

//! Fixed read-only Docker API v1.41 access and restricted bridge primitives.
//!
//! Only fixed newline-free GET operations are constructible: ping, full list,
//! limited inspect state, and one-shot statistics. No arbitrary path, query,
//! method, body, redirect, or forwarding behavior is accepted.

use std::collections::BTreeSet;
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
    CollectionEnvironment, ContainerHealth, ContainerPort, ContainerRecord, ContainerSnapshot,
    ContainerState, ContainerStatistics, DockerAvailability, DockerStatus,
    MAX_DOCKER_CONTAINER_PORTS, MetricStatus, MetricValue, PortProtocol, SharedServiceKind,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::net::UnixStream;
use tokio::time::{Instant, timeout};
use tower::Service;

pub mod bridge;

pub use bridge::{
    BridgeAccess, BridgeError, SNAPSHOT_FILE_NAME, read_validated_snapshot,
    validate_publisher_directory, validate_reader_directory, write_snapshot_atomic,
};

/// Maximum accepted body from any single Docker API operation.
pub const MAX_DOCKER_RESPONSE_BYTES: usize = 1024 * 1024;
/// Maximum containers returned before optional enrichment and protocol trimming.
pub const MAX_DOCKER_CONTAINERS: usize = 100;
/// Maximum concurrent inspect/statistics requests.
pub const DOCKER_REQUEST_CONCURRENCY: usize = 4;
/// Bounded delay between the two non-streaming statistics samples.
const DOCKER_STATS_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
/// Fixed production Docker API socket; no environment override is supported.
pub const DOCKER_SOCKET_PATH: &str = "/var/run/docker.sock";
/// Default total Docker collection deadline in milliseconds.
pub const DEFAULT_DOCKER_TIMEOUT_MS: u64 = 750;
/// Maximum total Docker collection deadline in milliseconds.
pub const MAX_DOCKER_TIMEOUT_MS: u64 = 1500;
const DOCKER_API_PREFIX: &str = "/v1.41";

/// Exact configured shared-service mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedServiceMapping {
    /// Exact normalized Docker container name.
    pub name: String,
    /// Explicit service classification.
    pub kind: SharedServiceKind,
}

/// Validated settings for one fixed read-only Docker collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerCollectSettings {
    /// Whether collection is explicitly enabled.
    pub enabled: bool,
    /// Exact shared-service mappings.
    pub shared_services: Vec<SharedServiceMapping>,
    /// Total collection deadline.
    pub timeout: Duration,
    /// Fixed production path or directly injected test mock path.
    pub socket_path: PathBuf,
}

impl Default for DockerCollectSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            shared_services: Vec::new(),
            timeout: Duration::from_millis(DEFAULT_DOCKER_TIMEOUT_MS),
            socket_path: PathBuf::from(DOCKER_SOCKET_PATH),
        }
    }
}

/// Parse exact shared-service mappings from a comma-separated value.
pub fn parse_shared_services(
    value: Option<&str>,
    env_name: &str,
) -> Result<Vec<SharedServiceMapping>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut mappings: Vec<SharedServiceMapping> = Vec::new();
    for raw in value.split(',') {
        let entry = raw.trim();
        let Some((name, raw_kind)) = entry.split_once('=') else {
            return Err(format!(
                "{env_name} entries must use name=kind, got {entry:?}"
            ));
        };
        let valid_name = !name.is_empty()
            && name
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'));
        if !valid_name {
            return Err(format!(
                "{env_name} contains invalid container name {name:?}"
            ));
        }
        let kind = match raw_kind {
            "postgresql" => SharedServiceKind::PostgreSql,
            "redis" => SharedServiceKind::Redis,
            "other" => SharedServiceKind::Other,
            _ => {
                return Err(format!(
                    "{env_name} contains unsupported service kind {raw_kind:?}"
                ));
            }
        };
        if mappings.iter().any(|mapping| mapping.name == name) {
            return Err(format!(
                "{env_name} contains duplicate container name {name:?}"
            ));
        }
        mappings.push(SharedServiceMapping {
            name: name.to_owned(),
            kind,
        });
    }
    Ok(mappings)
}

/// Sanitized error from the fixed Docker API boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerClientError {
    message: String,
}

impl DockerClientError {
    pub fn new(message: impl Into<String>) -> Self {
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

/// Fixed Docker operations; no arbitrary request path, query, or method is accepted.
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
        debug_assert!(path.starts_with("/v1.41/"));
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
pub async fn collect_containers(settings: &DockerCollectSettings) -> ContainerSnapshot {
    let environment = detect_current_environment();
    let mut snapshot = collect_containers_at(settings, environment, 0).await;
    snapshot.collected_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    snapshot
}

/// Detect whether this process runs inside a standard container marker.
pub fn detect_current_environment() -> CollectionEnvironment {
    if std::path::Path::new("/.dockerenv").exists()
        || std::path::Path::new("/run/.containerenv").exists()
        || std::fs::read_to_string("/proc/1/cgroup").is_ok_and(|contents| {
            contents.contains("docker")
                || contents.contains("containerd")
                || contents.contains("kubepods")
                || contents.contains("lxc")
        })
    {
        CollectionEnvironment::Container
    } else {
        CollectionEnvironment::Host
    }
}

/// Collect Docker inventory with explicit provenance and clock for deterministic tests.
pub async fn collect_containers_at(
    settings: &DockerCollectSettings,
    environment: CollectionEnvironment,
    now_unix_ms: u64,
) -> ContainerSnapshot {
    if !settings.enabled {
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
            "Docker monitoring is supported only by the native host publisher",
        );
    }

    let started = Instant::now();
    let client = DockerClient::new(settings.socket_path.clone(), settings.timeout);
    match timeout(settings.timeout, client.ping()).await {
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
    let remaining = settings.timeout.saturating_sub(started.elapsed());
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
    let (mut containers, mut truncated) =
        match parse_inventory_outcome(&listed, &settings.shared_services) {
            Ok(value) => value,
            Err(error) => return unavailable_snapshot(environment, now_unix_ms, error),
        };
    containers.sort_by(|left, right| (&left.name, &left.id).cmp(&(&right.name, &right.id)));
    if containers.len() > MAX_DOCKER_CONTAINERS {
        truncated = true;
        containers.truncate(MAX_DOCKER_CONTAINERS);
    }

    let remaining = settings.timeout.saturating_sub(started.elapsed());
    let mut first_samples: Vec<Option<Vec<u8>>> = vec![None; containers.len()];
    let first_phase =
        futures_util::stream::iter(containers.iter_mut().zip(first_samples.iter_mut()))
            .for_each_concurrent(DOCKER_REQUEST_CONCURRENCY, |(container, sample)| async {
                if let Ok(bytes) = client.inspect(&container.id).await {
                    let _ = apply_inspect_projection(container, &bytes, now_unix_ms);
                }
                if container.state == ContainerState::Running {
                    match client.stats(&container.id).await {
                        Ok(bytes) => {
                            *sample = Some(bytes);
                        }
                        Err(_) => {
                            container.statistics = unavailable_statistics(
                                container.state,
                                "container statistics request failed",
                            );
                        }
                    }
                }
            });
    let phase_timed_out = timeout(remaining, first_phase).await.is_err();
    if phase_timed_out {
        truncated = true;
    }

    let has_first_sample = containers
        .iter()
        .zip(first_samples.iter())
        .any(|(container, sample)| container.state == ContainerState::Running && sample.is_some());
    if has_first_sample {
        let remaining = if phase_timed_out {
            Duration::ZERO
        } else {
            settings.timeout.saturating_sub(started.elapsed())
        };
        let sample_delay = DOCKER_STATS_SAMPLE_INTERVAL.min(remaining / 2);
        if !sample_delay.is_zero() {
            tokio::time::sleep(sample_delay).await;
        }
        let remaining = if phase_timed_out {
            Duration::ZERO
        } else {
            settings.timeout.saturating_sub(started.elapsed())
        };
        for (container, sample) in containers.iter_mut().zip(first_samples.iter()) {
            if container.state == ContainerState::Running && sample.is_some() {
                container.statistics = unavailable_statistics(
                    container.state,
                    "container statistics collection deadline exceeded",
                );
            }
        }
        if remaining.is_zero() {
            truncated = true;
        } else {
            let second_phase =
                futures_util::stream::iter(containers.iter_mut().zip(first_samples.iter()))
                    .for_each_concurrent(DOCKER_REQUEST_CONCURRENCY, |(container, first)| async {
                        let Some(first_bytes) = first else {
                            return;
                        };
                        if container.state != ContainerState::Running {
                            return;
                        }
                        match client.stats(&container.id).await {
                            Ok(second_bytes) => {
                                apply_statistics_two_samples(container, first_bytes, &second_bytes);
                            }
                            Err(_) => {
                                container.statistics = unavailable_statistics(
                                    container.state,
                                    "container statistics request failed",
                                );
                            }
                        }
                    });
            if timeout(remaining, second_phase).await.is_err() {
                truncated = true;
            }
        }
    }

    let (running_count, stopped_count) = running_stopped_counts(&containers);
    ContainerSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment,
        docker: DockerAvailability {
            status: DockerStatus::Available,
            reason: None,
        },
        containers,
        running_count: Some(running_count),
        stopped_count: Some(stopped_count),
        truncated,
    }
}

/// Count running and non-running containers from an allowlisted inventory.
#[must_use]
pub fn running_stopped_counts(containers: &[ContainerRecord]) -> (u32, u32) {
    let mut running = 0_u32;
    let mut stopped = 0_u32;
    for container in containers {
        if container.state == ContainerState::Running {
            running = running.saturating_add(1);
        } else {
            stopped = stopped.saturating_add(1);
        }
    }
    (running, stopped)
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
        running_count: None,
        stopped_count: None,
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
        running_count: None,
        stopped_count: None,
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
    labels: std::collections::BTreeMap<String, String>,
    #[serde(rename = "Ports", default)]
    ports: Vec<DockerPortEntry>,
}

#[derive(Debug, Deserialize)]
struct DockerPortEntry {
    #[serde(rename = "PrivatePort", default)]
    private_port: u16,
    #[serde(rename = "PublicPort", default)]
    public_port: Option<u16>,
    #[serde(rename = "Type", default)]
    kind: String,
    // `IP` is intentionally not deserialized: host bind addresses are never retained.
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
    parse_inventory_outcome(bytes, shared_services).map(|(containers, _)| containers)
}

/// Reduce a Docker list response and report whether bounded port data was truncated.
pub fn parse_inventory_outcome(
    bytes: &[u8],
    shared_services: &[SharedServiceMapping],
) -> Result<(Vec<ContainerRecord>, bool), DockerClientError> {
    let entries: Vec<DockerListEntry> = serde_json::from_slice(bytes)
        .map_err(|_| DockerClientError::new("Docker inventory has an invalid shape"))?;
    let mut truncated = false;
    let containers = entries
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
            let (ports, ports_truncated) = project_ports(entry.ports);
            truncated |= ports_truncated;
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
                ports: Some(ports),
                statistics: empty_statistics(state),
            })
        })
        .collect::<Result<Vec<_>, DockerClientError>>()?;
    Ok((containers, truncated))
}

fn project_ports(entries: Vec<DockerPortEntry>) -> (Vec<ContainerPort>, bool) {
    let mut unique = BTreeSet::new();
    let mut invalid = false;
    for entry in entries {
        let protocol = match entry.kind.as_str() {
            "tcp" => PortProtocol::Tcp,
            "udp" => PortProtocol::Udp,
            "sctp" => PortProtocol::Sctp,
            _ => {
                invalid = true;
                continue;
            }
        };
        if entry.private_port == 0 || entry.public_port == Some(0) {
            invalid = true;
            continue;
        }
        unique.insert(ContainerPort {
            container_port: entry.private_port,
            protocol,
            host_port: entry.public_port,
        });
    }
    let truncated = invalid || unique.len() > MAX_DOCKER_CONTAINER_PORTS;
    let ports = unique
        .into_iter()
        .take(MAX_DOCKER_CONTAINER_PORTS)
        .collect();
    (ports, truncated)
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

/// Build unavailable metrics for a container state.
pub fn empty_statistics(state: ContainerState) -> ContainerStatistics {
    let reason = if state == ContainerState::Running {
        "container statistics were not collected"
    } else {
        "container is not running"
    };
    unavailable_statistics(state, reason)
}

/// Build unavailable/not-applicable metrics for a container state.
pub fn unavailable_statistics(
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
    stats: std::collections::BTreeMap<String, u64>,
}

fn parse_stats_projection(bytes: &[u8]) -> Result<StatsProjection, String> {
    serde_json::from_slice(bytes).map_err(|_| "Docker statistics have an invalid shape".to_owned())
}

fn parse_stats_timestamp(value: Option<&str>) -> Option<u64> {
    value.and_then(|value| {
        OffsetDateTime::parse(value, &Rfc3339)
            .ok()
            .and_then(|time| u64::try_from(time.unix_timestamp()).ok())
            .and_then(|seconds| seconds.checked_mul(1000))
    })
}

/// Apply legacy single-response Docker statistics using precpu_stats.
pub fn apply_statistics(container: &mut ContainerRecord, bytes: &[u8]) {
    if container.state != ContainerState::Running {
        container.statistics = empty_statistics(container.state);
        return;
    }
    let projection = match parse_stats_projection(bytes) {
        Ok(projection) => projection,
        Err(reason) => {
            container.statistics = unavailable_statistics(container.state, reason);
            return;
        }
    };
    fill_statistics(
        container,
        &projection.precpu_stats,
        &projection.cpu_stats,
        &projection.memory_stats,
        parse_stats_timestamp(projection.read.as_deref()),
    );
}

/// Apply two non-streaming Docker statistics samples. CPU is calculated from
/// the successive cpu_stats samples, independent of precpu_stats.
pub fn apply_statistics_two_samples(
    container: &mut ContainerRecord,
    first_bytes: &[u8],
    second_bytes: &[u8],
) {
    if container.state != ContainerState::Running {
        container.statistics = empty_statistics(container.state);
        return;
    }
    let first = match parse_stats_projection(first_bytes) {
        Ok(projection) => projection,
        Err(reason) => {
            container.statistics = unavailable_statistics(container.state, reason);
            return;
        }
    };
    let second = match parse_stats_projection(second_bytes) {
        Ok(projection) => projection,
        Err(reason) => {
            container.statistics = unavailable_statistics(container.state, reason);
            return;
        }
    };
    let sampled_at = parse_stats_timestamp(second.read.as_deref())
        .or_else(|| parse_stats_timestamp(first.read.as_deref()));
    fill_statistics(
        container,
        &first.cpu_stats,
        &second.cpu_stats,
        &second.memory_stats,
        sampled_at,
    );
}

fn fill_statistics(
    container: &mut ContainerRecord,
    previous: &CpuStats,
    current: &CpuStats,
    memory: &MemoryStats,
    sampled_at_unix_ms: Option<u64>,
) {
    let cpu_percent = calculate_container_cpu(previous, current).map_or_else(
        |error| MetricValue::unavailable(MetricStatus::Unavailable, error),
        MetricValue::available,
    );
    let (memory_used_bytes, memory_limit_bytes, memory_usage_percent) =
        calculate_container_memory(memory);
    container.statistics = ContainerStatistics {
        sampled_at_unix_ms,
        cpu_percent,
        memory_used_bytes,
        memory_limit_bytes,
        memory_usage_percent,
    };
}

fn calculate_container_cpu(previous: &CpuStats, current: &CpuStats) -> Result<f64, String> {
    let current_total = current
        .cpu_usage
        .total_usage
        .ok_or_else(|| "current container CPU total is missing".to_owned())?;
    let previous_total = previous
        .cpu_usage
        .total_usage
        .ok_or_else(|| "previous container CPU total is missing".to_owned())?;
    let current_system = current
        .system_cpu_usage
        .ok_or_else(|| "current system CPU total is missing".to_owned())?;
    let previous_system = previous
        .system_cpu_usage
        .ok_or_else(|| "previous system CPU total is missing".to_owned())?;
    // A zero delta with advancing system counters is genuine 0% CPU, not
    // unavailable. Only counter regression is rejected.
    let cpu_delta = current_total
        .checked_sub(previous_total)
        .ok_or_else(|| "container CPU counters did not advance".to_owned())?;
    let system_delta = current_system
        .checked_sub(previous_system)
        .filter(|delta| *delta > 0)
        .ok_or_else(|| "system CPU counters did not advance".to_owned())?;
    let online_cpus = current
        .online_cpus
        .filter(|count| *count > 0)
        .or_else(|| {
            current
                .cpu_usage
                .percpu_usage
                .as_ref()
                .and_then(|values| u32::try_from(values.len()).ok())
                .filter(|count| *count > 0)
        })
        .or_else(|| {
            previous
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
    async fn supports_only_fixed_ping_list_inspect_and_stats_get_exact_paths() {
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

    #[tokio::test]
    async fn rejects_redirects_and_non_200_statuses() {
        let (socket, server) = mock_response(
            "redirect",
            "GET /v1.41/_ping HTTP/1.1",
            302,
            "Location: http://example.invalid/secret\r\n".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        let error = DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .ping()
            .await
            .expect_err("redirects must not be followed");
        assert_eq!(error.to_string(), "Docker returned HTTP 302");
        server.await.unwrap();
    }
}

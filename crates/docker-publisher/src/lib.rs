//! Dedicated Docker metadata publisher with fixed read-only API access.

use std::env;
use std::ffi::CString;
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES, DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS,
    DEFAULT_DOCKER_PUBLISH_INTERVAL_SECS, DOCKER_METADATA_SCHEMA_VERSION, DockerMetadataFile,
    DockerStatus, MAX_DOCKER_METADATA_MAX_FILE_BYTES, MAX_DOCKER_PUBLISH_INTERVAL_SECS,
    MIN_DOCKER_PUBLISH_INTERVAL_SECS, MetricStatus, sanitize_docker_reason,
};
use moto_dev_center_docker::{
    DOCKER_SOCKET_PATH, DockerCollectSettings, SharedServiceMapping, bridge::effective_uid,
    bridge::write_snapshot_atomic, collect_containers_at, detect_current_environment,
    parse_shared_services,
};

pub mod isolation;
pub mod logging;

/// Environment variable configuring the bridge output directory.
pub const DOCKER_METADATA_DIR_ENV: &str = "MOTO_DOCKER_METADATA_DIR";
/// Environment variable configuring optional bridge group GID/name.
pub const DOCKER_METADATA_GROUP_ENV: &str = "MOTO_DOCKER_METADATA_GROUP";
/// Environment variable configuring publish refresh interval in seconds.
pub const PUBLISH_INTERVAL_ENV: &str = "MOTO_DOCKER_PUBLISH_INTERVAL_SECS";
/// Environment variable overriding maximum snapshot bytes.
pub const MAX_FILE_BYTES_ENV: &str = "MOTO_DOCKER_METADATA_MAX_FILE_BYTES";
/// Environment variable overriding total Docker collection timeout in milliseconds.
pub const DOCKER_TIMEOUT_MS_ENV: &str = "MOTO_DOCKER_TIMEOUT_MS";
/// Environment variable mapping exact container names to shared-service kinds.
pub const DOCKER_SHARED_SERVICES_ENV: &str = "MOTO_DOCKER_SHARED_SERVICES";
/// Environment variable requiring startup least-privilege isolation.
pub const REQUIRE_ISOLATION_ENV: &str = isolation::REQUIRE_ISOLATION_ENV;

/// Publisher configuration error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    message: String,
}

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// Validated Docker publisher configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublisherConfig {
    /// Bridge output directory.
    pub bridge_dir: PathBuf,
    /// Optional bridge group GID for production group mode.
    pub bridge_group_gid: Option<u32>,
    /// Expected bridge owner UID (current effective UID).
    pub owner_uid: u32,
    /// Publish refresh interval.
    pub publish_interval: Duration,
    /// Total Docker collection deadline.
    pub timeout: Duration,
    /// Maximum snapshot file size.
    pub max_file_bytes: usize,
    /// Exact shared-service mappings.
    pub shared_services: Vec<SharedServiceMapping>,
    /// Fixed production socket path or directly injected test mock path.
    pub socket_path: PathBuf,
    /// Whether production startup least-privilege isolation is required.
    pub require_isolation: bool,
}

impl PublisherConfig {
    /// Load and validate publisher configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Load configuration from a lookup callback (used by tests).
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let bridge_dir_raw = lookup(DOCKER_METADATA_DIR_ENV)
            .ok_or_else(|| ConfigError::new(format!("{DOCKER_METADATA_DIR_ENV} is required")))?;
        let bridge_dir =
            parse_absolute_path(Some(bridge_dir_raw.as_str()), DOCKER_METADATA_DIR_ENV)?
                .ok_or_else(|| {
                    ConfigError::new(format!("{DOCKER_METADATA_DIR_ENV} is required"))
                })?;
        if bridge_dir.starts_with("/home") || bridge_dir.starts_with("/srv/pi") {
            return Err(ConfigError::new(format!(
                "{DOCKER_METADATA_DIR_ENV} must be outside /home and /srv/pi"
            )));
        }
        let bridge_group_gid = parse_optional_gid(
            lookup(DOCKER_METADATA_GROUP_ENV).as_deref(),
            DOCKER_METADATA_GROUP_ENV,
        )?;
        let publish_interval_secs = parse_positive_u64(
            lookup(PUBLISH_INTERVAL_ENV).as_deref(),
            PUBLISH_INTERVAL_ENV,
            DEFAULT_DOCKER_PUBLISH_INTERVAL_SECS,
        )?;
        if !(MIN_DOCKER_PUBLISH_INTERVAL_SECS..=MAX_DOCKER_PUBLISH_INTERVAL_SECS)
            .contains(&publish_interval_secs)
        {
            return Err(ConfigError::new(format!(
                "{PUBLISH_INTERVAL_ENV} must be between {MIN_DOCKER_PUBLISH_INTERVAL_SECS} and {MAX_DOCKER_PUBLISH_INTERVAL_SECS}"
            )));
        }
        let timeout_ms = parse_positive_u64(
            lookup(DOCKER_TIMEOUT_MS_ENV).as_deref(),
            DOCKER_TIMEOUT_MS_ENV,
            moto_dev_center_docker::DEFAULT_DOCKER_TIMEOUT_MS,
        )?;
        if timeout_ms > moto_dev_center_docker::MAX_DOCKER_TIMEOUT_MS {
            return Err(ConfigError::new(format!(
                "{DOCKER_TIMEOUT_MS_ENV} must not exceed {}",
                moto_dev_center_docker::MAX_DOCKER_TIMEOUT_MS
            )));
        }
        let max_file_bytes = match lookup(MAX_FILE_BYTES_ENV).as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                let value = raw.trim().parse::<usize>().map_err(|_| {
                    ConfigError::new(format!(
                        "{MAX_FILE_BYTES_ENV} must be a positive integer, got {raw:?}"
                    ))
                })?;
                if value == 0 {
                    return Err(ConfigError::new(format!(
                        "{MAX_FILE_BYTES_ENV} must be greater than zero"
                    )));
                }
                value
            }
            _ => DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES,
        };
        if max_file_bytes > MAX_DOCKER_METADATA_MAX_FILE_BYTES {
            return Err(ConfigError::new(format!(
                "{MAX_FILE_BYTES_ENV} must not exceed {MAX_DOCKER_METADATA_MAX_FILE_BYTES}"
            )));
        }
        let shared_services = parse_shared_services(
            lookup(DOCKER_SHARED_SERVICES_ENV).as_deref(),
            DOCKER_SHARED_SERVICES_ENV,
        )
        .map_err(ConfigError::new)?;
        let require_isolation = parse_bool_flag(
            lookup(REQUIRE_ISOLATION_ENV).as_deref(),
            REQUIRE_ISOLATION_ENV,
        )?;
        Ok(Self {
            bridge_dir,
            bridge_group_gid,
            owner_uid: effective_uid(),
            publish_interval: Duration::from_secs(publish_interval_secs),
            timeout: Duration::from_millis(timeout_ms),
            max_file_bytes,
            shared_services,
            socket_path: PathBuf::from(DOCKER_SOCKET_PATH),
            require_isolation,
        })
    }

    /// Build collection settings from publisher configuration.
    #[must_use]
    pub fn collection_settings(&self) -> DockerCollectSettings {
        DockerCollectSettings {
            enabled: true,
            shared_services: self.shared_services.clone(),
            timeout: self.timeout,
            socket_path: self.socket_path.clone(),
        }
    }
}

fn parse_absolute_path(
    value: Option<&str>,
    env_name: &str,
) -> Result<Option<PathBuf>, ConfigError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.contains('\0') {
        return Err(ConfigError::new(format!(
            "{env_name} must not contain NUL characters"
        )));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(ConfigError::new(format!(
            "{env_name} must be an absolute path"
        )));
    }
    Ok(Some(path))
}

fn parse_optional_gid(value: Option<&str>, env_name: &str) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if raw.contains('\0') {
        return Err(ConfigError::new(format!(
            "{env_name} must not contain NUL characters"
        )));
    }
    if raw.bytes().all(|byte| byte.is_ascii_digit()) {
        let gid = raw
            .parse::<u32>()
            .map_err(|_| ConfigError::new(format!("{env_name} contains invalid GID {raw:?}")))?;
        if gid == 0 {
            return Err(ConfigError::new(format!(
                "{env_name} must not use privileged group GID 0"
            )));
        }
        return Ok(Some(gid));
    }
    if !raw
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(ConfigError::new(format!(
            "{env_name} contains invalid group name {raw:?}"
        )));
    }
    let c_name = CString::new(raw)
        .map_err(|_| ConfigError::new(format!("{env_name} is not a valid group name")))?;
    // SAFETY: `getgrnam` reads a valid NUL-terminated string.
    let gid = unsafe {
        let entry = libc::getgrnam(c_name.as_ptr());
        if entry.is_null() {
            None
        } else {
            Some((*entry).gr_gid)
        }
    };
    let Some(gid) = gid else {
        return Err(ConfigError::new(format!(
            "{env_name} references unknown group {raw:?}"
        )));
    };
    if gid == 0 {
        return Err(ConfigError::new(format!(
            "{env_name} must not use privileged group GID 0"
        )));
    }
    Ok(Some(gid))
}

fn parse_bool_flag(value: Option<&str>, env_name: &str) -> Result<bool, ConfigError> {
    match value.map(str::trim) {
        None | Some("") | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(other) => Err(ConfigError::new(format!(
            "{env_name} must be true or false, got {other:?}"
        ))),
    }
}

fn parse_positive_u64(
    value: Option<&str>,
    env_name: &str,
    default: u64,
) -> Result<u64, ConfigError> {
    match value {
        Some(raw) if !raw.trim().is_empty() => {
            let parsed = raw.trim().parse::<u64>().map_err(|_| {
                ConfigError::new(format!(
                    "{env_name} must be a positive integer, got {raw:?}"
                ))
            })?;
            if parsed == 0 {
                return Err(ConfigError::new(format!(
                    "{env_name} must be greater than zero"
                )));
            }
            Ok(parsed)
        }
        _ => Ok(default),
    }
}

/// Result of one publish cycle used by logs/tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    /// Sequence number published.
    pub sequence: u64,
    /// Published environment provenance.
    pub environment: moto_dev_center_core::CollectionEnvironment,
    /// Docker availability status.
    pub docker_status: DockerStatus,
    /// Published container count.
    pub containers: usize,
    /// Running count.
    pub running_count: u32,
    /// Stopped count.
    pub stopped_count: u32,
    /// Whether optional work was partial.
    pub partial: bool,
    /// Whether results were truncated.
    pub truncated: bool,
}

impl PublishOutcome {
    /// Build outcome from a validated snapshot.
    #[must_use]
    pub fn from_file(file: &DockerMetadataFile) -> Self {
        Self {
            sequence: file.sequence,
            environment: file.environment,
            docker_status: file.docker.status,
            containers: file.containers.len(),
            running_count: file.running_count,
            stopped_count: file.stopped_count,
            partial: file.partial,
            truncated: file.truncated,
        }
    }
}

/// Collect one bounded Docker metadata snapshot.
pub async fn collect_snapshot(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
) -> DockerMetadataFile {
    collect_snapshot_at(config, sequence, now_unix_ms, detect_current_environment()).await
}

/// Collect one bounded Docker metadata snapshot with explicit provenance for tests.
pub async fn collect_snapshot_at(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
    environment: moto_dev_center_core::CollectionEnvironment,
) -> DockerMetadataFile {
    let settings = config.collection_settings();
    let snapshot = collect_containers_at(&settings, environment, now_unix_ms).await;
    let partial = snapshot.docker.status == DockerStatus::Available
        && (snapshot.truncated
            || snapshot.containers.iter().any(|container| {
                container.state == moto_dev_center_core::ContainerState::Running
                    && (container.statistics.cpu_percent.status == MetricStatus::Unavailable
                        || container.statistics.memory_used_bytes.status
                            == MetricStatus::Unavailable
                        || container.statistics.memory_usage_percent.status
                            == MetricStatus::Unavailable)
            }));
    let running_count = snapshot.running_count.unwrap_or(0);
    let stopped_count = snapshot.stopped_count.unwrap_or(0);
    DockerMetadataFile {
        schema_version: DOCKER_METADATA_SCHEMA_VERSION,
        publisher_version: env!("CARGO_PKG_VERSION").to_owned(),
        sequence,
        published_at_unix_ms: now_unix_ms,
        collected_at_unix_ms: snapshot.collected_at_unix_ms,
        environment: snapshot.environment,
        docker: snapshot.docker,
        containers: snapshot.containers,
        running_count,
        stopped_count,
        partial,
        truncated: snapshot.truncated,
    }
}

fn serialized_len(file: &DockerMetadataFile) -> usize {
    serde_json::to_vec(file).map_or(usize::MAX, |bytes| bytes.len())
}

fn fit_to_max_bytes(
    mut file: DockerMetadataFile,
    max_file_bytes: usize,
) -> Result<DockerMetadataFile, String> {
    while serialized_len(&file) > max_file_bytes {
        if file.containers.pop().is_some() {
            let (running, stopped) =
                moto_dev_center_docker::running_stopped_counts(&file.containers);
            file.running_count = running;
            file.stopped_count = stopped;
            file.truncated = true;
            file.partial = true;
            continue;
        }
        return Err("Docker metadata snapshot exceeds configured size limit".to_owned());
    }
    file.validate()
        .map_err(|_| "Docker metadata snapshot failed validation".to_owned())?;
    Ok(file)
}

/// Collect, bound, validate, and atomically publish one snapshot.
pub async fn publish_once(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
) -> Result<PublishOutcome, String> {
    publish_once_at(config, sequence, now_unix_ms, detect_current_environment()).await
}

/// Collect and publish one snapshot with explicit provenance for tests.
pub async fn publish_once_at(
    config: &PublisherConfig,
    sequence: u64,
    now_unix_ms: u64,
    environment: moto_dev_center_core::CollectionEnvironment,
) -> Result<PublishOutcome, String> {
    let file = collect_snapshot_at(config, sequence, now_unix_ms, environment).await;
    let file = fit_to_max_bytes(file, config.max_file_bytes)?;
    write_snapshot_atomic(
        &config.bridge_dir,
        &file,
        config.bridge_group_gid,
        config.owner_uid,
    )
    .map_err(|error| error.to_string())?;
    Ok(PublishOutcome::from_file(&file))
}

/// Current time in milliseconds since Unix epoch.
#[must_use]
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Sanitize a reason string for logs.
#[must_use]
pub fn sanitize_reason(reason: &str) -> String {
    sanitize_docker_reason(reason.to_owned())
}

#[allow(dead_code)]
const _DEFAULT_STALE_AFTER_SECS: u64 = DEFAULT_DOCKER_METADATA_STALE_AFTER_SECS;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixListener;

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str, mode: u32) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "moto-docker-publisher-test-{}-{}-{label}",
                std::process::id(),
                id
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn base_config(bridge: &Path) -> PublisherConfig {
        let mut config = PublisherConfig::from_lookup(|name| match name {
            DOCKER_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            PUBLISH_INTERVAL_ENV => Some("5".to_owned()),
            _ => None,
        })
        .expect("valid config");
        config.owner_uid = effective_uid();
        config
    }

    #[test]
    fn config_validates_paths_intervals_bounds_and_shared_services() {
        let root = TempDir::new("config", 0o700);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let config = base_config(&bridge);
        assert_eq!(config.publish_interval, Duration::from_secs(5));
        assert_eq!(
            config.max_file_bytes,
            DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES
        );
        assert_eq!(config.socket_path, PathBuf::from(DOCKER_SOCKET_PATH));
        for (key, value) in [
            (DOCKER_METADATA_DIR_ENV, "relative/bridge"),
            (DOCKER_METADATA_DIR_ENV, "/home/moto/bridge"),
            (PUBLISH_INTERVAL_ENV, "0"),
            (PUBLISH_INTERVAL_ENV, "301"),
            (MAX_FILE_BYTES_ENV, "0"),
            (MAX_FILE_BYTES_ENV, "5000000"),
            (DOCKER_TIMEOUT_MS_ENV, "0"),
            (DOCKER_TIMEOUT_MS_ENV, "1501"),
            (DOCKER_SHARED_SERVICES_ENV, "postgres"),
            (DOCKER_SHARED_SERVICES_ENV, "postgres=mysql"),
        ] {
            let result = PublisherConfig::from_lookup(|name| {
                if name == key {
                    Some(value.to_owned())
                } else if name == DOCKER_METADATA_DIR_ENV {
                    Some(bridge.to_string_lossy().into_owned())
                } else {
                    None
                }
            });
            if key == DOCKER_METADATA_DIR_ENV && name_is_override_itself(&result) {
                // handled below by direct invalid dir cases
            } else {
                assert!(result.is_err(), "expected invalid {key}={value}");
            }
        }
        let share = PublisherConfig::from_lookup(|name| match name {
            DOCKER_METADATA_DIR_ENV => Some(bridge.to_string_lossy().into_owned()),
            DOCKER_SHARED_SERVICES_ENV => Some("shared-postgres=postgresql,cache=redis".to_owned()),
            _ => None,
        })
        .expect("shared services valid");
        assert_eq!(share.shared_services.len(), 2);
    }

    fn name_is_override_itself<T>(result: &Result<T, ConfigError>) -> bool {
        result.is_err()
    }

    async fn mock_docker_sequence(
        label: &str,
        responses: Vec<(&'static str, String)>,
    ) -> (PathBuf, tokio::task::JoinHandle<Vec<String>>) {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "moto-docker-publisher-mock-{}-{}-{label}.sock",
            std::process::id(),
            id
        ));
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let handle = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (expected, body) in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0_u8; 4096];
                let read = stream.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                assert!(
                    request.starts_with(expected),
                    "unexpected request {request}, expected {expected}"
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
        (path, handle)
    }

    #[tokio::test]
    async fn publishes_sanitized_ports_counts_and_recovers_after_daemon_disconnect() {
        let root = TempDir::new("publish", 0o700);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/app"],
            "Image": "fixture:latest",
            "Created": 100,
            "State": "running",
            "Labels": { "devcontainer.local_folder": "/secret/workspace", "secret": "LABEL-SECRET" },
            "Ports": [
                {"IP": "0.0.0.0", "PrivatePort": 5432, "PublicPort": 15432, "Type": "tcp"},
                {"PrivatePort": 5432, "Type": "tcp"},
                {"IP": "127.0.0.1", "PrivatePort": 9999, "PublicPort": 9999, "Type": "bogus"}
            ]
        }, {
            "Id": "fedcba9876543210",
            "Names": ["/stopped"],
            "Image": "fixture:latest",
            "Created": 200,
            "State": "exited",
            "Labels": {}
        }])
        .to_string();
        let inspect = serde_json::json!({
            "State": { "StartedAt": "1970-01-01T00:16:40Z", "Health": { "Status": "healthy" } },
            "Config": { "Env": ["SECRET=DO-NOT-EXPOSE"] },
            "Mounts": [{ "Source": "/secret/mount" }]
        })
        .to_string();
        let first_stats = serde_json::json!({
            "read": "2023-05-18T14:00:00.000000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 1000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 10000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        })
        .to_string();
        let second_stats = serde_json::json!({
            "read": "2023-05-18T14:00:00.100000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 2000, "percpu_usage": [2, 2] },
                "system_cpu_usage": 20000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        })
        .to_string();
        let (socket, server) = mock_docker_sequence(
            "full",
            vec![
                ("GET /v1.41/_ping HTTP/1.1", "OK".to_owned()),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", list),
                ("GET /v1.41/containers/0123456789abcdef/json HTTP/1.1", inspect),
                ("GET /v1.41/containers/fedcba9876543210/json HTTP/1.1", "{\"State\":{}}".to_owned()),
                ("GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1", first_stats),
                ("GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1", second_stats),
            ],
        )
        .await;
        let mut config = base_config(&bridge);
        config.socket_path = socket.clone();
        let outcome = publish_once_at(
            &config,
            1,
            1_100_000,
            moto_dev_center_core::CollectionEnvironment::Host,
        )
        .await
        .expect("publishes");
        assert_eq!(outcome.running_count, 1);
        assert_eq!(outcome.stopped_count, 1);
        assert_eq!(outcome.containers, 2);
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 6);
        let file = moto_dev_center_docker::read_validated_snapshot(
            &bridge,
            &moto_dev_center_docker::BridgeAccess {
                group_gid: None,
                owner_uid: Some(effective_uid()),
                max_file_bytes: 262_144,
            },
        )
        .expect("snapshot reads back");
        let app = file.containers.iter().find(|c| c.name == "app").unwrap();
        let encoded = serde_json::to_string(&file).unwrap();
        for forbidden in [
            "DO-NOT-EXPOSE",
            "LABEL-SECRET",
            "/secret/workspace",
            "/secret/mount",
            "0.0.0.0",
            "127.0.0.1",
        ] {
            assert!(!encoded.contains(forbidden), "leaked {forbidden}");
        }
        let ports = app.ports.as_ref().unwrap();
        assert!(
            ports
                .iter()
                .any(|port| port.container_port == 5432 && port.host_port == Some(15432))
        );
        assert!(
            ports
                .iter()
                .any(|port| port.container_port == 5432 && port.host_port.is_none())
        );

        let _ = fs::remove_file(&socket);
        let outcome = publish_once_at(
            &config,
            2,
            1_200_000,
            moto_dev_center_core::CollectionEnvironment::Host,
        )
        .await
        .expect("unavailable writes");
        assert_eq!(outcome.docker_status, DockerStatus::Unavailable);
        assert_eq!(outcome.containers, 0);
    }

    #[tokio::test]
    async fn unsafe_bridge_directory_is_refused_without_creating_files() {
        let root = TempDir::new("unsafe", 0o755);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o755)).unwrap();
        let config = base_config(&bridge);
        let error = publish_once(&config, 1, 1_000)
            .await
            .expect_err("unsafe dir refused");
        assert!(error.contains("0700"));
        assert!(!bridge.join("snapshot.json").exists());
    }

    #[tokio::test]
    async fn trims_snapshot_to_configured_size_and_recomputes_counts() {
        let root = TempDir::new("trim", 0o700);
        let bridge = root.path().join("bridge");
        fs::create_dir(&bridge).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
        let config = base_config(&bridge);
        let mut file = DockerMetadataFile {
            schema_version: DOCKER_METADATA_SCHEMA_VERSION,
            publisher_version: "0.1.0".to_owned(),
            sequence: 1,
            published_at_unix_ms: 1_000,
            collected_at_unix_ms: 1_000,
            environment: moto_dev_center_core::CollectionEnvironment::Host,
            docker: moto_dev_center_core::DockerAvailability {
                status: DockerStatus::Available,
                reason: None,
            },
            containers: (0..10)
                .map(|index| moto_dev_center_core::ContainerRecord {
                    id: format!("{index:064x}"),
                    name: format!("container-{index}"),
                    image: "fixture:latest".to_owned(),
                    state: moto_dev_center_core::ContainerState::Running,
                    health: moto_dev_center_core::ContainerHealth::None,
                    created_at_unix_ms: Some(1),
                    uptime_seconds: Some(1),
                    devcontainer: false,
                    shared_service: None,
                    ports: Some(Vec::new()),
                    statistics: moto_dev_center_docker::empty_statistics(
                        moto_dev_center_core::ContainerState::Running,
                    ),
                })
                .collect(),
            running_count: 10,
            stopped_count: 0,
            partial: false,
            truncated: false,
        };
        let trimmed = fit_to_max_bytes(file.clone(), 900).expect("trims");
        assert!(trimmed.truncated);
        assert!(trimmed.partial);
        assert!(trimmed.containers.len() < 10);
        file.containers.clear();
        file.running_count = 0;
        assert_eq!(
            fit_to_max_bytes(file, config.max_file_bytes)
                .expect("minimal fits")
                .containers
                .len(),
            0
        );
    }
}

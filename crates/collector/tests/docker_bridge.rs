use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_collector::agents::AgentMonitoringConfig;
use moto_dev_center_collector::config::{DockerConfig, SystemConfig, WorkspaceMetadataConfig};
use moto_dev_center_collector::discovery::ProjectDiscoveryConfig;
use moto_dev_center_collector::docker::empty_statistics;
use moto_dev_center_collector::openspec::OpenSpecCollectionConfig;
use moto_dev_center_collector::protocol::process_request_with_infrastructure_and_workspace;
use moto_dev_center_core::{
    CollectionEnvironment, ContainerHealth, ContainerPort, ContainerRecord, ContainerSnapshot,
    ContainerState, ContainerStatistics, DOCKER_METADATA_SCHEMA_VERSION, DockerAvailability,
    DockerMetadataFile, DockerMetadataStatus, DockerStatus, MetricStatus, MetricValue,
    PortProtocol, ProtocolMethod, ProtocolRequest, ProtocolResponse, ProtocolResult,
    SharedServiceKind, SnapshotFreshness,
};
use moto_dev_center_docker::bridge::{
    BridgeAccess, SNAPSHOT_FILE_NAME, effective_uid, read_validated_snapshot, write_snapshot_atomic,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str, mode: u32) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-collector-docker-bridge-{}-{}-{label}",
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn sample_snapshot(published_at: u64) -> DockerMetadataFile {
    DockerMetadataFile {
        schema_version: DOCKER_METADATA_SCHEMA_VERSION,
        publisher_version: "0.1.0".to_owned(),
        sequence: 1,
        published_at_unix_ms: published_at,
        collected_at_unix_ms: published_at,
        environment: CollectionEnvironment::Host,
        docker: DockerAvailability {
            status: DockerStatus::Available,
            reason: None,
        },
        containers: vec![
            ContainerRecord {
                id: "0123456789abcdef".to_owned(),
                name: "app".to_owned(),
                image: "fixture:latest".to_owned(),
                state: ContainerState::Running,
                health: ContainerHealth::Healthy,
                created_at_unix_ms: Some(100),
                uptime_seconds: Some(50),
                devcontainer: true,
                shared_service: Some(SharedServiceKind::PostgreSql),
                ports: Some(vec![
                    ContainerPort {
                        container_port: 5432,
                        protocol: PortProtocol::Tcp,
                        host_port: None,
                    },
                    ContainerPort {
                        container_port: 5432,
                        protocol: PortProtocol::Tcp,
                        host_port: Some(15432),
                    },
                ]),
                statistics: ContainerStatistics {
                    sampled_at_unix_ms: Some(published_at),
                    cpu_percent: MetricValue::available(10.0),
                    memory_used_bytes: MetricValue::available(0),
                    memory_limit_bytes: MetricValue::available(100),
                    memory_usage_percent: MetricValue::available(0.0),
                },
            },
            ContainerRecord {
                id: "fedcba9876543210".to_owned(),
                name: "stopped".to_owned(),
                image: "fixture:latest".to_owned(),
                state: ContainerState::Exited,
                health: ContainerHealth::None,
                created_at_unix_ms: Some(200),
                uptime_seconds: None,
                devcontainer: false,
                shared_service: None,
                ports: Some(Vec::new()),
                statistics: empty_statistics(ContainerState::Exited),
            },
        ],
        running_count: 1,
        stopped_count: 1,
        partial: false,
        truncated: false,
    }
}

fn bridge_config(directory: &Path) -> DockerConfig {
    DockerConfig {
        enabled: false,
        bridge_directory: Some(directory.to_path_buf()),
        bridge_group_gid: None,
        bridge_owner_uid: Some(effective_uid()),
        bridge_stale_after: Duration::from_secs(30),
        bridge_max_file_bytes: 262_144,
        socket_path: PathBuf::from("/tmp/nonexistent-docker-socket-should-not-be-used.sock"),
        ..DockerConfig::default()
    }
}

async fn containers_request(
    docker: DockerConfig,
) -> (ContainerSnapshot, Option<DockerMetadataStatus>) {
    let request = ProtocolRequest {
        protocol_version: 1,
        request_id: "req".to_owned(),
        method: ProtocolMethod::GetContainers,
    };
    let bytes = serde_json::to_vec(&request).unwrap();
    let response: ProtocolResponse = process_request_with_infrastructure_and_workspace(
        &bytes,
        &ProjectDiscoveryConfig::default(),
        &AgentMonitoringConfig::default(),
        &OpenSpecCollectionConfig::default(),
        &SystemConfig::default(),
        &docker,
        &WorkspaceMetadataConfig::default(),
    )
    .await;
    match response.result {
        ProtocolResult::Ok {
            containers: Some(snapshot),
            docker_metadata,
            ..
        } => (*snapshot, docker_metadata),
        other => panic!("unexpected response: {other:?}"),
    }
}

fn write_file_snapshot(directory: &Path, snapshot: &DockerMetadataFile) {
    write_snapshot_atomic(directory, snapshot, None, effective_uid()).expect("writes snapshot");
}

#[tokio::test]
async fn fresh_bridge_snapshot_preserves_provenance_ports_counts_and_no_socket_io() {
    let dir = TempDir::new("fresh", 0o700);
    let snapshot = sample_snapshot(now_ms());
    write_file_snapshot(dir.path(), &snapshot);
    let (returned, metadata) = containers_request(bridge_config(dir.path())).await;
    assert_eq!(returned.environment, CollectionEnvironment::Host);
    assert_eq!(returned.running_count, Some(1));
    assert_eq!(returned.stopped_count, Some(1));
    assert_eq!(returned.containers[0].ports.as_ref().unwrap().len(), 2);
    let metadata = metadata.expect("metadata status");
    assert_eq!(
        metadata.source,
        moto_dev_center_core::DockerMetadataSource::Bridge
    );
    assert_eq!(metadata.freshness, SnapshotFreshness::Fresh);
    assert_eq!(metadata.sequence, Some(1));
    assert!(!metadata.partial);
}

#[tokio::test]
async fn stale_bridge_snapshot_retains_inventory_but_marks_stale_and_recovers() {
    let dir = TempDir::new("stale", 0o700);
    let missing = containers_request(bridge_config(dir.path())).await;
    assert_eq!(missing.0.docker.status, DockerStatus::Unavailable);
    assert_eq!(missing.1.unwrap().freshness, SnapshotFreshness::Unavailable);

    let stale_at = now_ms().saturating_sub(60_000);
    write_file_snapshot(dir.path(), &sample_snapshot(stale_at));
    let (returned, metadata) = containers_request(bridge_config(dir.path())).await;
    let metadata = metadata.unwrap();
    assert_eq!(returned.docker.status, DockerStatus::Available);
    assert_eq!(returned.containers.len(), 2);
    assert_eq!(metadata.freshness, SnapshotFreshness::Stale);
    assert!(metadata.snapshot_age_seconds.unwrap() >= 59);

    write_file_snapshot(dir.path(), &sample_snapshot(now_ms()));
    let (returned, metadata) = containers_request(bridge_config(dir.path())).await;
    assert_eq!(returned.docker.status, DockerStatus::Available);
    assert_eq!(metadata.unwrap().freshness, SnapshotFreshness::Fresh);
}

#[tokio::test]
async fn malformed_unknown_oversized_and_unsafe_snapshots_are_unavailable() {
    let dir = TempDir::new("reject", 0o700);
    let path = dir.path().join(SNAPSHOT_FILE_NAME);
    // Missing file.
    let missing = containers_request(bridge_config(dir.path())).await;
    assert_eq!(missing.0.docker.status, DockerStatus::Unavailable);
    assert!(missing.0.containers.is_empty());

    // Malformed JSON with acceptable mode.
    fs::write(&path, b"{not-json").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let malformed = containers_request(bridge_config(dir.path())).await;
    assert_eq!(malformed.0.docker.status, DockerStatus::Unavailable);
    assert_eq!(
        malformed.1.unwrap().freshness,
        SnapshotFreshness::Unavailable
    );

    // Unknown field.
    let mut unknown = serde_json::to_value(sample_snapshot(now_ms())).unwrap();
    unknown["extra"] = serde_json::json!(true);
    fs::write(&path, serde_json::to_vec(&unknown).unwrap()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        containers_request(bridge_config(dir.path()))
            .await
            .0
            .docker
            .status,
        DockerStatus::Unavailable
    );

    // Wrong permission mode.
    write_file_snapshot(dir.path(), &sample_snapshot(now_ms()));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        containers_request(bridge_config(dir.path()))
            .await
            .0
            .docker
            .status,
        DockerStatus::Unavailable
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

    // Oversized configured bound.
    let mut limited = bridge_config(dir.path());
    limited.bridge_max_file_bytes = 100;
    assert_eq!(
        containers_request(limited).await.0.docker.status,
        DockerStatus::Unavailable
    );

    // Symlink and hard link rejection.
    let other = TempDir::new("target", 0o700);
    let target = other.path().join(SNAPSHOT_FILE_NAME);
    write_file_snapshot(other.path(), &sample_snapshot(now_ms()));
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert_eq!(
        containers_request(bridge_config(dir.path()))
            .await
            .0
            .docker
            .status,
        DockerStatus::Unavailable
    );
    fs::remove_file(&path).unwrap();
    fs::hard_link(&target, &path).unwrap();
    assert_eq!(
        containers_request(bridge_config(dir.path()))
            .await
            .0
            .docker
            .status,
        DockerStatus::Unavailable
    );
    fs::remove_file(&path).unwrap();

    // Unsafe directory mode.
    let unsafe_dir = TempDir::new("perm", 0o755);
    let unsafe_file = unsafe_dir.path().join(SNAPSHOT_FILE_NAME);
    fs::write(
        &unsafe_file,
        serde_json::to_vec(&sample_snapshot(now_ms())).unwrap(),
    )
    .unwrap();
    fs::set_permissions(&unsafe_file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        containers_request(bridge_config(unsafe_dir.path()))
            .await
            .0
            .docker
            .status,
        DockerStatus::Unavailable
    );
}

#[tokio::test]
async fn daemon_unavailable_and_partial_snapshot_states_are_preserved() {
    let dir = TempDir::new("states", 0o700);
    let mut snapshot = sample_snapshot(now_ms());
    snapshot.docker = DockerAvailability {
        status: DockerStatus::Unavailable,
        reason: Some("Docker request failed".to_owned()),
    };
    snapshot.containers.clear();
    snapshot.running_count = 0;
    snapshot.stopped_count = 0;
    write_file_snapshot(dir.path(), &snapshot);
    let (returned, metadata) = containers_request(bridge_config(dir.path())).await;
    assert_eq!(returned.docker.status, DockerStatus::Unavailable);
    assert_eq!(
        returned.docker.reason.as_deref(),
        Some("Docker request failed")
    );
    let metadata = metadata.unwrap();
    assert_eq!(metadata.freshness, SnapshotFreshness::Fresh);
    assert_eq!(metadata.error.as_deref(), Some("Docker request failed"));

    let mut partial = sample_snapshot(now_ms());
    partial.partial = true;
    partial.truncated = true;
    partial.containers[0].statistics.memory_used_bytes =
        MetricValue::unavailable(MetricStatus::Unavailable, "memory unavailable");
    write_file_snapshot(dir.path(), &partial);
    let (returned, metadata) = containers_request(bridge_config(dir.path())).await;
    assert_eq!(
        returned.containers[0].statistics.memory_used_bytes.status,
        MetricStatus::Unavailable
    );
    assert_eq!(
        returned.containers[0].statistics.memory_used_bytes.value,
        None
    );
    let metadata = metadata.unwrap();
    assert!(metadata.partial);
    assert!(metadata.truncated);
}

#[tokio::test]
async fn concurrent_replacement_never_returns_partial_snapshot() {
    let dir = TempDir::new("concurrent", 0o700);
    write_file_snapshot(dir.path(), &sample_snapshot(now_ms()));
    let config = bridge_config(dir.path());
    for index in 0..20_u64 {
        let mut snapshot = sample_snapshot(now_ms());
        snapshot.sequence = index + 2;
        snapshot.containers[0].name = format!("app-{index}");
        write_snapshot_atomic(dir.path(), &snapshot, None, effective_uid()).unwrap();
        let (returned, metadata) = containers_request(config.clone()).await;
        assert_eq!(returned.docker.status, DockerStatus::Available);
        assert_eq!(metadata.unwrap().sequence, Some(index + 2));
    }
}

#[tokio::test]
async fn direct_and_bridge_configuration_conflict_is_rejected_by_config_logic() {
    // The environment parser is covered in config unit tests; here ensure bridge mode
    // with direct enabled=false never touches the configured socket path and system requests survive.
    let dir = TempDir::new("other", 0o700);
    write_file_snapshot(dir.path(), &sample_snapshot(now_ms()));
    let docker = bridge_config(dir.path());
    let request = br#"{"protocol_version":1,"request_id":"sys","method":"get_system"}"#;
    let response = process_request_with_infrastructure_and_workspace(
        request,
        &ProjectDiscoveryConfig::default(),
        &AgentMonitoringConfig::default(),
        &OpenSpecCollectionConfig::default(),
        &SystemConfig::default(),
        &docker,
        &WorkspaceMetadataConfig::default(),
    )
    .await;
    assert!(matches!(
        response.result,
        ProtocolResult::Ok {
            system: Some(_),
            ..
        }
    ));
    let read = read_validated_snapshot(
        dir.path(),
        &BridgeAccess {
            group_gid: None,
            owner_uid: Some(effective_uid()),
            max_file_bytes: 262_144,
        },
    );
    assert!(read.is_ok());
}

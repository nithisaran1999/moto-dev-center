use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_collector::config::WorkspaceMetadataConfig;
use moto_dev_center_collector::protocol::process_request_with_infrastructure_and_workspace;
use moto_dev_center_collector::{
    AgentMonitoringConfig, DockerConfig, OpenSpecCollectionConfig, ProjectDiscoveryConfig,
    SystemConfig,
};
use moto_dev_center_core::{
    AgentMonitoringSnapshot, CollectionEnvironment, DiscoveredProject, IntegrationBranchSource,
    OpenSpecSnapshot, ProjectDiscoverySnapshot, ProjectWorktree, ProtocolResponse, ProtocolResult,
    RemoteInfo, RemoteProvider, SnapshotFreshness, WorkingTreeStatus, WorkspaceDomainSnapshot,
    WorkspaceDomainStatus, WorkspaceMetadataDomains, WorkspaceMetadataFile,
    WorkspaceMetadataSource, WorktreeLifecycle, WorktreeMergeState, WorktreeUnpushedState,
};
use moto_dev_center_workspace::bridge::{
    BridgeAccess, SNAPSHOT_FILE_NAME, effective_uid, write_snapshot_atomic,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "moto-collector-bridge-{}-{label}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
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
        .unwrap()
        .as_millis() as u64
}

fn sample_lifecycle() -> WorktreeLifecycle {
    WorktreeLifecycle {
        integration_branch: Some("develop".to_owned()),
        integration_branch_source: IntegrationBranchSource::WorkmuxBaseBranch,
        integration_branch_reason: None,
        merge_state: WorktreeMergeState::Merged,
        merge_reason: None,
        unpushed_state: WorktreeUnpushedState::Some,
        unpushed_commits: Some(2),
        unpushed_commits_truncated: false,
        upstream_ref: Some("refs/remotes/origin/feature".to_owned()),
        unpushed_reason: None,
        last_observed_activity_unix_ms: Some(1_700_000_000_000),
        activity_reason: None,
    }
}

fn project_snapshot(collected_at: u64) -> ProjectDiscoverySnapshot {
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: collected_at,
        environment: CollectionEnvironment::Host,
        projects: vec![DiscoveredProject {
            name: "bridge-fixture".to_owned(),
            path: "/home/moto/projects/bridge-fixture".to_owned(),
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
                sanitized_url: Some("github.com/example/bridge-fixture".to_owned()),
            },
            worktrees: vec![ProjectWorktree {
                path: "/home/moto/projects/bridge-fixture-worktree".to_owned(),
                branch: Some("feature".to_owned()),
                detached_head: false,
                head_commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
                working_tree: WorkingTreeStatus {
                    clean: true,
                    staged: 0,
                    unstaged: 0,
                    untracked: 0,
                    conflicted: 0,
                    has_conflicts: false,
                },
                lifecycle: Some(sample_lifecycle()),
            }],
        }],
        truncated: false,
    }
}

fn snapshot(published_at: u64) -> WorkspaceMetadataFile {
    WorkspaceMetadataFile {
        schema_version: 1,
        publisher_version: "0.1.0".to_owned(),
        sequence: 7,
        published_at_unix_ms: published_at,
        collected_at_unix_ms: published_at,
        domains: WorkspaceMetadataDomains {
            projects: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(project_snapshot(published_at)),
                error: None,
                truncated: false,
            },
            openspec: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(OpenSpecSnapshot {
                    collected_at_unix_ms: published_at,
                    environment: CollectionEnvironment::Host,
                    changes: Vec::new(),
                    truncated: false,
                }),
                error: None,
                truncated: false,
            },
            agents: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(AgentMonitoringSnapshot {
                    collected_at_unix_ms: published_at,
                    environment: CollectionEnvironment::Host,
                    stale_after_seconds: 30,
                    retention_seconds: 3600,
                    integrations: Vec::new(),
                    agents: Vec::new(),
                    truncated: false,
                }),
                error: None,
                truncated: false,
            },
        },
    }
}

fn request(method: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "protocol_version": 1,
        "request_id": "bridge-test",
        "method": method,
    }))
    .unwrap()
}

async fn call(
    method: &str,
    dir: Option<&Path>,
    discovery: &ProjectDiscoveryConfig,
) -> ProtocolResponse {
    let config = WorkspaceMetadataConfig {
        directory: dir.map(Path::to_path_buf),
        group_gid: None,
        owner_uid: Some(effective_uid()),
        stale_after: Duration::from_secs(30),
        max_file_bytes: 262_144,
    };
    process_request_with_infrastructure_and_workspace(
        &request(method),
        discovery,
        &AgentMonitoringConfig::default(),
        &OpenSpecCollectionConfig::default(),
        &SystemConfig::default(),
        &DockerConfig::default(),
        &config,
    )
    .await
}

#[tokio::test]
async fn bridge_serves_fresh_stale_unavailable_and_preserves_provenance() {
    let dir = TempDir::new("freshness");
    let now = now_ms();
    let uid = effective_uid();
    write_snapshot_atomic(dir.path(), &snapshot(now - 1_000), None, uid).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: Some(projects),
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("expected bridge project response: {response:?}");
    };
    assert_eq!(projects.projects[0].name, "bridge-fixture");
    assert_eq!(projects.environment, CollectionEnvironment::Host);
    assert_eq!(status.source, WorkspaceMetadataSource::Bridge);
    assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    assert_eq!(status.snapshot_age_seconds, Some(1));

    write_snapshot_atomic(dir.path(), &snapshot(now - 40_000), None, uid).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: Some(_),
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("expected stale bridge response");
    };
    assert_eq!(status.freshness, SnapshotFreshness::Stale);
    assert_eq!(status.snapshot_age_seconds, Some(40));

    fs::remove_file(dir.path().join(SNAPSHOT_FILE_NAME)).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: None,
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("expected unavailable publisher response without false empty data");
    };
    assert_eq!(status.source, WorkspaceMetadataSource::Bridge);
    assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
    assert!(status.error.is_some());
}

#[tokio::test]
async fn bridge_unavailable_never_falls_back_to_direct_discovery_and_keeps_system_working() {
    let direct_root = TempDir::new("direct-root");
    let missing_bridge = direct_root.path().join("missing-bridge");
    let discovery = ProjectDiscoveryConfig::new(
        vec![direct_root.path().to_path_buf()],
        Vec::new(),
        Default::default(),
    );
    let response = call("get_projects", Some(&missing_bridge), &discovery).await;
    let ProtocolResult::Ok {
        projects: None,
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("bridge missing must not fall back to direct discovery");
    };
    assert_eq!(status.freshness, SnapshotFreshness::Unavailable);

    let system = call("get_system", Some(&missing_bridge), &discovery).await;
    let ProtocolResult::Ok {
        system: Some(system),
        workspace_metadata: None,
        ..
    } = system.result
    else {
        panic!("system request should survive bridge failure");
    };
    assert_eq!(
        system.host.environment,
        moto_dev_center_workspace::detect_current_environment()
    );

    let containers = call("get_containers", Some(&missing_bridge), &discovery).await;
    let ProtocolResult::Ok {
        containers: Some(containers),
        ..
    } = containers.result
    else {
        panic!("containers request should survive bridge failure");
    };
    assert_eq!(
        containers.docker.status,
        moto_dev_center_core::DockerStatus::Disabled
    );
}

#[tokio::test]
async fn bridge_rejects_wrong_permissions_and_oversized_snapshot() {
    let dir = TempDir::new("unsafe");
    let now = now_ms();
    let uid = effective_uid();
    write_snapshot_atomic(dir.path(), &snapshot(now), None, uid).unwrap();
    let snapshot_path = dir.path().join(SNAPSHOT_FILE_NAME);
    fs::set_permissions(&snapshot_path, fs::Permissions::from_mode(0o644)).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: None,
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("unsafe snapshot must be rejected");
    };
    assert_eq!(status.freshness, SnapshotFreshness::Unavailable);

    fs::set_permissions(&snapshot_path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&snapshot_path, vec![b'a'; 300_000]).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: None,
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("oversized snapshot must be rejected");
    };
    assert_eq!(status.freshness, SnapshotFreshness::Unavailable);

    let _ = BridgeAccess::default();
}

#[tokio::test]
async fn bridge_accepts_legacy_and_extended_lifecycle_snapshots_and_rejects_malformed_fields() {
    let dir = TempDir::new("lifecycle-validation");
    let now = now_ms();
    let uid = effective_uid();
    let snapshot_path = dir.path().join(SNAPSHOT_FILE_NAME);
    let extended = snapshot(now);
    write_snapshot_atomic(dir.path(), &extended, None, uid).unwrap();

    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: Some(projects),
        workspace_metadata: Some(status),
        ..
    } = response.result
    else {
        panic!("extended lifecycle snapshot should be accepted");
    };
    assert_eq!(status.source, WorkspaceMetadataSource::Bridge);
    assert_eq!(projects.environment, CollectionEnvironment::Host);
    assert_eq!(
        projects.projects[0].worktrees[0].lifecycle,
        Some(sample_lifecycle())
    );

    let mut legacy = serde_json::to_value(&extended).unwrap();
    legacy["domains"]["projects"]["snapshot"]["projects"][0]["worktrees"][0]
        .as_object_mut()
        .unwrap()
        .remove("lifecycle");
    fs::write(&snapshot_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    fs::set_permissions(&snapshot_path, fs::Permissions::from_mode(0o600)).unwrap();
    let response = call(
        "get_projects",
        Some(dir.path()),
        &ProjectDiscoveryConfig::default(),
    )
    .await;
    let ProtocolResult::Ok {
        projects: Some(projects),
        ..
    } = response.result
    else {
        panic!("legacy schema-v1 lifecycle absence should be accepted");
    };
    assert!(projects.projects[0].worktrees[0].lifecycle.is_none());

    for (field, value) in [
        ("merge_state", serde_json::json!("not-a-state")),
        ("unpushed_commits", serde_json::json!(501)),
        ("integration_branch", serde_json::json!("bad branch")),
        ("merge_reason", serde_json::json!("bad\nreason")),
        ("last_observed_activity_unix_ms", serde_json::json!(0)),
        ("unexpected_lifecycle_field", serde_json::json!(true)),
    ] {
        let mut malformed = serde_json::to_value(&extended).unwrap();
        malformed["domains"]["projects"]["snapshot"]["projects"][0]["worktrees"][0]["lifecycle"]
            [field] = value;
        fs::write(&snapshot_path, serde_json::to_vec(&malformed).unwrap()).unwrap();
        fs::set_permissions(&snapshot_path, fs::Permissions::from_mode(0o600)).unwrap();
        let response = call(
            "get_projects",
            Some(dir.path()),
            &ProjectDiscoveryConfig::default(),
        )
        .await;
        let ProtocolResult::Ok {
            projects: None,
            workspace_metadata: Some(status),
            ..
        } = response.result
        else {
            panic!("malformed lifecycle field {field} must fail closed");
        };
        assert_eq!(status.freshness, SnapshotFreshness::Unavailable);
        assert!(status.error.is_some());
    }
}

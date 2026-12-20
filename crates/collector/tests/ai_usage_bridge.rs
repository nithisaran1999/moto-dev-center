use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moto_dev_center_collector::agents::AgentMonitoringConfig;
use moto_dev_center_collector::config::{
    AiUsageMetadataConfig, DockerConfig, SystemConfig, WorkspaceMetadataConfig,
};
use moto_dev_center_collector::discovery::ProjectDiscoveryConfig;
use moto_dev_center_collector::openspec::OpenSpecCollectionConfig;
use moto_dev_center_collector::protocol::process_request_with_infrastructure_workspace_and_ai_usage;
use moto_dev_center_core::{
    AI_USAGE_BRIDGE_SCHEMA_VERSION, AI_USAGE_COVERAGE, AI_USAGE_INTEGRATION_LOCAL,
    AI_USAGE_PROVIDER_OPENCODE, AiUsageAccountProvider, AiUsageAccountUsageSection,
    AiUsageAvailability, AiUsageBridgeFile, AiUsageCostBasis, AiUsageCostStatus, AiUsageDailyRow,
    AiUsageIntegration, AiUsageLimitWindow, AiUsageProjectUsageSection, AiUsageSourceKind,
    AiUsageSubscriptionProvider, AiUsageSubscriptionsSection, AiUsageWorkspaceMatch,
    CollectionEnvironment, MAX_RESPONSE_BYTES, ProtocolResponse, ProtocolResult, SnapshotFreshness,
};
use moto_dev_center_workspace::ai_usage_bridge::write_ai_usage_snapshot_atomic;
use moto_dev_center_workspace::bridge::effective_uid;

static NEXT: AtomicU64 = AtomicU64::new(0);
struct TempDir(PathBuf);
impl TempDir {
    fn new(label: &str, mode: u32) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-collector-ai-{}-{id}-{label}",
            std::process::id()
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

fn request() -> Vec<u8> {
    br#"{"protocol_version":1,"request_id":"usage-1","method":"get_ai_usage"}"#.to_vec()
}
fn config(dir: Option<&Path>) -> AiUsageMetadataConfig {
    AiUsageMetadataConfig {
        directory: dir.map(Path::to_path_buf),
        group_gid: None,
        owner_uid: Some(effective_uid()),
        stale_after: Duration::from_secs(30),
        max_file_bytes: 262_144,
    }
}
fn row(day: &str) -> AiUsageDailyRow {
    AiUsageDailyRow {
        day: day.to_owned(),
        source_kind: AiUsageSourceKind::AssistantMessage,
        provider: Some("anthropic".to_owned()),
        model: Some("claude".to_owned()),
        workspace_path: Some("/tmp/demo".to_owned()),
        session_key: Some("s".repeat(32)),
        workspace_match: AiUsageWorkspaceMatch::Project,
        project_name: Some("demo".to_owned()),
        project_path: Some("/tmp/demo".to_owned()),
        worktree_path: None,
        branch: Some("main".to_owned()),
        input_tokens: 100,
        output_tokens: 20,
        cache_read_tokens: 50,
        cache_write_tokens: 5,
        reasoning_tokens: Some(10),
        total_tokens: 175,
        request_count: 1,
        cost_nano_usd: Some(1000),
        cost_status: AiUsageCostStatus::Available,
        cost_basis: AiUsageCostBasis::CatalogEstimate,
    }
}
fn file(now: u64, enabled: bool, rows: Vec<AiUsageDailyRow>) -> AiUsageBridgeFile {
    let integration_status = if enabled {
        AiUsageAvailability::Available
    } else {
        AiUsageAvailability::Disabled
    };
    let freshness = if enabled {
        SnapshotFreshness::Fresh
    } else {
        SnapshotFreshness::Unavailable
    };
    AiUsageBridgeFile {
        schema_version: AI_USAGE_BRIDGE_SCHEMA_VERSION,
        publisher_version: "0.1.0".to_owned(),
        sequence: 1,
        published_at_unix_ms: now,
        collected_at_unix_ms: now,
        environment: CollectionEnvironment::Host,
        retention_days: 90,
        bucket_timezone: "utc".to_owned(),
        coverage: AI_USAGE_COVERAGE.to_owned(),
        subscriptions: AiUsageSubscriptionsSection {
            providers: vec![AiUsageSubscriptionProvider {
                provider: AI_USAGE_PROVIDER_OPENCODE.to_owned(),
                enabled,
                availability: integration_status,
                freshness,
                last_sync_unix_ms: enabled.then_some(now),
                plan: None,
                windows: if enabled {
                    vec![AiUsageLimitWindow {
                        key: "rolling".to_owned(),
                        label: "5-hour".to_owned(),
                        status: "ok".to_owned(),
                        used_percent: Some(30.0),
                        remaining_percent: Some(70.0),
                        resets_at_unix_sec: Some(now / 1000 + 3600),
                        window_duration_minutes: None,
                    }]
                } else {
                    Vec::new()
                },
                unsupported_fields: Vec::new(),
                error: None,
            }],
        },
        account_usage: AiUsageAccountUsageSection {
            providers: vec![AiUsageAccountProvider {
                provider: AI_USAGE_PROVIDER_OPENCODE.to_owned(),
                enabled,
                availability: integration_status,
                freshness,
                last_sync_unix_ms: enabled.then_some(now),
                daily: Vec::new(),
                summary: None,
                supported_fields: vec!["limits".to_owned()],
                unsupported_fields: vec!["provider_model_breakdown".to_owned()],
                error: None,
            }],
        },
        project_usage: AiUsageProjectUsageSection {
            availability: integration_status,
            freshness,
            coverage: AI_USAGE_COVERAGE.to_owned(),
            monitoring_since_unix_ms: enabled.then_some(now - 1000),
            history_start_date: rows.first().map(|row| row.day.clone()),
            history_end_date: rows.last().map(|row| row.day.clone()),
            history_truncated: false,
            daily: rows,
            truncated: false,
            error: None,
        },
        integrations: vec![AiUsageIntegration {
            id: AI_USAGE_INTEGRATION_LOCAL.to_owned(),
            enabled,
            status: integration_status,
            freshness,
            last_attempt_unix_ms: enabled.then_some(now),
            last_success_unix_ms: enabled.then_some(now),
            backoff_until_unix_ms: None,
            supported_fields: vec!["project_attribution".to_owned()],
            unsupported_fields: Vec::new(),
            error: None,
        }],
        truncated: false,
        error: None,
    }
}
async fn call(config: &AiUsageMetadataConfig) -> ProtocolResponse {
    process_request_with_infrastructure_workspace_and_ai_usage(
        &request(),
        &ProjectDiscoveryConfig::default(),
        &AgentMonitoringConfig::default(),
        &OpenSpecCollectionConfig::default(),
        &SystemConfig::default(),
        &DockerConfig::default(),
        &WorkspaceMetadataConfig::default(),
        config,
    )
    .await
}
fn metadata(response: &ProtocolResponse) -> &moto_dev_center_core::AiUsageMetadataStatus {
    let ProtocolResult::Ok {
        ai_usage_metadata, ..
    } = &response.result
    else {
        panic!("expected ok")
    };
    ai_usage_metadata.as_ref().expect("metadata")
}

#[tokio::test]
async fn disabled_and_missing_bridge_states_are_truthful() {
    let response = call(&config(None)).await;
    assert_eq!(
        metadata(&response).source,
        moto_dev_center_core::AiUsageSource::Disabled
    );
    assert_eq!(
        metadata(&response).availability,
        AiUsageAvailability::Disabled
    );
    match response.result {
        ProtocolResult::Ok { ai_usage, .. } => assert!(ai_usage.is_none()),
        _ => panic!(),
    }
    let dir = TempDir::new("disabled", 0o700);
    let now = 1_700_000_000_000_u64;
    write_ai_usage_snapshot_atomic(
        dir.path(),
        &file(now, false, Vec::new()),
        None,
        effective_uid(),
    )
    .unwrap();
    let response = call(&config(Some(dir.path()))).await;
    assert_eq!(
        metadata(&response).availability,
        AiUsageAvailability::Disabled
    );
    assert_eq!(
        metadata(&response).freshness,
        SnapshotFreshness::Unavailable
    );
}

#[tokio::test]
async fn fresh_stale_and_unsafe_snapshots_are_handled() {
    let dir = TempDir::new("fresh", 0o700);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    write_ai_usage_snapshot_atomic(
        dir.path(),
        &file(now, true, vec![row("2024-01-01")]),
        None,
        effective_uid(),
    )
    .unwrap();
    let response = call(&config(Some(dir.path()))).await;
    let meta = metadata(&response);
    assert_eq!(meta.availability, AiUsageAvailability::Available);
    assert_eq!(meta.freshness, SnapshotFreshness::Fresh);
    match &response.result {
        ProtocolResult::Ok {
            ai_usage: Some(file),
            ..
        } => {
            assert_eq!(file.environment, CollectionEnvironment::Host);
            assert_eq!(file.project_usage.daily.len(), 1);
            assert_eq!(file.subscriptions.providers[0].windows.len(), 1);
        }
        other => panic!("unexpected: {other:?}"),
    }
    // Stale snapshot stays readable.
    let stale = TempDir::new("stale", 0o700);
    let old = now - 60_000;
    write_ai_usage_snapshot_atomic(
        stale.path(),
        &file(old, true, vec![row("2024-01-01")]),
        None,
        effective_uid(),
    )
    .unwrap();
    let response = call(&config(Some(stale.path()))).await;
    assert_eq!(metadata(&response).freshness, SnapshotFreshness::Stale);
    assert!(matches!(
        response.result,
        ProtocolResult::Ok {
            ai_usage: Some(_),
            ..
        }
    ));
    // Symlink rejected.
    let bad = TempDir::new("bad", 0o700);
    symlink(
        stale.path().join("snapshot.json"),
        bad.path().join("snapshot.json"),
    )
    .unwrap();
    let response = call(&config(Some(bad.path()))).await;
    assert_eq!(
        metadata(&response).availability,
        AiUsageAvailability::Unavailable
    );
    assert!(metadata(&response).error.is_some());
    // Wrong permissions rejected.
    let wrong = TempDir::new("wrong", 0o755);
    let response = call(&config(Some(wrong.path()))).await;
    assert_eq!(
        metadata(&response).availability,
        AiUsageAvailability::Unavailable
    );
}

#[tokio::test]
async fn oversized_usage_response_trims_history_preserving_limits_and_integrations() {
    let dir = TempDir::new("oversized", 0o700);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut rows = Vec::new();
    for day in 0..200 {
        let mut row = row(&moto_dev_center_workspace::ai_usage::format_day(
            19_000 + day,
        ));
        row.model = Some(format!("model-{}", "x".repeat(100)));
        rows.push(row);
    }
    write_ai_usage_snapshot_atomic(dir.path(), &file(now, true, rows), None, effective_uid())
        .unwrap();
    let response = call(&config(Some(dir.path()))).await;
    let bytes = serde_json::to_vec(&response).unwrap();
    assert!(bytes.len() <= MAX_RESPONSE_BYTES);
    match response.result {
        ProtocolResult::Ok {
            ai_usage: Some(file),
            ai_usage_metadata: Some(meta),
            ..
        } => {
            assert!(file.truncated);
            assert!(file.project_usage.history_truncated);
            assert!(!file.subscriptions.providers[0].windows.is_empty());
            assert!(!file.integrations.is_empty());
            assert!(meta.truncated || meta.partial || meta.history_truncated);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

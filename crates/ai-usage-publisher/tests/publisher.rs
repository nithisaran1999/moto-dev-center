use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moto_dev_center_ai_usage_publisher::config::{
    CodexConfig, Config, LocalConfig, OpenCodeConfig, WorkspaceBridgeInputConfig, effective_uid,
};
use moto_dev_center_ai_usage_publisher::local::sync_local;
use moto_dev_center_ai_usage_publisher::providers::ProviderError;
use moto_dev_center_ai_usage_publisher::providers::codex::{CodexRpc, sync_codex};
use moto_dev_center_ai_usage_publisher::providers::opencode::{
    HttpResponse, OpenCodeTransport, parse_export_csv, parse_usage_body, sync_opencode,
};
use moto_dev_center_ai_usage_publisher::publish::{build_snapshot, publish_once};
use moto_dev_center_ai_usage_publisher::store::{load_meters, open_store, prune_expired};
use moto_dev_center_core::{
    AI_USAGE_PROVIDER_CODEX, AI_USAGE_PROVIDER_OPENCODE, AiUsageAvailability, AiUsageEventRecord,
    AiUsageSourceKind, CollectionEnvironment, DiscoveredProject, ProjectDiscoverySnapshot,
    ProjectWorktree, RemoteInfo, RemoteProvider, WorkingTreeStatus,
};
use moto_dev_center_workspace::ai_usage_bridge::read_validated_ai_usage_snapshot;
use moto_dev_center_workspace::bridge::{
    BridgeAccess, SNAPSHOT_FILE_NAME, effective_uid as ws_uid, write_snapshot_atomic,
};
use serde_json::{Value, json};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);
impl TempDir {
    fn new(label: &str, mode: u32) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-ai-publisher-{}-{id}-{label}",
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

fn base_config(state: &Path, bridge: &Path) -> Config {
    Config {
        metadata_dir: bridge.to_path_buf(),
        metadata_group_gid: None,
        owner_uid: effective_uid(),
        state_dir: state.to_path_buf(),
        publish_interval: Duration::from_secs(30),
        max_snapshot_bytes: 262_144,
        retention_days: 90,
        max_response_bytes: 2_097_152,
        max_retries: 3,
        backoff_base: Duration::from_secs(15),
        backoff_max: Duration::from_secs(900),
        opencode: OpenCodeConfig {
            enabled: false,
            credential_file: None,
            meter_interval: Duration::from_secs(300),
            export_interval: Duration::from_secs(900),
            export_ranges: vec!["7d".to_owned()],
            timeout: Duration::from_secs(10),
        },
        codex: CodexConfig {
            enabled: false,
            binary: PathBuf::from("/nonexistent/codex"),
            codex_home: Some(state.join("codex")),
            poll_interval: Duration::from_secs(300),
            timeout: Duration::from_secs(5),
        },
        local: LocalConfig {
            enabled: false,
            dir: None,
            owner_uid: None,
            group_gid: None,
            interval: Duration::from_secs(60),
        },
        workspace_bridge: WorkspaceBridgeInputConfig {
            dir: None,
            group_gid: None,
            owner_uid: None,
        },
    }
}

fn write_event_file(dir: &Path, event: &AiUsageEventRecord, mode: u32) {
    let path = dir.join(format!("usage-{}.json", event.event_id));
    fs::write(&path, serde_json::to_vec(event).unwrap()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
}

fn event(id: char, occurred: u64) -> AiUsageEventRecord {
    AiUsageEventRecord {
        schema_version: 1,
        event_id: id.to_string().repeat(64),
        agent_type: "pi".to_owned(),
        source_kind: AiUsageSourceKind::AssistantMessage,
        workspace_path: "/tmp/demo".to_owned(),
        session_key: "s".repeat(32),
        occurred_at_unix_ms: occurred,
        observed_at_unix_ms: occurred + 100,
        provider: Some("anthropic".to_owned()),
        model: Some("claude".to_owned()),
        input_tokens: 100,
        output_tokens: 20,
        cache_read_tokens: 50,
        cache_write_tokens: 5,
        reasoning_tokens: Some(10),
        cost_nano_usd: Some(1_000),
        cost_basis: moto_dev_center_core::AiUsageCostBasis::CatalogEstimate,
        request_count: 1,
    }
}

fn usage_json() -> Vec<u8> {
    br#"{"usage":{"rolling":{"status":"ok","percent":30,"resetsAt":"2026-11-21T15:00:00.000Z"},"weekly":{"status":"rate-limited","percent":100,"resetsAt":"2026-11-23T00:00:00.000Z"},"monthly":{"status":"ok","percent":50,"resetsAt":"2026-12-01T00:00:00.000Z"}}}"#.to_vec()
}

fn export_csv(input: u64, cost_micro: u64) -> Vec<u8> {
    format!("day,user_type,user_id,user_name,provider,model,requests,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents,cost_usd\r\n2026-11-24,member,user_1,alice@example.com,opencode,claude,2,{input},20,10,5,5,{cost_micro},0.01\r\n").into_bytes()
}

struct MockOpencode {
    usage: Result<HttpResponse, ProviderError>,
    export: Result<HttpResponse, ProviderError>,
}
impl OpenCodeTransport for MockOpencode {
    fn fetch_usage(&self, _credential: &str) -> Result<HttpResponse, ProviderError> {
        self.usage.clone()
    }
    fn fetch_export(&self, _credential: &str, _range: &str) -> Result<HttpResponse, ProviderError> {
        self.export.clone()
    }
}
fn ok_json(body: Vec<u8>) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status: 200,
        content_type: "application/json".to_owned(),
        retry_after: None,
        body,
    })
}
fn ok_csv(body: Vec<u8>) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status: 200,
        content_type: "text/csv; charset=utf-8".to_owned(),
        retry_after: None,
        body,
    })
}
fn status_response(
    status: u16,
    content_type: &str,
    retry: Option<&str>,
) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status,
        content_type: content_type.to_owned(),
        retry_after: retry.map(str::to_owned),
        body: Vec::new(),
    })
}

#[test]
fn disabled_snapshot_is_explicit_and_bridge_round_trips() {
    let state = TempDir::new("state", 0o700);
    let bridge = TempDir::new("bridge", 0o700);
    let config = base_config(state.path(), bridge.path());
    let connection = open_store(state.path(), effective_uid()).unwrap();
    let file = publish_once(&config, &connection, 1, 1_700_000_000_000).unwrap();
    assert_eq!(file.schema_version, 1);
    assert_eq!(file.environment, CollectionEnvironment::Container);
    assert!(file.integrations.iter().all(|item| !item.enabled));
    assert_eq!(
        file.project_usage.availability,
        AiUsageAvailability::Disabled
    );
    let read = read_validated_ai_usage_snapshot(
        bridge.path(),
        &BridgeAccess {
            group_gid: None,
            owner_uid: Some(effective_uid()),
            max_file_bytes: 262_144,
        },
    )
    .unwrap();
    assert_eq!(read.sequence, 1);
    let serialized = serde_json::to_string(&read).unwrap();
    assert!(!serialized.contains("opencode-api-key"));
    assert!(!serialized.contains("alice@example.com"));
}

#[test]
fn opencode_upserts_updated_daily_totals_and_handles_rate_limits() {
    let state = TempDir::new("state-opencode", 0o700);
    let bridge = TempDir::new("bridge-opencode", 0o700);
    let cred_dir = TempDir::new("cred", 0o700);
    let cred = cred_dir.path().join("key");
    fs::write(&cred, "oc_test_secret\n").unwrap();
    fs::set_permissions(&cred, fs::Permissions::from_mode(0o600)).unwrap();
    let mut config = base_config(state.path(), bridge.path());
    config.opencode.enabled = true;
    config.opencode.credential_file = Some(cred.clone());
    config.opencode.export_ranges = vec!["7d".to_owned(), "30d".to_owned()];
    let mut connection = open_store(state.path(), effective_uid()).unwrap();
    let mock = MockOpencode {
        usage: ok_json(usage_json()),
        export: ok_csv(export_csv(1000, 150_000_000)),
    };
    sync_opencode(
        &mut connection,
        &config.opencode,
        &mock,
        effective_uid(),
        1_700_000_000_000,
    )
    .unwrap();
    let file = build_snapshot(&config, &connection, 1, 1_700_000_000_100).unwrap();
    let opencode_sub = file
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(opencode_sub.availability, AiUsageAvailability::Available);
    assert_eq!(opencode_sub.windows.len(), 3);
    let opencode_account = file
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(opencode_account.daily.len(), 1);
    assert_eq!(opencode_account.daily[0].input_tokens, Some(1000));
    assert_eq!(opencode_account.daily[0].cost_nano_usd, Some(1_500_000_000));
    assert_eq!(
        opencode_account.daily[0].cost_basis,
        moto_dev_center_core::AiUsageCostBasis::ProviderReported
    );
    let serialized = serde_json::to_string(&file).unwrap();
    assert!(!serialized.contains("alice@example.com"));
    assert!(!serialized.contains("oc_test_secret"));

    // Re-import updated totals for same day replaces (does not add) values.
    let updated = MockOpencode {
        usage: ok_json(usage_json()),
        export: ok_csv(export_csv(2000, 200_000_000)),
    };
    sync_opencode(
        &mut connection,
        &config.opencode,
        &updated,
        effective_uid(),
        1_700_000_100_000,
    )
    .unwrap();
    let file = build_snapshot(&config, &connection, 2, 1_700_000_100_100).unwrap();
    let opencode_account = file
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(opencode_account.daily.len(), 1);
    assert_eq!(opencode_account.daily[0].input_tokens, Some(2000));
    assert_eq!(opencode_account.daily[0].cost_nano_usd, Some(2_000_000_000));

    // Rate limit returns sanitized retryable state; data preserved and partial status.
    let limited = MockOpencode {
        usage: status_response(429, "application/json", Some("120")),
        export: status_response(503, "text/csv", None),
    };
    let error = sync_opencode(
        &mut connection,
        &config.opencode,
        &limited,
        effective_uid(),
        1_700_000_200_000,
    )
    .unwrap_err();
    assert_eq!(error.category, "opencode_rate_limit");
    assert_eq!(error.retry_after, Some(Duration::from_secs(120)));
    let file = build_snapshot(&config, &connection, 3, 1_700_000_200_100).unwrap();
    let opencode_sub = file
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(opencode_sub.availability, AiUsageAvailability::Partial);
    assert_eq!(opencode_sub.windows.len(), 3);
    assert!(!serialized.contains("alice@example.com"));
}

#[test]
fn opencode_rejects_unsafe_credentials_and_malformed_contracts() {
    let bad = TempDir::new("bad-cred", 0o700);
    let path = bad.path().join("key");
    fs::write(&path, "secret").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let mut config = base_config(bad.path(), bad.path());
    config.opencode.enabled = true;
    config.opencode.credential_file = Some(path);
    let mut connection = open_store(bad.path(), effective_uid()).unwrap();
    let mock = MockOpencode {
        usage: ok_json(usage_json()),
        export: ok_csv(export_csv(1, 1)),
    };
    let error =
        sync_opencode(&mut connection, &config.opencode, &mock, effective_uid(), 1).unwrap_err();
    assert_eq!(error.category, "credential_permissions");

    assert!(parse_usage_body(br#"{"usage":{"rolling":{"status":"ok","percent":120,"resetsAt":"2026-11-21T15:00:00.000Z"}}}"#).is_err());
    assert!(parse_export_csv(b"day,provider\n2026-01-01,x\n").is_err());
    assert!(parse_export_csv(b"day,user_type,user_id,user_name,provider,model,requests,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents,cost_usd\r\nbad,u,u,n,p,m,1,1,1,1,1,1,1,0.01\r\n").is_err());
}

struct MockCodex {
    responses: VecDeque<Result<Value, ProviderError>>,
    calls: Vec<String>,
}
impl CodexRpc for MockCodex {
    fn request(&mut self, method: &str, _params: Value) -> Result<Value, ProviderError> {
        self.calls.push(method.to_owned());
        self.responses
            .pop_front()
            .unwrap_or_else(|| Err(ProviderError::new("mock", "no response", false)))
    }
    fn notify(&mut self, method: &str, _params: Value) -> Result<(), ProviderError> {
        self.calls.push(method.to_owned());
        Ok(())
    }
}

#[test]
fn codex_sync_handles_nullable_fields_and_unsupported_usage() {
    let state = TempDir::new("state-codex", 0o700);
    let bridge = TempDir::new("bridge-codex", 0o700);
    let mut config = base_config(state.path(), bridge.path());
    config.codex.enabled = true;
    let mut connection = open_store(state.path(), effective_uid()).unwrap();
    let rpc = MockCodex {
        responses: VecDeque::from(vec![
            Ok(json!({})),
            Ok(json!({"account": {"type": "chatgpt", "planType": "plus"}})),
            Ok(
                json!({"rateLimitsByLimitId": {"codex": {"limitId": "codex", "limitName": null, "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1730947200}, "secondary": null}}}),
            ),
            Ok(
                json!({"summary": {"lifetimeTokens": 1234567, "peakDailyTokens": null}, "dailyUsageBuckets": [{"startDate": "2026-06-18", "tokens": 12345}]}),
            ),
        ]),
        calls: Vec::new(),
    };
    sync_codex(&mut connection, rpc, 1_700_000_000_000).unwrap();
    let file = build_snapshot(&config, &connection, 1, 1_700_000_000_100).unwrap();
    let codex_sub = file
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(codex_sub.plan.as_deref(), Some("plus"));
    assert_eq!(codex_sub.windows.len(), 1);
    assert_eq!(codex_sub.windows[0].used_percent, Some(25.0));
    let codex_account = file
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(codex_account.daily[0].total_tokens, Some(12345));
    assert_eq!(codex_account.daily[0].requests, None);
    assert_eq!(
        codex_account.daily[0].cost_status,
        moto_dev_center_core::AiUsageCostStatus::Unavailable
    );
    assert_eq!(
        codex_account.summary.as_ref().unwrap().lifetime_tokens,
        Some(1234567)
    );
    assert_eq!(
        codex_account.summary.as_ref().unwrap().peak_daily_tokens,
        None
    );
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"provider_model_breakdown".to_owned())
    );

    // Unsupported account usage still returns rate limits with explicit unsupported capability.
    let rpc = MockCodex {
        responses: VecDeque::from(vec![
            Ok(json!({})),
            Ok(json!({})),
            Ok(
                json!({"rateLimits": {"limitId": "codex", "primary": {"usedPercent": 10, "windowDurationMins": 300, "resetsAt": 1}}}),
            ),
            Err(ProviderError::unsupported(
                "codex_method_not_found",
                "method not found",
            )),
        ]),
        calls: Vec::new(),
    };
    sync_codex(&mut connection, rpc, 1_700_000_100_000).unwrap();
    let file = build_snapshot(&config, &connection, 2, 1_700_000_100_100).unwrap();
    let codex_account = file
        .account_usage
        .providers
        .iter()
        .find(|p| p.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(codex_account.availability, AiUsageAvailability::Unsupported);
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"account_usage".to_owned())
    );
}

#[test]
fn local_group_input_associates_with_workspace_snapshot_dedups_and_retains() {
    let root = TempDir::new("local-root", 0o700);
    let state = root.path().join("state");
    let bridge = root.path().join("bridge");
    let workspace_bridge = root.path().join("workspace-bridge");
    let local_dir = root.path().join("local");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(&bridge).unwrap();
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(&workspace_bridge).unwrap();
    fs::set_permissions(&workspace_bridge, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(&local_dir).unwrap();
    fs::set_permissions(&local_dir, fs::Permissions::from_mode(0o750)).unwrap();
    let uid = effective_uid();
    let gid = fs::metadata(&local_dir).unwrap().gid();
    let project = ProjectDiscoverySnapshot {
        collected_at_unix_ms: 1,
        environment: CollectionEnvironment::Host,
        projects: vec![DiscoveredProject {
            name: "demo".to_owned(),
            path: "/tmp/demo".to_owned(),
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
                sanitized_url: None,
            },
            worktrees: vec![ProjectWorktree {
                path: "/tmp/demo-wt".to_owned(),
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
                lifecycle: None,
            }],
        }],
        truncated: false,
    };
    let workspace_file = moto_dev_center_core::WorkspaceMetadataFile {
        schema_version: 1,
        publisher_version: "0.1.0".to_owned(),
        sequence: 1,
        published_at_unix_ms: 1000,
        collected_at_unix_ms: 1000,
        domains: moto_dev_center_core::WorkspaceMetadataDomains {
            projects: moto_dev_center_core::WorkspaceDomainSnapshot {
                status: moto_dev_center_core::WorkspaceDomainStatus::Available,
                snapshot: Some(project),
                error: None,
                truncated: false,
            },
            openspec: moto_dev_center_core::WorkspaceDomainSnapshot {
                status: moto_dev_center_core::WorkspaceDomainStatus::Available,
                snapshot: Some(moto_dev_center_core::OpenSpecSnapshot {
                    collected_at_unix_ms: 1000,
                    environment: CollectionEnvironment::Host,
                    changes: Vec::new(),
                    truncated: false,
                }),
                error: None,
                truncated: false,
            },
            agents: moto_dev_center_core::WorkspaceDomainSnapshot {
                status: moto_dev_center_core::WorkspaceDomainStatus::Available,
                snapshot: Some(moto_dev_center_core::AgentMonitoringSnapshot {
                    collected_at_unix_ms: 1000,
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
    };
    write_snapshot_atomic(&workspace_bridge, &workspace_file, None, ws_uid()).unwrap();
    let mut config = base_config(&state, &bridge);
    config.local.enabled = true;
    config.local.dir = Some(local_dir.clone());
    config.local.owner_uid = Some(uid);
    config.local.group_gid = Some(gid);
    config.workspace_bridge = WorkspaceBridgeInputConfig {
        dir: Some(workspace_bridge),
        group_gid: None,
        owner_uid: Some(ws_uid()),
    };
    let now = 1_700_000_000_000_u64;
    let ev = event('a', now - 1000);
    write_event_file(&local_dir, &ev, 0o640);
    let connection = open_store(&state, uid).unwrap();
    let outcome = sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
    assert_eq!(outcome.inserted, 1);
    assert!(!outcome.partial());
    // Second scan sees same immutable file but SQLite dedup prevents double counting.
    sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
    // Invalid/symlink/wrong-mode file is skipped and marked partial without leaking.
    let bad = root.path().join("bad.json");
    fs::write(&bad, "{}").unwrap();
    std::os::unix::fs::symlink(&bad, local_dir.join("usage-bad.json")).unwrap();
    let bad_file = local_dir.join("usage-wrong.json");
    fs::write(&bad_file, "{}").unwrap();
    fs::set_permissions(&bad_file, fs::Permissions::from_mode(0o644)).unwrap();
    let outcome = sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
    assert_eq!(outcome.invalid, 2);
    assert!(outcome.partial());
    let file = build_snapshot(&config, &connection, 1, now).unwrap();
    assert_eq!(
        file.project_usage.availability,
        AiUsageAvailability::Partial
    );
    assert_eq!(file.project_usage.daily.len(), 1);
    let row = &file.project_usage.daily[0];
    assert_eq!(
        row.workspace_match,
        moto_dev_center_core::AiUsageWorkspaceMatch::Project
    );
    assert_eq!(row.project_name.as_deref(), Some("demo"));
    assert_eq!(row.input_tokens, 100);
    assert_eq!(row.total_tokens, 175);
    assert_eq!(row.session_key.as_deref(), Some("s".repeat(32).as_str()));
    // Retention prunes old local events and account rows.
    prune_expired(&connection, now + 100 * 86_400_000, 1).unwrap();
    let file = build_snapshot(&config, &connection, 2, now + 100 * 86_400_000).unwrap();
    assert!(file.project_usage.daily.is_empty());
    // Reopen store preserves schema/settings.
    drop(connection);
    let reopened = open_store(&state, uid).unwrap();
    assert!(reopened.execute_batch("PRAGMA user_version").is_ok());
    assert_eq!(
        reopened
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        fs::metadata(state.join("usage.sqlite3"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn snapshot_trims_history_and_validation_rejects_bad_bridge_permissions() {
    let root = TempDir::new("trim-root", 0o700);
    let state = root.path().join("state");
    let bridge = root.path().join("bridge");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(&bridge).unwrap();
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
    let mut config = base_config(&state, &bridge);
    config.opencode.enabled = true;
    config.max_snapshot_bytes = 5000;
    let mut connection = open_store(&state, effective_uid()).unwrap();
    for day in 0..200 {
        let date = moto_dev_center_workspace::ai_usage::format_day(19_000 + day);
        let row = moto_dev_center_core::AiUsageAccountDailyRow {
            day: date,
            provider_name: Some("opencode".to_owned()),
            model: Some("model".to_owned()),
            requests: Some(1),
            total_tokens: Some(100),
            input_tokens: Some(100),
            output_tokens: Some(0),
            cache_read_tokens: Some(0),
            cache_write_tokens_5m: Some(0),
            cache_write_tokens_1h: Some(0),
            cache_write_tokens: Some(0),
            cost_nano_usd: Some(1),
            cost_status: moto_dev_center_core::AiUsageCostStatus::Available,
            cost_basis: moto_dev_center_core::AiUsageCostBasis::ProviderReported,
        };
        moto_dev_center_ai_usage_publisher::store::upsert_account_daily(
            &mut connection,
            AI_USAGE_PROVIDER_OPENCODE,
            &[row],
            1000,
        )
        .unwrap();
    }
    let file = build_snapshot(&config, &connection, 1, 1_700_000_000_000).unwrap();
    let bytes = serde_json::to_vec(&file).unwrap();
    assert!(bytes.len() <= config.max_snapshot_bytes);
    assert!(file.truncated);
    let account = file
        .account_usage
        .providers
        .iter()
        .find(|p| p.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert!(account.daily.len() < 200);
    // Wrong bridge mode fails closed on read.
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o755)).unwrap();
    let error = read_validated_ai_usage_snapshot(
        &bridge,
        &BridgeAccess {
            group_gid: None,
            owner_uid: Some(effective_uid()),
            max_file_bytes: 262_144,
        },
    )
    .unwrap_err();
    assert!(!error.to_string().is_empty());
    let _ = SNAPSHOT_FILE_NAME;
}

#[test]
fn sqlite_store_rejects_unknown_schema_version_and_reopen_preserves_permissions() {
    let root = TempDir::new("schema-root", 0o700);
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let connection = open_store(&state, effective_uid()).unwrap();
    connection
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    drop(connection);
    let error = open_store(&state, effective_uid()).unwrap_err();
    assert!(error.contains("schema version"));
    let db_path = state.join("usage.sqlite3");
    let metadata = fs::metadata(&db_path).unwrap();
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
}

#[test]
fn stdio_codex_app_server_fixture_uses_only_allowlisted_methods() {
    use moto_dev_center_ai_usage_publisher::providers::codex::{
        ReadOnlyCodexSession, StdioCodexRpc, sync_codex,
    };
    let root = TempDir::new("codex-stdio", 0o700);
    let script = root.path().join("mock-codex");
    fs::write(
        &script,
        r#"#!/usr/bin/env python3
import json, sys
for raw in sys.stdin:
    raw = raw.strip()
    if not raw:
        continue
    message = json.loads(raw)
    method = message.get("method")
    ident = message.get("id")
    if method == "initialize":
        print(json.dumps({"id": ident, "result": {"userAgent": "mock-codex"}}), flush=True)
    elif method == "initialized":
        continue
    elif method == "account/rateLimits/read":
        print(json.dumps({"id": ident, "result": {"rateLimits": {"primary": {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1700003600}}}}), flush=True)
    elif method == "account/usage/read":
        print(json.dumps({"id": ident, "result": {"summary": {"lifetimeTokens": None, "peakDailyTokens": None, "longestRunningTurnSec": 42, "currentStreakDays": None, "longestStreakDays": None}, "dailyUsageBuckets": None}}), flush=True)
    else:
        print(json.dumps({"id": ident, "error": {"code": -32601, "message": "method not found"}}), flush=True)
"#,
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let mut connection = open_store(&state, effective_uid()).unwrap();
    let rpc = StdioCodexRpc::spawn(&script, None, std::time::Duration::from_secs(5)).unwrap();
    let mut session = ReadOnlyCodexSession::open(rpc).unwrap();
    let report = session.read().unwrap();
    assert_eq!(report.windows.len(), 1);
    assert_eq!(report.windows[0].used_percent, Some(12.0));
    assert_eq!(report.summary.as_ref().unwrap().lifetime_tokens, None);
    assert_eq!(
        report.summary.as_ref().unwrap().longest_running_turn_sec,
        Some(42)
    );
    let rpc = StdioCodexRpc::spawn(&script, None, std::time::Duration::from_secs(5)).unwrap();
    sync_codex(&mut connection, rpc, 1_700_000_000_000).unwrap();
    let meters = load_meters(&connection).unwrap();
    assert_eq!(meters.len(), 1);
    assert_eq!(meters[0].0, AI_USAGE_PROVIDER_CODEX);
}

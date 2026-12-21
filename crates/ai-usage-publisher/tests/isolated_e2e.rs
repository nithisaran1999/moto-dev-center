use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use moto_dev_center_ai_usage_publisher::config::{
    CodexConfig, Config, LocalConfig, OpenCodeConfig, WorkspaceBridgeInputConfig, effective_uid,
};
use moto_dev_center_ai_usage_publisher::local::sync_local;
use moto_dev_center_ai_usage_publisher::providers::ProviderError;
use moto_dev_center_ai_usage_publisher::providers::codex::{
    StdioCodexRpc, parse_account_usage, record_codex_spawn_failure, sync_codex,
};
use moto_dev_center_ai_usage_publisher::providers::opencode::{
    HttpResponse, OpenCodeTransport, sync_opencode,
};
use moto_dev_center_ai_usage_publisher::publish::{build_snapshot, publish_once};
use moto_dev_center_ai_usage_publisher::store::{open_store, prune_expired};
use moto_dev_center_core::{
    AI_USAGE_PROVIDER_CODEX, AI_USAGE_PROVIDER_OPENCODE, AgentMonitoringSnapshot,
    AiUsageAvailability, AiUsageCostBasis, AiUsageCostStatus, AiUsageEventRecord,
    AiUsageSourceKind, AiUsageWorkspaceMatch, CollectionEnvironment, DiscoveredProject,
    OpenSpecSnapshot, ProjectDiscoverySnapshot, ProjectWorktree, RemoteInfo, RemoteProvider,
    SnapshotFreshness, WorkingTreeStatus, WorkspaceDomainSnapshot, WorkspaceDomainStatus,
    WorkspaceMetadataDomains, WorkspaceMetadataFile,
};
use moto_dev_center_workspace::ai_usage::format_day;
use moto_dev_center_workspace::ai_usage_bridge::read_validated_ai_usage_snapshot;
use moto_dev_center_workspace::bridge::{BridgeAccess, write_snapshot_atomic};
use serde_json::json;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct FixtureRoot {
    path: PathBuf,
    keep: bool,
}
impl FixtureRoot {
    fn new(label: &str) -> Self {
        if let Ok(raw) = std::env::var("MOTO_AI_USAGE_E2E_KEEP_DIR") {
            let path = PathBuf::from(raw);
            assert!(
                path.starts_with("/tmp") && path != Path::new("/tmp"),
                "keep directory must be a dedicated /tmp directory"
            );
            if path.exists() {
                fs::remove_dir_all(&path).unwrap();
            }
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            return Self { path, keep: true };
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-ai-isolated-e2e-{}-{id}-{label}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self { path, keep: false }
    }
    fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn make_dir(path: &Path, mode: u32) {
    fs::create_dir_all(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn write_file(path: &Path, bytes: &[u8], mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn run_git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Synthetic E2E")
        .env("GIT_AUTHOR_EMAIL", "e2e@example.invalid")
        .env("GIT_COMMITTER_NAME", "Synthetic E2E")
        .env("GIT_COMMITTER_EMAIL", "e2e@example.invalid")
        .args(args)
        .output()
        .expect("git command");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

fn rfc3339_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn workspace_snapshot(
    root: &Path,
    project_path: &str,
    worktree_path: &str,
) -> WorkspaceMetadataFile {
    let now = now_ms();
    let clean = WorkingTreeStatus {
        clean: true,
        staged: 0,
        unstaged: 0,
        untracked: 0,
        conflicted: 0,
        has_conflicts: false,
    };
    let projects = ProjectDiscoverySnapshot {
        collected_at_unix_ms: now,
        environment: CollectionEnvironment::Container,
        projects: vec![DiscoveredProject {
            name: "demo".to_owned(),
            path: project_path.to_owned(),
            branch: Some("main".to_owned()),
            detached_head: false,
            head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            working_tree: clean.clone(),
            remote: RemoteInfo {
                provider: RemoteProvider::Unknown,
                sanitized_url: None,
            },
            worktrees: vec![ProjectWorktree {
                path: worktree_path.to_owned(),
                branch: Some("feature".to_owned()),
                detached_head: false,
                head_commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
                working_tree: clean,
                lifecycle: None,
            }],
        }],
        truncated: false,
    };
    let _ = root;
    WorkspaceMetadataFile {
        schema_version: 1,
        publisher_version: "0.1.0-e2e".to_owned(),
        sequence: 1,
        published_at_unix_ms: now,
        collected_at_unix_ms: now,
        domains: WorkspaceMetadataDomains {
            projects: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(projects),
                error: None,
                truncated: false,
            },
            openspec: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(OpenSpecSnapshot {
                    collected_at_unix_ms: now,
                    environment: CollectionEnvironment::Container,
                    changes: Vec::new(),
                    truncated: false,
                }),
                error: None,
                truncated: false,
            },
            agents: WorkspaceDomainSnapshot {
                status: WorkspaceDomainStatus::Available,
                snapshot: Some(AgentMonitoringSnapshot {
                    collected_at_unix_ms: now,
                    environment: CollectionEnvironment::Container,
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

fn base_config(root: &Path, gid: u32) -> Config {
    let uid = effective_uid();
    Config {
        metadata_dir: root.join("bridge"),
        metadata_group_gid: None,
        owner_uid: uid,
        state_dir: root.join("state"),
        publish_interval: Duration::from_secs(30),
        max_snapshot_bytes: 262_144,
        retention_days: 90,
        max_response_bytes: 2_097_152,
        max_retries: 3,
        backoff_base: Duration::from_secs(1),
        backoff_max: Duration::from_secs(5),
        opencode: OpenCodeConfig {
            enabled: true,
            credential_file: Some(root.join("credentials/opencode-api-key")),
            meter_interval: Duration::from_secs(30),
            export_interval: Duration::from_secs(60),
            export_ranges: vec!["7d".to_owned(), "30d".to_owned()],
            timeout: Duration::from_millis(500),
        },
        codex: CodexConfig {
            enabled: true,
            binary: root.join("mock-codex"),
            codex_home: Some(root.join("codex-home")),
            poll_interval: Duration::from_secs(30),
            timeout: Duration::from_millis(300),
        },
        local: LocalConfig {
            enabled: true,
            dir: Some(root.join("local-input")),
            owner_uid: Some(uid),
            group_gid: Some(gid),
            interval: Duration::from_secs(5),
        },
        workspace_bridge: WorkspaceBridgeInputConfig {
            dir: Some(root.join("workspace-bridge")),
            group_gid: None,
            owner_uid: Some(uid),
        },
    }
}

const MOCK_CODEX_SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, sys, time
base = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(base, "codex-args.log"), "a") as f:
    f.write(" ".join(sys.argv[1:]) + "\n")
    f.write("CODEX_HOME=" + os.environ.get("CODEX_HOME", "") + "\n")
mode = "normal"
mode_path = os.path.join(base, "codex-mode")
if os.path.exists(mode_path):
    mode = open(mode_path).read().strip()
def log(method, ident):
    with open(os.path.join(base, "codex-methods.log"), "a") as f:
        f.write(f"{method} id={ident}\n")
for raw in sys.stdin:
    raw = raw.strip()
    if not raw:
        continue
    message = json.loads(raw)
    method = message.get("method")
    ident = message.get("id")
    log(method, ident)
    if method == "initialize":
        print(json.dumps({"id": ident, "result": {"userAgent": "mock-codex-e2e"}}), flush=True)
    elif method == "initialized":
        continue
    elif method == "account/read":
        if mode == "auth_error":
            print(json.dumps({"id": ident, "error": {"code": -32000, "message": "authentication required; login expired"}}), flush=True)
        else:
            print(json.dumps({"id": ident, "result": {"account": {"type": "chatgpt", "planType": "plus"}}}), flush=True)
    elif method == "account/rateLimits/read":
        if mode == "timeout":
            time.sleep(5)
            continue
        if mode == "unexpected_request":
            print(json.dumps({"method": "item/commandExecution/requestApproval", "id": 999, "params": {"reason": "synthetic"}}), flush=True)
            continue
        if mode == "auth_error":
            print(json.dumps({"id": ident, "error": {"code": -32000, "message": "authentication required: login expired"}}), flush=True)
        else:
            primary = int(time.time()) + 7200
            secondary = int(time.time()) + 604800
            if mode == "nullable":
                result = {"rateLimits": {"limitId": "codex", "limitName": None, "primary": {"usedPercent": 12.5, "windowDurationMins": 300, "resetsAt": primary}, "secondary": None}}
            else:
                result = {"rateLimitsByLimitId": {"codex": {"limitId": "codex", "limitName": None, "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": primary}, "secondary": {"usedPercent": 40, "windowDurationMins": 10080, "resetsAt": secondary}, "rateLimitReachedType": None}}}
            print(json.dumps({"id": ident, "result": result}), flush=True)
    elif method == "account/usage/read":
        if mode == "unsupported_usage":
            print(json.dumps({"id": ident, "error": {"code": -32601, "message": "method not found"}}), flush=True)
        elif mode == "nullable":
            print(json.dumps({"id": ident, "result": {"summary": {"lifetimeTokens": None, "peakDailyTokens": None, "longestRunningTurnSec": None, "currentStreakDays": None, "longestStreakDays": None}, "dailyUsageBuckets": None}}), flush=True)
        else:
            today = time.strftime("%Y-%m-%d", time.gmtime())
            yesterday = time.strftime("%Y-%m-%d", time.gmtime(time.time() - 86400))
            print(json.dumps({"id": ident, "result": {"summary": {"lifetimeTokens": 1234567, "peakDailyTokens": None, "longestRunningTurnSec": 540, "currentStreakDays": 8, "longestStreakDays": 14}, "dailyUsageBuckets": [{"startDate": today, "tokens": 12345}, {"startDate": yesterday, "tokens": 6789}]}}), flush=True)
    else:
        print(json.dumps({"id": ident, "error": {"code": -32601, "message": "method not found"}}), flush=True)
"#;

struct MockOpencode {
    expected_credential: String,
    usage: Result<HttpResponse, ProviderError>,
    export: Result<HttpResponse, ProviderError>,
}
impl OpenCodeTransport for MockOpencode {
    fn fetch_usage(&self, credential: &str) -> Result<HttpResponse, ProviderError> {
        if credential != self.expected_credential {
            return Err(ProviderError::new(
                "credential_mismatch",
                "synthetic OpenCode credential mismatch",
                false,
            ));
        }
        self.usage.clone()
    }
    fn fetch_export(&self, credential: &str, _range: &str) -> Result<HttpResponse, ProviderError> {
        if credential != self.expected_credential {
            return Err(ProviderError::new(
                "credential_mismatch",
                "synthetic OpenCode credential mismatch",
                false,
            ));
        }
        self.export.clone()
    }
}

fn ok_json(body: &str) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status: 200,
        content_type: "application/json".to_owned(),
        retry_after: None,
        body: body.as_bytes().to_vec(),
    })
}
fn ok_csv(body: &str) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status: 200,
        content_type: "text/csv; charset=utf-8".to_owned(),
        retry_after: None,
        body: body.as_bytes().to_vec(),
    })
}
fn error_response(status: u16, retry_after: Option<&str>) -> Result<HttpResponse, ProviderError> {
    Ok(HttpResponse {
        status,
        content_type: "application/json".to_owned(),
        retry_after: retry_after.map(str::to_owned),
        body: Vec::new(),
    })
}

fn opencode_usage(reset_base: u64, rolling: f64, weekly: f64, monthly: f64) -> String {
    format!(
        r#"{{"usage":{{"rolling":{{"status":"ok","percent":{rolling},"resetsAt":"{}"}},"weekly":{{"status":"controlled","percent":{weekly},"resetsAt":"{}"}},"monthly":{{"status":"ok","percent":{monthly},"resetsAt":"{}"}}}}}}"#,
        rfc3339_utc(reset_base + 5 * 3600),
        rfc3339_utc(reset_base + 2 * 86_400),
        rfc3339_utc(reset_base + 20 * 86_400),
    )
}

fn export_csv(today: &str, yesterday: &str, updated: bool) -> String {
    let (requests, input, output, cache_read, write_5m, write_1h, cost_micro, cost_usd) = if updated
    {
        (14, 1400, 280, 600, 120, 60, 180_000_000, "1.8")
    } else {
        (10, 1000, 200, 500, 100, 50, 151_233_480, "1.5123348")
    };
    format!(
        "day,user_type,user_id,user_name,provider,model,requests,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents,cost_usd\r\n\
{today},member,user_1,alice@example.com,opencode,claude-sonnet,{requests},{input},{output},{cache_read},{write_5m},{write_1h},{cost_micro},{cost_usd}\r\n\
{today},service_account,svc_1,CI,opencode,claude-sonnet,2,200,50,0,0,0,100,0.000001\r\n\
{today},member,user_1,alice@example.com,opencode,gpt-5-mini,3,300,30,0,0,0,5000000,0.05\r\n\
{yesterday},member,user_1,alice@example.com,opencode,claude-sonnet,5,500,100,250,25,25,25000000,0.25\r\n"
    )
}

fn write_local_event(dir: &Path, event: &AiUsageEventRecord, file_name: Option<&str>, mode: u32) {
    let name = file_name
        .map(str::to_owned)
        .unwrap_or_else(|| format!("usage-{}.json", event.event_id));
    let path = dir.join(name);
    write_file(&path, &serde_json::to_vec(event).unwrap(), mode);
}

#[allow(clippy::too_many_arguments)]
fn local_event(
    id: char,
    workspace: &str,
    session: char,
    occurred: u64,
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    cost: u64,
) -> AiUsageEventRecord {
    AiUsageEventRecord {
        schema_version: 1,
        event_id: id.to_string().repeat(64),
        agent_type: "pi".to_owned(),
        source_kind: AiUsageSourceKind::AssistantMessage,
        workspace_path: workspace.to_owned(),
        session_key: session.to_string().repeat(32),
        occurred_at_unix_ms: occurred,
        observed_at_unix_ms: occurred + 100,
        provider: Some("anthropic".to_owned()),
        model: Some("claude-sonnet-4".to_owned()),
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
        reasoning_tokens: Some(10),
        cost_nano_usd: Some(cost),
        cost_basis: AiUsageCostBasis::CatalogEstimate,
        request_count: 1,
    }
}

fn set_codex_mode(root: &Path, mode: &str) {
    write_file(&root.join("codex-mode"), mode.as_bytes(), 0o600);
}

fn run_codex_sync(
    _root: &Path,
    connection: &mut rusqlite::Connection,
    config: &Config,
    now: u64,
) -> Result<(), ProviderError> {
    match StdioCodexRpc::spawn(
        &config.codex.binary,
        config.codex.codex_home.as_deref(),
        config.codex.timeout,
    ) {
        Ok(rpc) => sync_codex(connection, rpc, now),
        Err(error) => {
            record_codex_spawn_failure(connection, now, &error);
            Err(error)
        }
    }
}

fn record_codex_failure(
    connection: &rusqlite::Connection,
    now_unix_ms: u64,
    error: &ProviderError,
) {
    moto_dev_center_ai_usage_publisher::store::record_integration_failure(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        now_unix_ms,
        None,
        &error.message,
        &["limits", "daily_tokens", "lifetime_summary"],
        &[
            "provider_model_breakdown",
            "requests",
            "cache_tokens",
            "reported_cost",
        ],
    )
    .unwrap();
}

fn refresh_runtime_integrations(connection: &rusqlite::Connection, now_unix_ms: u64) {
    // Control helper mirrors a fresh publisher sync timestamp without changing fixture payloads.
    moto_dev_center_ai_usage_publisher::store::record_integration_success(
        connection,
        AI_USAGE_PROVIDER_OPENCODE,
        now_unix_ms,
        &[
            "limits",
            "daily_tokens",
            "requests",
            "cache_tokens",
            "provider_model",
            "cost",
        ],
        &[],
    )
    .unwrap();
    moto_dev_center_ai_usage_publisher::store::record_integration_success(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        now_unix_ms,
        &["limits", "daily_tokens", "lifetime_summary"],
        &[
            "provider_model_breakdown",
            "requests",
            "cache_tokens",
            "reported_cost",
        ],
    )
    .unwrap();
}

fn next_sequence(root: &Path) -> u64 {
    read_validated_ai_usage_snapshot(
        &root.join("bridge"),
        &BridgeAccess {
            group_gid: None,
            owner_uid: Some(effective_uid()),
            max_file_bytes: 262_144,
        },
    )
    .map_or(1, |file| file.sequence.saturating_add(1))
}

#[test]
fn isolated_e2e_fixture_control() {
    let Ok(mode) = std::env::var("MOTO_AI_USAGE_E2E_CONTROL") else {
        return;
    };
    let root = PathBuf::from(
        std::env::var("MOTO_AI_USAGE_E2E_KEEP_DIR")
            .expect("control mode requires MOTO_AI_USAGE_E2E_KEEP_DIR"),
    );
    let gid = fs::metadata(&root).unwrap().gid();
    let config = base_config(&root, gid);
    let uid = effective_uid();
    let mut connection = open_store(&root.join("state"), uid).unwrap();
    let now = now_ms();
    match mode.as_str() {
        "republish" => {
            // Clear synthetic partial marker if present by syncing clean local input.
            let _ = sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
            refresh_runtime_integrations(&connection, now);
            let seq = next_sequence(&root);
            let file = publish_once(&config, &connection, seq, now).unwrap();
            assert_eq!(file.schema_version, 1);
        }
        "partial" => {
            write_file(
                &root.join("local-input/usage-unsafe.json"),
                br#"{"not":"valid"}"#,
                0o644,
            );
            let outcome =
                sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
            assert!(outcome.partial());
            let seq = next_sequence(&root);
            let file = publish_once(&config, &connection, seq, now).unwrap();
            assert_eq!(
                file.project_usage.availability,
                AiUsageAvailability::Partial
            );
        }
        "recover" => {
            let unsafe_path = root.join("local-input/usage-unsafe.json");
            if unsafe_path.exists() {
                fs::remove_file(unsafe_path).unwrap();
            }
            let outcome =
                sync_local(&connection, &config.local, &config.workspace_bridge, now).unwrap();
            assert!(!outcome.partial());
            let seq = next_sequence(&root);
            let file = publish_once(&config, &connection, seq, now).unwrap();
            assert_eq!(
                file.project_usage.availability,
                AiUsageAvailability::Available
            );
        }
        other => panic!("unknown control mode {other}"),
    }
    let _ = (&mut connection, &config.local, &config.workspace_bridge);
}

#[test]
fn isolated_e2e_synthetic_providers_local_api_fixture() {
    if std::env::var("MOTO_AI_USAGE_E2E_CONTROL").is_ok() {
        return;
    }
    let fixture = FixtureRoot::new("full");
    let root = fixture.path();
    let uid = effective_uid();
    let gid = fs::metadata(root).unwrap().gid();
    let project_dir = root.join("projects/demo");
    let worktree_dir = root.join("worktrees/demo-feature");
    let project_path = project_dir.to_string_lossy().to_string();
    let worktree_path = worktree_dir.to_string_lossy().to_string();

    for dir in [
        "bridge",
        "state",
        "workspace-bridge",
        "codex-home",
        "credentials",
        "agent-status",
    ] {
        make_dir(&root.join(dir), 0o700);
    }
    make_dir(&root.join("local-input"), 0o750);
    fs::create_dir_all(root.join("projects")).unwrap();
    fs::set_permissions(root.join("projects"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(root.join("worktrees")).unwrap();
    fs::set_permissions(root.join("worktrees"), fs::Permissions::from_mode(0o755)).unwrap();

    // Synthetic project, linked worktree, and OpenSpec change for existing pages.
    make_dir(&project_dir, 0o755);
    write_file(
        &project_dir.join("README.md"),
        b"# Synthetic demo repo\n",
        0o644,
    );
    write_file(
        &project_dir.join("openspec/changes/verify-change/proposal.md"),
        b"# Synthetic verification change\n",
        0o644,
    );
    write_file(
        &project_dir.join("openspec/changes/verify-change/tasks.md"),
        b"- [x] 1.1 Synthetic complete\n- [ ] 1.2 Synthetic pending\n",
        0o644,
    );
    run_git(&project_dir, &["init", "-b", "main"]);
    run_git(&project_dir, &["add", "."]);
    run_git(&project_dir, &["commit", "-m", "synthetic initial commit"]);
    run_git(
        &project_dir,
        &["worktree", "add", "-b", "feature", &worktree_path],
    );

    // Agent status record for existing Agents page.
    write_file(
        &root.join("agent-status/pi-synthetic.json"),
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "agent_type": "pi",
            "session_id": "synthetic-e2e-session",
            "workspace_path": project_path,
            "state": "working",
            "status_updated_at_unix_ms": now_ms(),
            "heartbeat_unix_ms": now_ms()
        }))
        .unwrap(),
        0o600,
    );

    // Workspace metadata snapshot for local Pi association.
    write_snapshot_atomic(
        &root.join("workspace-bridge"),
        &workspace_snapshot(root, &project_path, &worktree_path),
        None,
        uid,
    )
    .unwrap();

    // Synthetic provider credentials/process fixtures (no real credentials/network).
    let opencode_secret = "oc_e2e_synthetic_secret_NOT_A_REAL_KEY";
    write_file(
        &root.join("credentials/opencode-api-key"),
        format!("{opencode_secret}\n").as_bytes(),
        0o600,
    );
    let codex_secret = "codex_e2e_synthetic_auth_NOT_REAL";
    write_file(
        &root.join("codex-home/auth.json"),
        format!("{{\"synthetic_token\":\"{codex_secret}\"}}").as_bytes(),
        0o600,
    );
    write_file(
        &root.join("mock-codex"),
        MOCK_CODEX_SCRIPT.as_bytes(),
        0o755,
    );
    set_codex_mode(root, "normal");

    let config = base_config(root, gid);
    let mut connection = open_store(&config.state_dir, uid).unwrap();
    prune_expired(&connection, now_ms(), config.retention_days).unwrap();
    let now = now_ms();
    let today = format_day((now / 86_400_000) as i64);
    let yesterday = format_day((now / 86_400_000) as i64 - 1);
    let reset_base = now / 1000;

    // --- OpenCode: meters, CSV aggregation, upsert idempotency, replacement, failures/recovery ---
    let initial_usage = opencode_usage(reset_base, 30.0, 100.0, 50.0);
    let initial_csv = export_csv(&today, &yesterday, false);
    let initial_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: ok_json(&initial_usage),
        export: ok_csv(&initial_csv),
    };
    sync_opencode(&mut connection, &config.opencode, &initial_mock, uid, now).unwrap();
    let snapshot = build_snapshot(&config, &connection, 1, now).unwrap();
    let opencode = snapshot
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(opencode.availability, AiUsageAvailability::Available);
    assert_eq!(opencode.windows.len(), 3);
    let expected_labels = ["5-hour", "Weekly", "Monthly"];
    let expected_used = [30.0, 100.0, 50.0];
    let expected_remaining = [70.0, 0.0, 50.0];
    let expected_resets = [
        reset_base + 5 * 3600,
        reset_base + 2 * 86_400,
        reset_base + 20 * 86_400,
    ];
    for (index, window) in opencode.windows.iter().enumerate() {
        assert_eq!(window.label, expected_labels[index]);
        assert_eq!(window.used_percent, Some(expected_used[index]));
        assert_eq!(window.remaining_percent, Some(expected_remaining[index]));
        assert_eq!(window.resets_at_unix_sec, Some(expected_resets[index]));
    }
    let account = snapshot
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(account.availability, AiUsageAvailability::Available);
    assert_eq!(account.daily.len(), 3);
    let claude_today = account
        .daily
        .iter()
        .find(|row| row.day == today && row.model.as_deref() == Some("claude-sonnet"))
        .unwrap();
    assert_eq!(claude_today.provider_name.as_deref(), Some("opencode"));
    assert_eq!(claude_today.requests, Some(12));
    assert_eq!(claude_today.input_tokens, Some(1200));
    assert_eq!(claude_today.output_tokens, Some(250));
    assert_eq!(claude_today.cache_read_tokens, Some(500));
    assert_eq!(claude_today.cache_write_tokens_5m, Some(100));
    assert_eq!(claude_today.cache_write_tokens_1h, Some(50));
    assert_eq!(claude_today.cache_write_tokens, Some(150));
    assert_eq!(claude_today.total_tokens, Some(2100));
    assert_eq!(claude_today.cost_nano_usd, Some(1_512_335_800));
    assert_eq!(claude_today.cost_status, AiUsageCostStatus::Available);
    assert_eq!(claude_today.cost_basis, AiUsageCostBasis::ProviderReported);
    let gpt_today = account
        .daily
        .iter()
        .find(|row| row.day == today && row.model.as_deref() == Some("gpt-5-mini"))
        .unwrap();
    assert_eq!(gpt_today.requests, Some(3));
    assert_eq!(gpt_today.cost_nano_usd, Some(50_000_000));
    let claude_yesterday = account
        .daily
        .iter()
        .find(|row| row.day == yesterday && row.model.as_deref() == Some("claude-sonnet"))
        .unwrap();
    assert_eq!(claude_yesterday.requests, Some(5));
    assert_eq!(claude_yesterday.cost_nano_usd, Some(250_000_000));

    // Repeated import across two ranges must not double count.
    let repeat_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: ok_json(&initial_usage),
        export: ok_csv(&initial_csv),
    };
    sync_opencode(
        &mut connection,
        &config.opencode,
        &repeat_mock,
        uid,
        now + 1000,
    )
    .unwrap();
    let repeated = build_snapshot(&config, &connection, 2, now + 1000).unwrap();
    let repeated_account = repeated
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(repeated_account.daily.len(), 3);
    assert_eq!(
        repeated_account
            .daily
            .iter()
            .find(|row| row.day == today && row.model.as_deref() == Some("claude-sonnet"))
            .unwrap()
            .input_tokens,
        Some(1200)
    );

    // Updated daily aggregates replace existing keys instead of appending.
    let updated_csv = export_csv(&today, &yesterday, true);
    let updated_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: ok_json(&initial_usage),
        export: ok_csv(&updated_csv),
    };
    sync_opencode(
        &mut connection,
        &config.opencode,
        &updated_mock,
        uid,
        now + 2000,
    )
    .unwrap();
    let updated = build_snapshot(&config, &connection, 3, now + 2000).unwrap();
    let updated_account = updated
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(updated_account.daily.len(), 3);
    let claude_updated = updated_account
        .daily
        .iter()
        .find(|row| row.day == today && row.model.as_deref() == Some("claude-sonnet"))
        .unwrap();
    assert_eq!(claude_updated.requests, Some(16));
    assert_eq!(claude_updated.input_tokens, Some(1600));
    assert_eq!(claude_updated.output_tokens, Some(330));
    assert_eq!(claude_updated.cache_read_tokens, Some(600));
    assert_eq!(claude_updated.cache_write_tokens_5m, Some(120));
    assert_eq!(claude_updated.cache_write_tokens_1h, Some(60));
    assert_eq!(claude_updated.total_tokens, Some(2710));
    assert_eq!(claude_updated.cost_nano_usd, Some(1_800_001_000));
    assert_eq!(
        updated_account
            .daily
            .iter()
            .find(|row| row.day == yesterday && row.model.as_deref() == Some("claude-sonnet"))
            .unwrap()
            .input_tokens,
        Some(500)
    );

    // Authentication failure (401), 429 Retry-After, malformed JSON/CSV, and recovery.
    let auth_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: error_response(401, None),
        export: error_response(401, None),
    };
    let error = sync_opencode(
        &mut connection,
        &config.opencode,
        &auth_mock,
        uid,
        now + 3000,
    )
    .unwrap_err();
    assert_eq!(error.category, "opencode_auth");
    assert!(!error.retryable);
    let after_auth = build_snapshot(&config, &connection, 4, now + 3000).unwrap();
    let auth_sub = after_auth
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(auth_sub.availability, AiUsageAvailability::Partial);
    assert_eq!(auth_sub.windows.len(), 3);
    assert!(
        auth_sub
            .error
            .as_deref()
            .unwrap_or("")
            .contains("invalid or expired")
    );
    let serialized_auth = serde_json::to_string(&after_auth).unwrap();
    assert!(!serialized_auth.contains(opencode_secret));
    assert!(!serialized_auth.contains("alice@example.com"));

    let rate_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: error_response(429, Some("120")),
        export: error_response(429, Some("120")),
    };
    let error = sync_opencode(
        &mut connection,
        &config.opencode,
        &rate_mock,
        uid,
        now + 4000,
    )
    .unwrap_err();
    assert_eq!(error.category, "opencode_rate_limit");
    assert_eq!(error.retry_after, Some(Duration::from_secs(120)));
    let after_rate = build_snapshot(&config, &connection, 5, now + 4000).unwrap();
    let rate_account = after_rate
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(rate_account.daily.len(), 3);
    assert_eq!(
        rate_account
            .daily
            .iter()
            .find(|row| row.day == today && row.model.as_deref() == Some("claude-sonnet"))
            .unwrap()
            .input_tokens,
        Some(1600)
    );

    let malformed_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: ok_json("{not valid json"),
        export: ok_csv("day,provider\n2026-01-01,opencode\n"),
    };
    let error = sync_opencode(
        &mut connection,
        &config.opencode,
        &malformed_mock,
        uid,
        now + 5000,
    )
    .unwrap_err();
    assert_eq!(error.category, "opencode_malformed");
    let after_malformed = build_snapshot(&config, &connection, 6, now + 5000).unwrap();
    assert_eq!(
        after_malformed
            .subscriptions
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
            .unwrap()
            .availability,
        AiUsageAvailability::Partial
    );
    // Recovery updates meters to new values and restores available/fresh.
    let recovered_usage = opencode_usage(reset_base, 35.0, 80.0, 45.0);
    let recovery_mock = MockOpencode {
        expected_credential: opencode_secret.to_owned(),
        usage: ok_json(&recovered_usage),
        export: ok_csv(&updated_csv),
    };
    sync_opencode(
        &mut connection,
        &config.opencode,
        &recovery_mock,
        uid,
        now + 6000,
    )
    .unwrap();
    let recovered = build_snapshot(&config, &connection, 7, now + 6000).unwrap();
    let recovered_sub = recovered
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
        .unwrap();
    assert_eq!(recovered_sub.availability, AiUsageAvailability::Available);
    assert_eq!(recovered_sub.freshness, SnapshotFreshness::Fresh);
    assert_eq!(recovered_sub.windows[0].used_percent, Some(35.0));
    assert_eq!(recovered_sub.windows[0].remaining_percent, Some(65.0));
    assert_eq!(recovered_sub.windows[1].used_percent, Some(80.0));
    assert_eq!(recovered_sub.windows[1].remaining_percent, Some(20.0));
    assert_eq!(recovered_sub.windows[2].used_percent, Some(45.0));
    assert_eq!(recovered_sub.windows[2].remaining_percent, Some(55.0));

    // --- ChatGPT/Codex mock App Server process ---
    let missing = StdioCodexRpc::spawn(
        &root.join("missing-codex"),
        config.codex.codex_home.as_deref(),
        config.codex.timeout,
    )
    .err()
    .expect("missing CLI fails closed");
    assert_eq!(missing.category, "codex_missing");
    assert!(
        !missing
            .message
            .contains(&root.to_string_lossy().to_string())
    );
    record_codex_spawn_failure(&connection, now + 7000, &missing);
    let after_missing = build_snapshot(&config, &connection, 8, now + 7000).unwrap();
    let missing_sub = after_missing
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(missing_sub.availability, AiUsageAvailability::Unavailable);
    assert!(missing_sub.error.as_deref().unwrap().contains("missing"));

    set_codex_mode(root, "normal");
    run_codex_sync(root, &mut connection, &config, now + 8000).unwrap();
    let codex_snapshot = build_snapshot(&config, &connection, 9, now + 8000).unwrap();
    let codex_sub = codex_snapshot
        .subscriptions
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(codex_sub.availability, AiUsageAvailability::Available);
    assert_eq!(codex_sub.plan.as_deref(), Some("plus"));
    assert_eq!(codex_sub.windows.len(), 2);
    assert_eq!(codex_sub.windows[0].key, "codex:primary");
    assert_eq!(codex_sub.windows[0].used_percent, Some(25.0));
    assert_eq!(codex_sub.windows[0].remaining_percent, Some(75.0));
    assert_eq!(codex_sub.windows[0].window_duration_minutes, Some(300));
    assert_eq!(codex_sub.windows[1].used_percent, Some(40.0));
    assert_eq!(codex_sub.windows[1].remaining_percent, Some(60.0));
    assert_eq!(codex_sub.windows[1].window_duration_minutes, Some(10080));
    let resets_primary = codex_sub.windows[0].resets_at_unix_sec.unwrap();
    let resets_secondary = codex_sub.windows[1].resets_at_unix_sec.unwrap();
    assert!(resets_primary >= now / 1000 + 7200 - 5);
    assert!(resets_secondary >= now / 1000 + 604800 - 5);
    let codex_account = codex_snapshot
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(codex_account.daily.len(), 2);
    assert_eq!(
        codex_account
            .daily
            .iter()
            .find(|row| row.day == today)
            .unwrap()
            .total_tokens,
        Some(12345)
    );
    assert_eq!(
        codex_account
            .daily
            .iter()
            .find(|row| row.day == yesterday)
            .unwrap()
            .total_tokens,
        Some(6789)
    );
    let summary = codex_account.summary.as_ref().unwrap();
    assert_eq!(summary.lifetime_tokens, Some(1_234_567));
    assert_eq!(summary.peak_daily_tokens, None);
    assert_eq!(summary.longest_running_turn_sec, Some(540));
    assert_eq!(summary.current_streak_days, Some(8));
    assert_eq!(summary.longest_streak_days, Some(14));
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"provider_model_breakdown".to_owned())
    );
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"requests".to_owned())
    );
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"cache_tokens".to_owned())
    );
    assert!(
        codex_account
            .unsupported_fields
            .contains(&"reported_cost".to_owned())
    );

    // Missing auth -> sanitized failure; unexpected server request rejected; timeout bounded; recovery.
    set_codex_mode(root, "auth_error");
    let error = run_codex_sync(root, &mut connection, &config, now + 9000).unwrap_err();
    assert_eq!(error.category, "codex_auth");
    assert!(error.message.contains("authentication"));
    record_codex_failure(&connection, now + 9000, &error);
    let after_auth_codex = build_snapshot(&config, &connection, 10, now + 9000).unwrap();
    assert_eq!(
        after_auth_codex
            .subscriptions
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
            .unwrap()
            .availability,
        AiUsageAvailability::Partial
    );

    set_codex_mode(root, "unexpected_request");
    let error = run_codex_sync(root, &mut connection, &config, now + 10_000).unwrap_err();
    assert_eq!(error.category, "codex_unexpected_request");
    assert!(!error.retryable);
    record_codex_failure(&connection, now + 10_000, &error);

    set_codex_mode(root, "timeout");
    let started = Instant::now();
    let error = run_codex_sync(root, &mut connection, &config, now + 11_000).unwrap_err();
    assert_eq!(error.category, "codex_timeout");
    assert!(error.retryable);
    assert!(started.elapsed() < Duration::from_secs(3));
    record_codex_failure(&connection, now + 11_000, &error);

    set_codex_mode(root, "unsupported_usage");
    run_codex_sync(root, &mut connection, &config, now + 12_000).unwrap();
    let unsupported = build_snapshot(&config, &connection, 11, now + 12_000).unwrap();
    let unsupported_account = unsupported
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    assert_eq!(
        unsupported_account.availability,
        AiUsageAvailability::Unsupported
    );
    assert!(
        unsupported_account
            .unsupported_fields
            .contains(&"account_usage".to_owned())
    );
    assert_eq!(unsupported_account.daily.len(), 2);
    assert_eq!(
        unsupported
            .subscriptions
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
            .unwrap()
            .windows
            .len(),
        2
    );

    // Nullable summary/daily parsing does not fabricate values.
    let (nullable_summary, nullable_daily) = parse_account_usage(&json!({
        "summary": {"lifetimeTokens": null, "peakDailyTokens": null, "longestRunningTurnSec": null, "currentStreakDays": null, "longestStreakDays": null},
        "dailyUsageBuckets": null
    }))
    .unwrap();
    let nullable_summary = nullable_summary.unwrap();
    assert_eq!(nullable_summary.lifetime_tokens, None);
    assert_eq!(nullable_summary.peak_daily_tokens, None);
    assert_eq!(nullable_summary.longest_running_turn_sec, None);
    assert!(nullable_daily.is_empty());

    set_codex_mode(root, "nullable");
    run_codex_sync(root, &mut connection, &config, now + 13_000).unwrap();
    let nullable_snapshot = build_snapshot(&config, &connection, 12, now + 13_000).unwrap();
    let nullable_account = nullable_snapshot
        .account_usage
        .providers
        .iter()
        .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
        .unwrap();
    let nullable_summary = nullable_account.summary.as_ref().unwrap();
    assert_eq!(nullable_summary.lifetime_tokens, None);
    assert_eq!(nullable_summary.longest_running_turn_sec, None);
    assert_eq!(nullable_account.daily.len(), 2);

    // Final Codex recovery mode, capturing exact allowed method sequence.
    fs::write(root.join("codex-methods.log"), b"").unwrap();
    fs::write(root.join("codex-args.log"), b"").unwrap();
    set_codex_mode(root, "normal");
    run_codex_sync(root, &mut connection, &config, now + 14_000).unwrap();
    let args_log = fs::read_to_string(root.join("codex-args.log")).unwrap();
    assert!(args_log.contains("app-server --listen stdio://"));
    assert!(args_log.contains(&format!(
        "CODEX_HOME={}",
        config.codex.codex_home.as_ref().unwrap().display()
    )));
    let methods_log = fs::read_to_string(root.join("codex-methods.log")).unwrap();
    let methods: Vec<&str> = methods_log
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(
        methods,
        vec![
            "initialize",
            "initialized",
            "account/read",
            "account/rateLimits/read",
            "account/usage/read"
        ]
    );
    for forbidden in [
        "thread/start",
        "turn/start",
        "shell",
        "exec",
        "login",
        "logout",
        "reset",
    ] {
        assert!(!methods_log.contains(forbidden));
    }

    // --- Local Pi events: synthetic sanitized events, exact association, dedup, unsafe rejection, persistence ---
    let event_project = local_event(
        'a',
        &project_path,
        '1',
        now - 3_600_000,
        100,
        20,
        50,
        5,
        1_000,
    );
    let event_worktree = local_event(
        'b',
        &worktree_path,
        '2',
        now - 7_200_000,
        200,
        40,
        100,
        10,
        2_000,
    );
    write_local_event(&root.join("local-input"), &event_project, None, 0o640);
    write_local_event(&root.join("local-input"), &event_worktree, None, 0o640);
    let outcome = sync_local(
        &connection,
        &config.local,
        &config.workspace_bridge,
        now + 15_000,
    )
    .unwrap();
    assert_eq!(outcome.scanned, 2);
    assert_eq!(outcome.inserted, 2);
    assert_eq!(outcome.invalid, 0);
    assert!(!outcome.partial());
    // Repeat scan and duplicate file with same event id must dedup.
    write_local_event(
        &root.join("local-input"),
        &event_project,
        Some("usage-copy.json"),
        0o640,
    );
    let outcome = sync_local(
        &connection,
        &config.local,
        &config.workspace_bridge,
        now + 15_100,
    )
    .unwrap();
    assert_eq!(outcome.scanned, 3);
    assert_eq!(outcome.inserted, 0);
    fs::remove_file(root.join("local-input/usage-copy.json")).unwrap();
    let local_snapshot = build_snapshot(&config, &connection, 13, now + 15_200).unwrap();
    assert_eq!(
        local_snapshot.project_usage.availability,
        AiUsageAvailability::Available
    );
    assert_eq!(local_snapshot.project_usage.daily.len(), 2);
    let project_row = local_snapshot
        .project_usage
        .daily
        .iter()
        .find(|row| row.workspace_path.as_deref() == Some(project_path.as_str()))
        .unwrap();
    assert_eq!(project_row.workspace_match, AiUsageWorkspaceMatch::Project);
    assert_eq!(project_row.project_name.as_deref(), Some("demo"));
    assert_eq!(
        project_row.project_path.as_deref(),
        Some(project_path.as_str())
    );
    assert_eq!(project_row.worktree_path, None);
    assert_eq!(project_row.branch.as_deref(), Some("main"));
    assert_eq!(project_row.input_tokens, 100);
    assert_eq!(project_row.output_tokens, 20);
    assert_eq!(project_row.cache_read_tokens, 50);
    assert_eq!(project_row.cache_write_tokens, 5);
    assert_eq!(project_row.total_tokens, 175);
    assert_eq!(project_row.request_count, 1);
    assert_eq!(project_row.cost_nano_usd, Some(1_000));
    assert_eq!(
        project_row.session_key.as_deref(),
        Some("1".repeat(32).as_str())
    );
    let worktree_row = local_snapshot
        .project_usage
        .daily
        .iter()
        .find(|row| row.workspace_path.as_deref() == Some(worktree_path.as_str()))
        .unwrap();
    assert_eq!(
        worktree_row.workspace_match,
        AiUsageWorkspaceMatch::Worktree
    );
    assert_eq!(worktree_row.project_name.as_deref(), Some("demo"));
    assert_eq!(
        worktree_row.project_path.as_deref(),
        Some(project_path.as_str())
    );
    assert_eq!(
        worktree_row.worktree_path.as_deref(),
        Some(worktree_path.as_str())
    );
    assert_eq!(worktree_row.branch.as_deref(), Some("feature"));
    assert_eq!(worktree_row.total_tokens, 350);

    // Private 0700 input directory is rejected in group mode; wrong group fails validation.
    fs::set_permissions(root.join("local-input"), fs::Permissions::from_mode(0o700)).unwrap();
    let permission_error = sync_local(
        &connection,
        &config.local,
        &config.workspace_bridge,
        now + 16_000,
    )
    .unwrap_err();
    assert!(permission_error.contains("mode"));
    fs::set_permissions(root.join("local-input"), fs::Permissions::from_mode(0o750)).unwrap();
    let wrong_group_error =
        moto_dev_center_workspace::ai_usage::validate_group_restricted_directory(
            &root.join("local-input"),
            uid,
            gid + 7,
            0o750,
            &[],
            None,
        )
        .unwrap_err();
    assert!(wrong_group_error.contains("group"));

    // Unsafe files (symlink, wrong mode, malformed schema, oversized, directory) are skipped and mark partial.
    let bad_file = root.join("local-input/usage-badmode.json");
    write_local_event(
        &root.join("local-input"),
        &event_project,
        Some("usage-badmode.json"),
        0o644,
    );
    write_file(&root.join("local-input/usage-badschema.json"), b"{}", 0o640);
    write_file(
        &root.join("local-input/usage-oversize.json"),
        &vec![b'x'; 5000],
        0o640,
    );
    symlink(
        root.join("local-input")
            .join(format!("usage-{}.json", event_project.event_id)),
        root.join("local-input/usage-symlink.json"),
    )
    .unwrap();
    make_dir(&root.join("local-input/usage-directory.json"), 0o750);
    let outcome = sync_local(
        &connection,
        &config.local,
        &config.workspace_bridge,
        now + 17_000,
    )
    .unwrap();
    assert_eq!(outcome.invalid, 5);
    assert!(outcome.partial());
    let partial_snapshot = build_snapshot(&config, &connection, 14, now + 17_200).unwrap();
    assert_eq!(
        partial_snapshot.project_usage.availability,
        AiUsageAvailability::Partial
    );
    assert!(partial_snapshot.project_usage.truncated);
    assert_eq!(partial_snapshot.project_usage.daily.len(), 2);
    for name in [
        "usage-badmode.json",
        "usage-badschema.json",
        "usage-oversize.json",
        "usage-symlink.json",
    ] {
        fs::remove_file(root.join("local-input").join(name)).unwrap();
    }
    fs::remove_dir(root.join("local-input/usage-directory.json")).unwrap();
    let _ = bad_file;
    let outcome = sync_local(
        &connection,
        &config.local,
        &config.workspace_bridge,
        now + 18_000,
    )
    .unwrap();
    assert_eq!(outcome.invalid, 0);
    assert!(!outcome.partial());
    let recovered_locals = build_snapshot(&config, &connection, 15, now + 18_200).unwrap();
    assert_eq!(
        recovered_locals.project_usage.availability,
        AiUsageAvailability::Available
    );

    // SQLite persistence across close/reopen and no double count after restart.
    drop(connection);
    let connection = open_store(&config.state_dir, uid).unwrap();
    let reopened = build_snapshot(&config, &connection, 16, now + 19_000).unwrap();
    assert_eq!(reopened.project_usage.daily.len(), 2);
    assert_eq!(
        reopened
            .project_usage
            .daily
            .iter()
            .map(|row| row.total_tokens)
            .sum::<u64>(),
        525
    );
    assert_eq!(
        reopened
            .account_usage
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
            .unwrap()
            .daily
            .len(),
        3
    );

    // Final fresh publish with all scopes available; persist fixture paths/values for live stack.
    let final_now = now_ms();
    let final_today = format_day((final_now / 86_400_000) as i64);
    let final_yesterday = format_day((final_now / 86_400_000) as i64 - 1);
    // Codex daily buckets use process current day; ensure final fixture has current day tokens.
    let final_snapshot = publish_once(&config, &connection, 42, final_now).unwrap();
    assert_eq!(final_snapshot.schema_version, 1);
    assert_eq!(final_snapshot.environment, CollectionEnvironment::Container);
    assert_eq!(final_snapshot.subscriptions.providers.len(), 2);
    assert_eq!(final_snapshot.account_usage.providers.len(), 2);
    assert_eq!(final_snapshot.project_usage.daily.len(), 2);
    assert_eq!(final_snapshot.integrations.len(), 3);
    assert!(
        final_snapshot
            .integrations
            .iter()
            .all(|item| item.enabled && item.status == AiUsageAvailability::Available)
    );
    let final_bytes = serde_json::to_vec(&final_snapshot).unwrap();
    let final_text = String::from_utf8_lossy(&final_bytes);
    for secret in [
        opencode_secret,
        codex_secret,
        "alice@example.com",
        "oc_e2e_synthetic",
    ] {
        assert!(!final_text.contains(secret), "leaked {secret}");
    }
    assert!(!final_text.contains("combined_total"));
    let db_bytes = fs::read(config.state_dir.join("usage.sqlite3")).unwrap();
    let db_text = String::from_utf8_lossy(&db_bytes);
    for secret in [opencode_secret, codex_secret, "alice@example.com"] {
        assert!(
            !db_text.contains(secret),
            "secret stored in sqlite: {secret}"
        );
    }
    assert_eq!(
        fs::metadata(config.state_dir.join("usage.sqlite3"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let read_back = read_validated_ai_usage_snapshot(
        &config.metadata_dir,
        &BridgeAccess {
            group_gid: None,
            owner_uid: Some(uid),
            max_file_bytes: 262_144,
        },
    )
    .unwrap();
    assert_eq!(read_back.sequence, 42);
    assert_eq!(read_back.project_usage.daily.len(), 2);
    assert_eq!(
        read_back
            .subscriptions
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_OPENCODE)
            .unwrap()
            .windows[0]
            .used_percent,
        Some(35.0)
    );
    assert_eq!(
        read_back
            .account_usage
            .providers
            .iter()
            .find(|provider| provider.provider == AI_USAGE_PROVIDER_CODEX)
            .unwrap()
            .summary
            .as_ref()
            .unwrap()
            .lifetime_tokens,
        Some(1_234_567)
    );

    if fixture.keep {
        write_file(
            &root.join("fixture-summary.json"),
            &serde_json::to_vec_pretty(&json!({
                "project_path": project_path,
                "worktree_path": worktree_path,
                "today": final_today,
                "yesterday": final_yesterday,
                "opencode_secret_marker": opencode_secret,
                "codex_secret_marker": codex_secret,
                "expected": {
                    "opencode": {"rolling": 35.0, "weekly": 80.0, "monthly": 45.0},
                    "codex": {"primary": 25.0, "secondary": 40.0, "lifetime_tokens": 1234567},
                    "local_total_tokens": 525,
                    "combined_scopes_must_not_exist": true
                },
                "published_at_unix_ms": final_now
            }))
            .unwrap(),
            0o600,
        );
    }
    let _ = gid;
}

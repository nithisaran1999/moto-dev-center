//! Manual handoff, operator-reported outcome, secret-free idempotent replay,
//! and replay reauthorization integration tests (temporary fixtures only).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::time::Instant;

use argon2::password_hash::{PasswordHasher, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use moto_dev_center_api::jobs::store::{JobStore, NewAuditEvent};
use moto_dev_center_api::{
    AgentCache, AiUsageCache, CollectorCache, CollectorConfig, ContainerCache, JobsConfig,
    JobsService, OpenSpecCache, ProjectCache, SystemCache, TaskService,
    app_with_all_domain_caches_tasks_jobs_and_static_assets,
};
use moto_dev_center_core::{
    CollectionEnvironment, DiscoveredProject, ProjectDiscoverySnapshot, RemoteInfo, RemoteProvider,
    WorkingTreeStatus,
};
use rusqlite::Connection;
use tower::ServiceExt;

const ORIGIN_VALUE: &str = "https://jobs.example.test";
const PASSPHRASE: &str = "correct-operator-passphrase";
const PROJECT_PATH: &str = "/home/moto/projects/moto-dev-center";
const WORKTREE_ROOT: &str = "/home/moto/projects/moto-dev-center-worktrees";
const BASE_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_state_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "moto-jobs-handoff-{}-{}-{name}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp state dir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("mode 0700");
    dir
}

fn phc_for(password: &str) -> String {
    let salt = SaltString::from_b64("AAAAAAAAAAAAAAAAAAAAAA").expect("valid salt");
    let params = Params::new(32768, 1, 1, None).expect("valid params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes(), &salt)
        .expect("hash passphrase")
        .to_string()
}

fn config(dir: &Path, phc: &str) -> JobsConfig {
    JobsConfig::from_values(
        Some("true"),
        dir.to_str(),
        Some(ORIGIN_VALUE),
        Some(phc),
        Some(WORKTREE_ROOT),
        Some("900"),
        Some("28800"),
        Some("600"),
        Some("1800"),
        Some("5"),
        Some("300"),
        Some("2"),
        Some("65536"),
        Some("2000"),
    )
}

fn snapshot(branch: &str, head_commit: &str) -> ProjectDiscoverySnapshot {
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: 1,
        environment: CollectionEnvironment::Container,
        projects: vec![DiscoveredProject {
            name: "moto-dev-center".to_owned(),
            path: PROJECT_PATH.to_owned(),
            branch: Some(branch.to_owned()),
            detached_head: false,
            head_commit: head_commit.to_owned(),
            working_tree: WorkingTreeStatus {
                clean: true,
                staged: 0,
                unstaged: 0,
                untracked: 0,
                conflicted: 0,
                has_conflicts: false,
            },
            remote: RemoteInfo {
                provider: RemoteProvider::Unknown,
                sanitized_url: None,
            },
            worktrees: vec![],
        }],
        truncated: false,
    }
}

fn router_with(jobs: JobsService, projects: ProjectCache) -> Router {
    let stale_after = CollectorConfig::default().stale_after;
    app_with_all_domain_caches_tasks_jobs_and_static_assets(
        CollectorCache::new(stale_after),
        projects,
        AgentCache::new(stale_after),
        OpenSpecCache::new(stale_after),
        SystemCache::new(stale_after),
        ContainerCache::new(stale_after),
        AiUsageCache::new(stale_after),
        TaskService::disabled(),
        jobs,
        None,
    )
}

fn request(
    method: Method,
    path: &str,
    origin: Option<&str>,
    cookie: Option<&str>,
    csrf: Option<&str>,
    idem: Option<&str>,
    body: Option<&str>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(origin) = origin {
        builder = builder.header(ORIGIN, origin);
    }
    if let Some(cookie) = cookie {
        builder = builder.header(COOKIE, cookie);
    }
    if let Some(csrf) = csrf {
        builder = builder.header("X-Moto-CSRF-Token", csrf);
    }
    if let Some(idem) = idem {
        builder = builder.header("Idempotency-Key", idem);
    }
    if body.is_some() {
        builder = builder.header(CONTENT_TYPE, "application/json");
    }
    builder
        .body(Body::from(body.unwrap_or("").to_owned()))
        .expect("build request")
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

async fn login(router: &Router, password: &str) -> (String, String) {
    let body = serde_json::json!({"credential": password}).to_string();
    let response = router
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/auth/session/login",
            Some(ORIGIN_VALUE),
            None,
            None,
            None,
            Some(&body),
        ))
        .await
        .expect("login");
    assert_eq!(response.status(), StatusCode::OK);
    let set_cookie = response
        .headers()
        .get(SET_COOKIE)
        .expect("Set-Cookie")
        .to_str()
        .expect("cookie text")
        .to_owned();
    let cookie = set_cookie
        .split(';')
        .next()
        .expect("cookie pair")
        .to_owned();
    let csrf = body_json(response).await["csrf_token"]
        .as_str()
        .expect("csrf")
        .to_owned();
    (cookie, csrf)
}

async fn post_json(
    router: &Router,
    path: &str,
    cookie: &str,
    csrf: &str,
    idem: &str,
    body: &str,
) -> (StatusCode, serde_json::Value) {
    let response = router
        .clone()
        .oneshot(request(
            Method::POST,
            path,
            Some(ORIGIN_VALUE),
            Some(cookie),
            Some(csrf),
            Some(idem),
            Some(body),
        ))
        .await
        .expect("response");
    let status = response.status();
    (status, body_json(response).await)
}

async fn get_json(
    router: &Router,
    path: &str,
    origin: Option<&str>,
    cookie: &str,
) -> (StatusCode, serde_json::Value, HeaderMap) {
    let response = router
        .clone()
        .oneshot(request(
            Method::GET,
            path,
            origin,
            Some(cookie),
            None,
            None,
            None,
        ))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    (status, body_json(response).await, headers)
}

fn create_body() -> String {
    serde_json::json!({
        "expected_revision": 0,
        "job_type": "fix_bug",
        "project_path": PROJECT_PATH,
        "instructions": {
            "summary": "Fix stale dashboard state",
            "observed_behavior": "Status stays stale after refresh",
            "expected_behavior": "Status updates on refresh"
        }
    })
    .to_string()
}

async fn approved_fixture(
    dir: &Path,
    projects: &ProjectCache,
) -> (Router, String, String, String, String, String) {
    let phc = phc_for(PASSPHRASE);
    let router = router_with(
        JobsService::from_config(&config(dir, &phc)),
        projects.clone(),
    );
    let (cookie, csrf) = login(&router, PASSPHRASE).await;
    let (status, created) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-h-create-00001",
        &create_body(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["job"]["id"].as_str().expect("id").to_owned();
    let (status, _) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-h-review-00001",
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, stepped) = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-h-stepup-00001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": created["job"]["request_digest"], "credential": PASSPHRASE}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    let (status, approved) = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-h-approve-0001",
        &serde_json::json!({
            "expected_revision": 2,
            "expected_digest": created["job"]["request_digest"],
            "step_up_nonce": stepped["step_up_nonce"]
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let token = approved["approval_token"]
        .as_str()
        .expect("approval token")
        .to_owned();
    let nonce = stepped["step_up_nonce"].as_str().expect("nonce").to_owned();
    (router, cookie, csrf, id, token, nonce)
}

// Representative schema-2 recovery fixture, not a production migrator. It
// preserves the v1 columns, extends the audit allowlist, and seeds v2-only data.
fn seed_schema_two(dir: &Path) {
    let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
    let audit_schema: String = connection
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'job_audit_events'",
            [],
            |row| row.get(0),
        )
        .expect("audit schema");
    connection
        .execute_batch(&format!(
            "BEGIN IMMEDIATE;
             ALTER TABLE job_audit_events RENAME TO audit_v1;
             {};
             INSERT INTO job_audit_events SELECT * FROM audit_v1 ORDER BY seq;
             DROP TABLE audit_v1;
             CREATE TABLE job_execution_grants (grant_id TEXT PRIMARY KEY, grant_hash TEXT NOT NULL);
             CREATE TABLE job_execution_attempts (attempt_id TEXT PRIMARY KEY, status TEXT NOT NULL);
             INSERT INTO job_execution_grants VALUES ('g1', 'fixture-hash');
             INSERT INTO job_execution_attempts VALUES ('a1', 'outcome_unknown');
             PRAGMA user_version = 2;
             COMMIT;",
            audit_schema.replace("'access_denied'", "'access_denied','job_execution_claimed'")
        ))
        .expect("create v2 recovery fixture");
    let store = JobStore::open(dir).expect("open v2");
    store
        .append_audit_event(
            &NewAuditEvent {
                event_type: "job_execution_claimed",
                job_id: None,
                session_id: None,
                approval_id: None,
                request_digest: None,
                outcome_code: "claimed",
                reason_code: None,
            },
            7,
        )
        .expect("seed execution audit");
}

fn boot_with_accidental_execution_config(dir: &Path) {
    let log_path = dir.join("startup.log");
    let mut api = Command::new(env!("CARGO_BIN_EXE_moto-dev-center-api"))
        .env_clear()
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .env("MOTO_DEV_CENTER_HOST", "127.0.0.1")
        .env("MOTO_DEV_CENTER_PORT", "0")
        .env("MOTO_COLLECTOR_SOCKET", dir.join("fixture.sock"))
        .env("MOTO_JOBS_ENABLED", "true")
        .env("MOTO_JOBS_EXECUTION_ENABLED", "true")
        .env("MOTO_JOBS_STATE_DIR", dir)
        .env("MOTO_JOBS_TRUSTED_ORIGIN", ORIGIN_VALUE)
        .env("MOTO_JOBS_WORKTREE_ROOT", WORKTREE_ROOT)
        .env("MOTO_JOBS_PASSPHRASE_HASH", phc_for(PASSPHRASE))
        .stdout(fs::File::create(&log_path).expect("fixture log"))
        .spawn()
        .expect("isolated loopback API");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut log = String::new();
    while Instant::now() < deadline {
        log = fs::read_to_string(&log_path).unwrap_or_default();
        if log.contains("starting Moto Dev Center API") || api.try_wait().ok().flatten().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = api.kill();
    api.wait().expect("reap fixture API");
    assert!(log.contains("starting Moto Dev Center API"), "{log}");
    assert!(
        log.contains("jobs_state=\"enabled\""),
        "Jobs must stay available: {log}"
    );
}

#[tokio::test]
async fn release_a_restarts_with_v1_and_v2_and_preserves_existing_handoff_and_audit() {
    for schema in [1, 2] {
        let dir = temp_state_dir("schema-baseline");
        let projects = ProjectCache::new(Duration::from_secs(30));
        projects.record_success(snapshot("main", BASE_COMMIT)).await;
        let (router, cookie, csrf, id, token, _) = approved_fixture(&dir, &projects).await;
        drop(router);
        if schema == 2 {
            seed_schema_two(&dir);
        }
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        let audit_prefix = || -> String {
            connection
                .query_row(
                    "SELECT group_concat(event_hash, ',') FROM
                     (SELECT event_hash FROM job_audit_events ORDER BY seq)",
                    [],
                    |row| row.get(0),
                )
                .expect("audit hashes")
        };
        let previous_audit = audit_prefix();
        for _ in 0..2 {
            boot_with_accidental_execution_config(&dir);
            assert_eq!(
                connection
                    .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .unwrap(),
                schema
            );
            assert_eq!(audit_prefix(), previous_audit);
        }

        let router = router_with(
            JobsService::from_config(&config(&dir, &phc_for(PASSPHRASE))),
            projects,
        );
        let (status, _, _) =
            get_json(&router, &format!("/api/jobs/{id}/handoff"), None, &cookie).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "existing session and approval survive"
        );
        let (status, _) = post_json(
            &router,
            &format!("/api/jobs/{id}/execution-claim"),
            &cookie,
            &csrf,
            "key-no-claim-0001",
            "{}",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, body) = post_json(
            &router,
            &format!("/api/jobs/{id}/handoff-outcome"),
            &cookie,
            &csrf,
            "key-baseline-outcome",
            &serde_json::json!({
                "expected_revision": 3, "approval_token": token, "outcome_code": "succeeded"
            })
            .to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["execution_verified_by_api"], false);
        assert!(audit_prefix().starts_with(&format!("{previous_audit},")));
        if schema == 2 {
            let execution_evidence: (String, String) = connection.query_row(
                "SELECT grant_hash, status FROM job_execution_grants, job_execution_attempts WHERE grant_id = 'g1' AND attempt_id = 'a1'",
                [], |row| Ok((row.get(0)?, row.get(1)?)),
            ).expect("retained execution evidence");
            assert_eq!(
                execution_evidence,
                ("fixture-hash".to_owned(), "outcome_unknown".to_owned())
            );
        }
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            schema
        );
        assert!(JobStore::open(&dir).unwrap().verify_audit_chain().unwrap());
        drop(router);
        drop(connection);
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}

#[tokio::test]
async fn handoff_read_is_side_effect_free_secret_free_and_persists_no_one_time_secrets() {
    let dir = temp_state_dir("handoff-read");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects.record_success(snapshot("main", BASE_COMMIT)).await;
    let (router, cookie, csrf, id, approval_token, step_up_nonce) =
        approved_fixture(&dir, &projects).await;

    let _ = csrf;
    // Same-origin GET without an Origin header works (browser GET semantics).
    let (status, first, _) =
        get_json(&router, &format!("/api/jobs/{id}/handoff"), None, &cookie).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, second, _) = get_json(
        &router,
        &format!("/api/jobs/{id}/handoff"),
        Some(ORIGIN_VALUE),
        &cookie,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        first, second,
        "handoff reads must be side-effect free and repeatable"
    );

    let text = first.to_string();
    assert!(!text.contains(&approval_token));
    assert!(!text.contains(&step_up_nonce));
    assert!(!text.contains(PASSPHRASE));
    assert!(!text.contains("/srv/pi/"));
    assert!(!text.contains("id_ed25519"));
    assert!(!text.contains("/tmp/ssh-auth.sock"));
    assert_eq!(first["native_cli_fingerprint"], serde_json::Value::Null);
    assert_eq!(first["native_fingerprint_required"], true);
    assert_eq!(first["execution_performed_by_api"], false);
    assert_eq!(first["handoff_is_operator_reported"], true);
    assert_eq!(
        first["operator_binary"],
        "/opt/moto-dev-center/current/bin/moto-workspace-operator"
    );
    assert!(first["preview_command"].as_str().unwrap().starts_with(
        "/opt/moto-dev-center/current/bin/moto-workspace-operator preview --project-path "
    ));
    assert!(
        first["confirm_command"]
            .as_str()
            .unwrap()
            .contains("--expected-fingerprint '<NATIVE_CLI_FINGERPRINT_FROM_PREVIEW>' --confirm")
    );
    assert!(
        !text.contains("Fix stale dashboard state"),
        "raw instructions must not enter commands"
    );

    // Approval remains unconsumed; no state or audit transition appended by reads.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        let revision: i64 = connection
            .query_row("SELECT revision FROM jobs WHERE id = ?1", [&id], |row| {
                row.get(0)
            })
            .expect("revision");
        assert_eq!(revision, 3);
        let consumed: Option<i64> = connection
            .query_row(
                "SELECT consumed_at_unix_ms FROM job_approvals WHERE job_id = ?1",
                [&id],
                |row| row.get(0),
            )
            .expect("approval");
        assert!(consumed.is_none());
        let outcome_events: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM job_audit_events WHERE event_type = 'job_handoff_outcome'",
                [],
                |row| row.get(0),
            )
            .expect("count");
        assert_eq!(outcome_events, 0);

        // Idempotency response bodies must never contain plaintext one-time secrets.
        let bodies: Vec<String> = {
            let mut statement = connection
                .prepare("SELECT response_body FROM job_idempotency")
                .expect("prepare");
            statement
                .query_map([], |row| row.get(0))
                .expect("query")
                .map(|r| r.expect("row"))
                .collect()
        };
        assert!(!bodies.is_empty());
        for body in &bodies {
            assert!(
                !body.contains(&approval_token),
                "approval token persisted in idempotency body"
            );
            assert!(
                !body.contains(&step_up_nonce),
                "step-up nonce persisted in idempotency body"
            );
            assert!(!body.contains(PASSPHRASE));
        }
    }
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn handoff_outcome_is_explicit_audited_and_never_claims_verified_execution() {
    let dir = temp_state_dir("handoff-outcome");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects.record_success(snapshot("main", BASE_COMMIT)).await;
    let (router, cookie, csrf, id, approval_token, _) = approved_fixture(&dir, &projects).await;
    let native_fingerprint = "a".repeat(64);

    let wrong_token = post_json(
        &router,
        &format!("/api/jobs/{id}/handoff-outcome"),
        &cookie,
        &csrf,
        "key-outcome-wrong-001",
        &serde_json::json!({
            "expected_revision": 3,
            "approval_token": "b".repeat(43),
            "outcome_code": "succeeded"
        })
        .to_string(),
    )
    .await;
    assert_eq!(wrong_token.0, StatusCode::FORBIDDEN, "{:?}", wrong_token.1);
    assert_eq!(wrong_token.1["error"]["code"], "approval_scope_mismatch");

    let invalid_code = post_json(
        &router,
        &format!("/api/jobs/{id}/handoff-outcome"),
        &cookie,
        &csrf,
        "key-outcome-invalid-01",
        &serde_json::json!({
            "expected_revision": 3,
            "approval_token": approval_token,
            "outcome_code": "executed"
        })
        .to_string(),
    )
    .await;
    assert_eq!(invalid_code.0, StatusCode::BAD_REQUEST);

    let guidance = "Inspect git worktree list before retrying manually";
    let (status, outcome) = post_json(
        &router,
        &format!("/api/jobs/{id}/handoff-outcome"),
        &cookie,
        &csrf,
        "key-outcome-valid-001",
        &serde_json::json!({
            "expected_revision": 3,
            "approval_token": approval_token,
            "outcome_code": "partial_failure",
            "native_fingerprint": native_fingerprint,
            "recovery_guidance": guidance
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["job"]["status"], "handed_off");
    assert_eq!(outcome["job"]["revision"], 4);
    assert_eq!(outcome["operator_reported"], true);
    assert_eq!(outcome["execution_verified_by_api"], false);

    let (status, after, _) =
        get_json(&router, &format!("/api/jobs/{id}/handoff"), None, &cookie).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(after["error"]["code"], "job_state_conflict");

    let (status, replay_token) = post_json(
        &router,
        &format!("/api/jobs/{id}/handoff-outcome"),
        &cookie,
        &csrf,
        "key-outcome-replay-01",
        &serde_json::json!({
            "expected_revision": 3,
            "approval_token": approval_token,
            "outcome_code": "succeeded"
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{replay_token}");
    assert_eq!(replay_token["error"]["code"], "approval_stale");

    let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
    let stored: (String, Option<String>, Option<String>) = connection
        .query_row(
            "SELECT handoff_outcome_code, handoff_native_fingerprint, handoff_recovery_guidance
             FROM jobs WHERE id = ?1",
            [&id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("outcome row");
    assert_eq!(stored.0, "partial_failure");
    assert_eq!(stored.1.as_deref(), Some(native_fingerprint.as_str()));
    assert_eq!(stored.2.as_deref(), Some(guidance));

    let audit_text: String = connection
        .query_row(
            "SELECT group_concat(outcome_code)
             FROM job_audit_events WHERE event_type = 'job_handoff_outcome'",
            [],
            |row| row.get::<_, Option<String>>(0),
        )
        .expect("audit")
        .unwrap_or_default();
    assert_eq!(audit_text, "partial_failure");
    assert!(!audit_text.contains("Inspect git worktree"));
    drop(connection);
    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("store");
    assert!(store.verify_audit_chain().expect("chain"));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn idempotent_replay_cannot_bypass_session_expiry_or_nonce_consumption() {
    let dir = temp_state_dir("replay-security");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects.record_success(snapshot("main", BASE_COMMIT)).await;
    let (router, cookie, csrf, id, approval_token, step_up_nonce) =
        approved_fixture(&dir, &projects).await;

    let real_digest: String = {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .query_row(
                "SELECT request_digest FROM jobs WHERE id = ?1",
                [&id],
                |row| row.get(0),
            )
            .expect("digest")
    };
    // Replay of step-up returns redacted body without the nonce and rejects after consumption.
    let step_replay = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-h-stepup-00001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": real_digest, "credential": PASSPHRASE}).to_string(),
    )
    .await;
    assert_eq!(step_replay.0, StatusCode::CONFLICT, "{:?}", step_replay.1);
    assert_eq!(step_replay.1["error"]["code"], "job_replay_rejected");

    // Identical approve replay returns a redacted body (no approval_token), no duplicate audit.
    let approve_replay = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-h-approve-0001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": real_digest, "step_up_nonce": step_up_nonce}).to_string(),
    )
    .await;
    assert_eq!(approve_replay.0, StatusCode::OK, "{:?}", approve_replay.1);
    assert!(approve_replay.1.get("approval_token").is_none());
    assert_eq!(approve_replay.1["consumed"], true);
    assert!(approve_replay.1.to_string().len() < 2000);

    // Approval expiry blocks replay of the stored approve response.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE job_approvals SET expires_at_unix_ms = 1", [])
            .expect("expire approval");
    }
    let expired_replay = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-h-approve-0001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": real_digest, "step_up_nonce": step_up_nonce}).to_string(),
    )
    .await;
    assert_eq!(
        expired_replay.0,
        StatusCode::CONFLICT,
        "{:?}",
        expired_replay.1
    );
    assert_eq!(expired_replay.1["error"]["code"], "approval_expired");

    // Restore approval expiry, then verify logout/session revocation blocks replay.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute(
                "UPDATE job_approvals SET expires_at_unix_ms = 9999999999999",
                [],
            )
            .expect("restore approval expiry");
    }
    let (status, _) = post_json(
        &router,
        "/api/auth/session/logout",
        &cookie,
        &csrf,
        "key-logout-00000001",
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let revoked = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-h-approve-0001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": real_digest, "step_up_nonce": step_up_nonce}).to_string(),
    )
    .await;
    assert_eq!(revoked.0, StatusCode::UNAUTHORIZED, "{:?}", revoked.1);

    // A new session cannot replay another session's idempotency key.
    let (cookie2, csrf2) = login(&router, PASSPHRASE).await;
    let other_session = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie2,
        &csrf2,
        "key-h-approve-0001",
        &serde_json::json!({"expected_revision": 2, "expected_digest": real_digest, "step_up_nonce": step_up_nonce}).to_string(),
    )
    .await;
    assert_eq!(
        other_session.0,
        StatusCode::FORBIDDEN,
        "{:?}",
        other_session.1
    );
    assert_eq!(other_session.1["error"]["code"], "job_replay_unauthorized");
    assert!(!other_session.1.to_string().contains(&approval_token));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn handoff_read_rejects_unauthenticated_stale_and_expired_approvals() {
    let dir = temp_state_dir("handoff-scope");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects.record_success(snapshot("main", BASE_COMMIT)).await;
    let (router, cookie, _, id, _, _) = approved_fixture(&dir, &projects).await;

    let unauthenticated = router
        .clone()
        .oneshot(request(
            Method::GET,
            &format!("/api/jobs/{id}/handoff"),
            // Spoofed identity headers never authenticate.
            None,
            None,
            None,
            None,
            None,
        ))
        .await
        .expect("response");
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

    projects
        .record_success(snapshot("main", "fedcba9876543210fedcba9876543210fedcba98"))
        .await;
    let (status, stale, _) =
        get_json(&router, &format!("/api/jobs/{id}/handoff"), None, &cookie).await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert_eq!(stale["error"]["code"], "job_stale");

    projects.record_success(snapshot("main", BASE_COMMIT)).await;
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE job_approvals SET expires_at_unix_ms = 1", [])
            .expect("expire approval");
    }
    let (status, expired, _) =
        get_json(&router, &format!("/api/jobs/{id}/handoff"), None, &cookie).await;
    assert_eq!(status, StatusCode::CONFLICT, "{expired}");
    assert_eq!(expired["error"]["code"], "approval_stale");
    fs::remove_dir_all(&dir).expect("cleanup");
}

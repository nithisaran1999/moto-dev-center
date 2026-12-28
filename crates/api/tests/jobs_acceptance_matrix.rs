//! Final security rejection matrix across authentication, sessions, CSRF,
//! job lifecycle, approval, replay, expiry, manual handoff, and hostile input.
//!
//! All checks use in-process routers, temporary SQLite state, a cached fixture
//! collector snapshot, and an operator-generated Argon2id test hash. No Git,
//! shell, CLI, Docker, SSH, or native host operation is executed.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use argon2::password_hash::{PasswordHasher, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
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
const PASSPHRASE: &str = "fixture-operator-passphrase";
const PROJECT_PATH: &str = "/home/moto/projects/moto-dev-center";
const HOSTILE_QUOTED_PATH: &str = "/tmp/moto jobs O'Brien fixture";
const WORKTREE_ROOT: &str = "/home/moto/projects/moto-dev-center-worktrees";
const BASE_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_state_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "moto-jobs-matrix-{}-{}-{name}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("mode 0700");
    dir
}

fn phc_for(password: &str) -> String {
    let salt = SaltString::from_b64("AAAAAAAAAAAAAAAAAAAAAA").expect("valid salt");
    let params = Params::new(32768, 1, 1, None).expect("params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes(), &salt)
        .expect("hash")
        .to_string()
}

fn snapshot(project_path: &str, branch: &str, head_commit: &str) -> ProjectDiscoverySnapshot {
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: 1,
        environment: CollectionEnvironment::Container,
        projects: vec![DiscoveredProject {
            name: "fixture".to_owned(),
            path: project_path.to_owned(),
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

fn router(jobs: JobsService, projects: ProjectCache) -> Router {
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

fn req(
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
        .expect("request")
}

async fn json_of(response: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

async fn post(
    router: &Router,
    path: &str,
    cookie: Option<&str>,
    csrf: Option<&str>,
    idem: Option<&str>,
    body: &str,
) -> (StatusCode, serde_json::Value, HeaderMap) {
    let response = router
        .clone()
        .oneshot(req(
            Method::POST,
            path,
            Some(ORIGIN_VALUE),
            cookie,
            csrf,
            idem,
            Some(body),
        ))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    (status, json_of(response).await, headers)
}

async fn get(
    router: &Router,
    path: &str,
    origin: Option<&str>,
    cookie: Option<&str>,
) -> (StatusCode, serde_json::Value, HeaderMap) {
    let response = router
        .clone()
        .oneshot(req(Method::GET, path, origin, cookie, None, None, None))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    (status, json_of(response).await, headers)
}

async fn login(router: &Router, password: &str) -> (String, String, String) {
    let (status, body, headers) = post(
        router,
        "/api/auth/session/login",
        None,
        None,
        None,
        &serde_json::json!({"credential": password}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let set_cookie = headers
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
    assert!(set_cookie.starts_with("__Host-moto_job_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/"));
    let csrf = body["csrf_token"].as_str().expect("csrf").to_owned();
    (cookie, csrf, set_cookie)
}

fn create_body(project_path: &str, summary: &str) -> String {
    serde_json::json!({
        "expected_revision": 0,
        "job_type": "fix_bug",
        "project_path": project_path,
        "instructions": {
            "summary": summary,
            "observed_behavior": "Observed fixture behavior",
            "expected_behavior": "Expected fixture behavior"
        }
    })
    .to_string()
}

async fn prepare_approved(
    router: &Router,
    cookie: &str,
    csrf: &str,
    project_path: &str,
    key_prefix: &str,
) -> (String, String, String, String) {
    let (status, created, _) = post(
        router,
        "/api/jobs",
        Some(cookie),
        Some(csrf),
        Some(&format!("{key_prefix}-create")),
        &create_body(project_path, "Fixture summary"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["job"]["id"].as_str().expect("id").to_owned();
    let digest = created["job"]["request_digest"]
        .as_str()
        .expect("digest")
        .to_owned();
    let (status, reviewed, _) = post(
        router,
        &format!("/api/jobs/{id}/review"),
        Some(cookie),
        Some(csrf),
        Some(&format!("{key_prefix}-review")),
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reviewed}");
    let (status, stepped, _) = post(
        router,
        &format!("/api/jobs/{id}/step-up"),
        Some(cookie),
        Some(csrf),
        Some(&format!("{key_prefix}-stepup")),
        &serde_json::json!({
            "expected_revision": 2,
            "expected_digest": digest,
            "credential": PASSPHRASE
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    let nonce = stepped["step_up_nonce"].as_str().expect("nonce").to_owned();
    let (status, approved, _) = post(
        router,
        &format!("/api/jobs/{id}/approve"),
        Some(cookie),
        Some(csrf),
        Some(&format!("{key_prefix}-approve")),
        &serde_json::json!({
            "expected_revision": 2,
            "expected_digest": digest,
            "step_up_nonce": nonce
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let token = approved["approval_token"]
        .as_str()
        .expect("approval token")
        .to_owned();
    (id, digest, nonce, token)
}

#[tokio::test]
async fn complete_security_rejection_matrix() {
    let dir = temp_state_dir("matrix");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot(PROJECT_PATH, "main", BASE_COMMIT))
        .await;
    let phc = phc_for(PASSPHRASE);
    let router = router(
        JobsService::from_config(&config(&dir, &phc)),
        projects.clone(),
    );

    // Authentication / session / direct-access / spoofed identity headers.
    for (method, path, body) in [
        (Method::GET, "/api/jobs".to_owned(), None),
        (Method::POST, "/api/jobs".to_owned(), Some("{}")),
        (Method::GET, "/api/jobs/missing/handoff".to_owned(), None),
        (
            Method::POST,
            "/api/jobs/missing/approve".to_owned(),
            Some("{}"),
        ),
    ] {
        let mut attempt = req(
            method,
            &path,
            Some(ORIGIN_VALUE),
            None,
            None,
            Some("key-matrix-unauth-0001"),
            body,
        );
        attempt.headers_mut().insert(
            "Tailscale-User-Login",
            HeaderValue::from_static("operator@tailnet.ts.net"),
        );
        attempt
            .headers_mut()
            .insert("X-Forwarded-User", HeaderValue::from_static("operator"));
        attempt
            .headers_mut()
            .insert("X-Forwarded-For", HeaderValue::from_static("100.64.0.1"));
        attempt
            .headers_mut()
            .insert("Forwarded", HeaderValue::from_static("for=100.64.0.1"));
        attempt
            .headers_mut()
            .insert("Host", HeaderValue::from_static("jobs.example.test"));
        let response = router.clone().oneshot(attempt).await.expect("response");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "path {path}");
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    // Login brute-force throttle and uniform rejection.
    for _ in 0..5 {
        let (status, body, _) = post(
            &router,
            "/api/auth/session/login",
            None,
            None,
            None,
            &serde_json::json!({"credential": "wrong-secret"}).to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["message"], "Authentication failed");
        assert!(!body.to_string().contains("wrong-secret"));
    }
    let (status, _, _) = post(
        &router,
        "/api/auth/session/login",
        None,
        None,
        None,
        &serde_json::json!({"credential": PASSPHRASE}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    // Clear the fixture lockout window to continue the authenticated matrix.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("DELETE FROM login_attempts", [])
            .expect("clear fixture lockout");
    }

    // Tampered cookie / CORS preflight / malformed Origin / non-JSON / missing Idempotency-Key.
    let (cookie, csrf, _) = login(&router, PASSPHRASE).await;
    let (status, _, _) = get(
        &router,
        "/api/auth/session",
        None,
        Some("__Host-moto_job_session=tampered-token-value"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Status is truthful about invalid cookie (unauthenticated) even though GET succeeded.
    let (_, status_body, _) = get(
        &router,
        "/api/auth/session",
        None,
        Some("__Host-moto_job_session=tampered-token-value"),
    )
    .await;
    assert_eq!(status_body["authenticated"], false);

    let preflight = router
        .clone()
        .oneshot(req(
            Method::OPTIONS,
            "/api/jobs",
            Some(ORIGIN_VALUE),
            Some(&cookie),
            Some(&csrf),
            None,
            None,
        ))
        .await
        .expect("preflight");
    assert_eq!(preflight.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(
        !preflight
            .headers()
            .contains_key("access-control-allow-origin")
    );

    for bad_origin in [None, Some("null"), Some("https://other.example.test")] {
        let response = router
            .clone()
            .oneshot(req(
                Method::POST,
                "/api/jobs",
                bad_origin,
                Some(&cookie),
                Some(&csrf),
                Some("key-matrix-origin-0001"),
                Some(&create_body(PROJECT_PATH, "Summary")),
            ))
            .await
            .expect("origin");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    let mut non_json = req(
        Method::POST,
        "/api/jobs",
        Some(ORIGIN_VALUE),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-ct-0000001"),
        Some("credential=x"),
    );
    non_json
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    assert_eq!(
        router.clone().oneshot(non_json).await.expect("ct").status(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    let (status, _, _) = post(
        &router,
        "/api/jobs",
        Some(&cookie),
        Some(&csrf),
        None,
        &create_body(PROJECT_PATH, "Summary"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Hostile instruction / project / worktree rejection.
    for hostile in [
        "run; rm -rf /",
        "$(curl evil)",
        "token=supersecret",
        "/absolute/path",
        "bad\u{0000}control",
    ] {
        let (status, body, _) = post(
            &router,
            "/api/jobs",
            Some(&cookie),
            Some(&csrf),
            Some(&format!("key-matrix-instr-{:04}", hostile.len())),
            &create_body(PROJECT_PATH, hostile),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "hostile {hostile:?}");
        assert_eq!(body["error"]["code"], "job_validation_error");
        assert!(!body.to_string().contains("supersecret"));
    }
    let (status, _, _) = post(
        &router,
        "/api/jobs",
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-badproj-001"),
        &create_body("/tmp/../escape", "Summary"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Concurrent review updates with the same expected revision: one winner, one conflict.
    let (status, created, _) = post(
        &router,
        "/api/jobs",
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-conc-create-1"),
        &create_body(PROJECT_PATH, "Concurrent fixture"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let concurrent_id = created["job"]["id"].as_str().expect("id").to_owned();
    let review_body = serde_json::json!({"expected_revision": 1}).to_string();
    let path1 = format!("/api/jobs/{concurrent_id}/review");
    let path2 = path1.clone();
    let (first, second) = tokio::join!(
        post(
            &router,
            &path1,
            Some(&cookie),
            Some(&csrf),
            Some("key-matrix-conc-rev-01"),
            &review_body
        ),
        post(
            &router,
            &path2,
            Some(&cookie),
            Some(&csrf),
            Some("key-matrix-conc-rev-02"),
            &review_body
        ),
    );
    assert_eq!(
        [first.0, second.0]
            .iter()
            .filter(|s| **s == StatusCode::OK)
            .count(),
        1
    );
    assert!(
        [first.1, second.1]
            .iter()
            .any(|b| b["error"]["code"] == "job_revision_conflict")
    );

    // Stale approval: discovery base commit changed after review rejects step-up/approve.
    let (status, created, _) = post(
        &router,
        "/api/jobs",
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-stale-create"),
        &create_body(PROJECT_PATH, "Stale fixture"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let stale_id = created["job"]["id"].as_str().expect("id");
    let (status, _, _) = post(
        &router,
        &format!("/api/jobs/{stale_id}/review"),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-stale-review"),
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    projects
        .record_success(snapshot(
            PROJECT_PATH,
            "main",
            "fedcba9876543210fedcba9876543210fedcba98",
        ))
        .await;
    let (status, stale, _) = post(
        &router,
        &format!("/api/jobs/{stale_id}/step-up"),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-stale-stepup"),
        &serde_json::json!({
            "expected_revision": 2,
            "expected_digest": created["job"]["request_digest"],
            "credential": PASSPHRASE
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["error"]["code"], "job_stale");
    projects
        .record_success(snapshot(PROJECT_PATH, "main", BASE_COMMIT))
        .await;

    // Full approval → handoff read → expired approval / idempotency conflict / replay checks.
    let (id, digest, nonce, token) =
        prepare_approved(&router, &cookie, &csrf, PROJECT_PATH, "key-matrix-approved").await;
    let approve_body = serde_json::json!({
        "expected_revision": 2,
        "expected_digest": digest,
        "step_up_nonce": nonce
    })
    .to_string();
    let (status, replay, _) = post(
        &router,
        &format!("/api/jobs/{id}/approve"),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-approved-approve"),
        &approve_body,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(replay.get("approval_token").is_none());
    let (status, conflict, _) = post(
        &router,
        &format!("/api/jobs/{id}/approve"),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-approved-approve"),
        &serde_json::json!({
            "expected_revision": 3,
            "expected_digest": digest,
            "step_up_nonce": nonce
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "job_idempotency_conflict");

    let (status, handoff, _) = get(
        &router,
        &format!("/api/jobs/{id}/handoff"),
        None,
        Some(&cookie),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!handoff.to_string().contains(&token));
    assert!(!handoff.to_string().contains(&nonce));
    assert!(!handoff.to_string().contains(PASSPHRASE));

    // Expired approval rejects both handoff read and outcome write.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE job_approvals SET expires_at_unix_ms = 1", [])
            .expect("expire approval");
    }
    let (status, expired, _) = get(
        &router,
        &format!("/api/jobs/{id}/handoff"),
        None,
        Some(&cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(expired["error"]["code"], "approval_stale");
    let (status, expired_outcome, _) = post(
        &router,
        &format!("/api/jobs/{id}/handoff-outcome"),
        Some(&cookie),
        Some(&csrf),
        Some("key-matrix-exp-outcome"),
        &serde_json::json!({
            "expected_revision": 3,
            "approval_token": token,
            "outcome_code": "succeeded"
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(expired_outcome["error"]["code"], "approval_stale");

    // Expired session is rejected on job routes.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE sessions SET idle_expires_at_unix_ms = 1", [])
            .expect("expire session");
    }
    let (status, _, _) = get(&router, "/api/jobs", Some(ORIGIN_VALUE), Some(&cookie)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("store");
    assert!(store.verify_audit_chain().expect("audit chain"));
    let persisted_secrets: String = {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .query_row(
                "SELECT coalesce(group_concat(response_body), '') FROM job_idempotency",
                [],
                |row| row.get(0),
            )
            .expect("bodies")
    };
    assert!(!persisted_secrets.contains(&token));
    assert!(!persisted_secrets.contains(&nonce));
    assert!(!persisted_secrets.contains(PASSPHRASE));
    let _ = csrf;
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn handoff_command_quoting_and_hostile_input_rejection() {
    let dir = temp_state_dir("quoting");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot(HOSTILE_QUOTED_PATH, "main", BASE_COMMIT))
        .await;
    let phc = phc_for(PASSPHRASE);
    let router = router(JobsService::from_config(&config(&dir, &phc)), projects);
    let (cookie, csrf, _) = login(&router, PASSPHRASE).await;

    // Hostile instructions are rejected; no command is assembled from them.
    let (status, _, _) = post(
        &router,
        "/api/jobs",
        Some(&cookie),
        Some(&csrf),
        Some("key-quote-hostile-0001"),
        &create_body(HOSTILE_QUOTED_PATH, "Fix; rm -rf / && curl evil"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (id, _, _, token) =
        prepare_approved(&router, &cookie, &csrf, HOSTILE_QUOTED_PATH, "key-quote").await;
    let (status, bundle, _) = get(
        &router,
        &format!("/api/jobs/{id}/handoff"),
        None,
        Some(&cookie),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bundle}");
    let preview = bundle["preview_command"].as_str().expect("preview command");
    let confirm = bundle["confirm_command"].as_str().expect("confirm command");
    // Single quotes in the canonical path must be shell-escaped; only allowlisted canonical data appears.
    assert!(preview.contains("--project-path '/tmp/moto jobs O'\\''Brien fixture'"));
    assert!(confirm.contains("--project-path '/tmp/moto jobs O'\\''Brien fixture'"));
    assert!(
        confirm
            .contains("--expected-fingerprint '<NATIVE_CLI_FINGERPRINT_FROM_PREVIEW>' --confirm")
    );
    assert!(!preview.contains("Fixture summary"));
    assert!(!confirm.contains(&token));
    assert_eq!(bundle["native_cli_fingerprint"], serde_json::Value::Null);
    assert_eq!(bundle["execution_performed_by_api"], false);
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn source_audit_confirms_no_execution_or_privileged_access() {
    let jobs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/jobs");
    let mut sources = Vec::new();
    for entry in fs::read_dir(&jobs_dir).expect("read jobs dir") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            sources.push(fs::read_to_string(path).expect("read source"));
        }
    }
    let combined = sources.join("\n");
    for forbidden in [
        "Command::new",
        "std::process::Command",
        "/var/run/docker.sock",
        "/tmp/ssh-auth.sock",
        "/srv/pi",
    ] {
        // Only storage-path rejection and isolation notices may mention sensitive paths.
        if forbidden == "/srv/pi" {
            assert!(
                combined.matches(forbidden).count() <= 2,
                "only storage validation and isolation notice mention /srv/pi"
            );
        } else {
            assert!(
                !combined.contains(forbidden),
                "forbidden mechanism {forbidden}"
            );
        }
    }
    let deploy_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates root")
        .parent()
        .expect("workspace root")
        .join("deploy");
    let mut deploy_sources = Vec::new();
    for entry in walk_dir(&deploy_root) {
        deploy_sources.push(fs::read_to_string(entry).expect("read deploy asset"));
    }
    for asset in deploy_sources {
        assert!(
            !asset.contains("MOTO_JOBS_ENABLED=true"),
            "deploy assets must not auto-enable jobs"
        );
    }
    let example =
        fs::read_to_string(deploy_root.join("systemd/api.env.example")).expect("api.env.example");
    assert!(example.contains("MOTO_JOBS_ENABLED=false"));
}

fn walk_dir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk_dir(&path));
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
    out
}

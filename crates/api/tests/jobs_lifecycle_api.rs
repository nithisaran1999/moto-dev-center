//! Job intake, lifecycle, authorization, step-up approval, idempotency,
//! concurrency, and stale/expiry integration tests (temporary fixtures only).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use argon2::password_hash::{PasswordHasher, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, COOKIE, ORIGIN};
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
const PASSPHRASE: &str = "correct-operator-passphrase";
const PROJECT_PATH: &str = "/home/moto/projects/moto-dev-center";
const WORKTREE_ROOT: &str = "/home/moto/projects/moto-dev-center-worktrees";
const BASE_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_state_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "moto-jobs-lifecycle-{}-{}-{name}",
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

fn config(dir: &Path, phc: &str, intake_ttl: &str, approval_ttl: &str) -> JobsConfig {
    JobsConfig::from_values(
        Some("true"),
        dir.to_str(),
        Some(ORIGIN_VALUE),
        Some(phc),
        Some(WORKTREE_ROOT),
        Some("900"),
        Some("28800"),
        Some(approval_ttl),
        Some(intake_ttl),
        Some("5"),
        Some("300"),
        Some("2"),
        Some("65536"),
        Some("2000"),
    )
}

fn snapshot(
    branch: &str,
    head_commit: &str,
    truncated: bool,
    detached: bool,
) -> ProjectDiscoverySnapshot {
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: 1,
        environment: CollectionEnvironment::Container,
        projects: vec![DiscoveredProject {
            name: "moto-dev-center".to_owned(),
            path: PROJECT_PATH.to_owned(),
            branch: Some(branch.to_owned()),
            detached_head: detached,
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
        truncated,
    }
}

fn router_with(jobs: JobsService, projects: ProjectCache, tasks: TaskService) -> Router {
    let stale_after = CollectorConfig::default().stale_after;
    app_with_all_domain_caches_tasks_jobs_and_static_assets(
        CollectorCache::new(stale_after),
        projects,
        AgentCache::new(stale_after),
        OpenSpecCache::new(stale_after),
        SystemCache::new(stale_after),
        ContainerCache::new(stale_after),
        AiUsageCache::new(stale_after),
        tasks,
        jobs,
        None,
    )
}

async fn fixture(dir: &Path, projects: ProjectCache) -> (Router, String, String) {
    let phc = phc_for(PASSPHRASE);
    let jobs = JobsService::from_config(&config(dir, &phc, "1800", "600"));
    let router = router_with(jobs, projects, TaskService::disabled());
    let (cookie, csrf, _) = login(&router, PASSPHRASE).await;
    (router, cookie, csrf)
}

fn request(
    method: Method,
    path: &str,
    cookie: Option<&str>,
    csrf: Option<&str>,
    idem: Option<&str>,
    body: Option<&str>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(ORIGIN, ORIGIN_VALUE);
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

async fn login(router: &Router, password: &str) -> (String, String, HeaderMap) {
    let body = serde_json::json!({"credential": password}).to_string();
    let response = router
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/auth/session/login",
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
        .get(axum::http::header::SET_COOKIE)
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
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&set_cookie).expect("cookie header"),
    );
    (cookie, csrf, headers)
}

fn fix_bug_body() -> String {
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

async fn create_reviewed_job(
    router: &Router,
    cookie: &str,
    csrf: &str,
    key: &str,
) -> serde_json::Value {
    let (status, created) =
        post_json(router, "/api/jobs", cookie, csrf, key, &fix_bug_body()).await;
    assert_eq!(status, StatusCode::CREATED, "create: {created}");
    let job = &created["job"];
    let id = job["id"].as_str().expect("job id");
    let revision = job["revision"].as_i64().expect("revision");
    let (status, reviewed) = post_json(
        router,
        &format!("/api/jobs/{id}/review"),
        cookie,
        csrf,
        &format!("{key}-review"),
        &serde_json::json!({"expected_revision": revision}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "review: {reviewed}");
    reviewed["job"].clone()
}

#[tokio::test]
async fn intake_lifecycle_and_step_up_approval_happy_path() {
    let dir = temp_state_dir("happy");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects.clone()).await;

    let (status, created) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-create-fixbug-0001",
        &fix_bug_body(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let job = &created["job"];
    let id = job["id"].as_str().expect("job id");
    assert_eq!(job["revision"], 1);
    assert_eq!(job["status"], "draft");
    assert!(job["request_digest"].as_str().unwrap().len() == 64);
    assert_eq!(job["preview_arguments"]["authoritative"], false);
    assert!(job["preview_arguments"]["native_cli_fingerprint"].is_null());
    assert!(
        job["preview_arguments"]["candidate_new_branch"]
            .as_str()
            .unwrap()
            .starts_with("job/fix_bug/")
    );

    let refactor = serde_json::json!({
        "expected_revision": 0,
        "job_type": "refactor",
        "project_path": PROJECT_PATH,
        "instructions": {
            "summary": "Split dashboard module",
            "scope": "Dashboard presentation modules",
            "invariant_to_preserve": "Existing read-only contracts"
        }
    })
    .to_string();
    let (status, created_refactor) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-create-refactor-01",
        &refactor,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created_refactor}");
    assert_eq!(created_refactor["job"]["job_type"], "refactor");

    let (status, listed) = {
        let response = router
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/jobs?limit=10",
                Some(&cookie),
                None,
                None,
                None,
            ))
            .await
            .expect("list");
        let status = response.status();
        (status, body_json(response).await)
    };
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["total"], 2);
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);

    let (status, reviewed) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-review-00000001",
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reviewed}");
    assert_eq!(reviewed["job"]["status"], "reviewed");
    assert_eq!(reviewed["job"]["revision"], 2);
    let digest = reviewed["job"]["request_digest"]
        .as_str()
        .unwrap()
        .to_owned();

    let step_up_body = serde_json::json!({
        "expected_revision": 2,
        "expected_digest": digest,
        "credential": PASSPHRASE
    })
    .to_string();
    let (status, stepped) = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-stepup-00000001",
        &step_up_body,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    let nonce = stepped["step_up_nonce"].as_str().expect("nonce").to_owned();

    let approve_body = serde_json::json!({
        "expected_revision": 2,
        "expected_digest": digest,
        "step_up_nonce": nonce
    })
    .to_string();
    let (status, approved) = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-approve-0000001",
        &approve_body,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["job"]["status"], "approved");
    assert_eq!(approved["job"]["revision"], 3);
    assert!(approved["approval_token"].as_str().unwrap().len() >= 32);
    assert_eq!(approved["request_digest"], digest);
    assert_ne!(approved["request_digest"], approved["approval_token"]);

    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("open store");
    assert!(store.verify_audit_chain().expect("audit chain"));
    let events: Vec<String> = {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        let mut statement = connection
            .prepare("SELECT event_type FROM job_audit_events ORDER BY seq")
            .expect("prepare");
        statement
            .query_map([], |row| row.get(0))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect()
    };
    assert!(events.contains(&"auth_login".to_owned()));
    assert!(events.contains(&"job_created".to_owned()));
    assert!(events.contains(&"job_reviewed".to_owned()));
    assert!(events.contains(&"job_step_up".to_owned()));
    assert!(events.contains(&"job_approved".to_owned()));
    assert!(events.iter().all(|e| e != "job_handoff_outcome"));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn unauthorized_access_and_authorization_matrix() {
    let dir = temp_state_dir("authz");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects).await;
    let job = create_reviewed_job(&router, &cookie, &csrf, "key-authz-create-01").await;
    let id = job["id"].as_str().unwrap();
    let digest = job["request_digest"].as_str().unwrap();
    let revision = job["revision"].as_i64().unwrap();

    for (method, path) in [
        (Method::GET, "/api/jobs".to_owned()),
        (Method::GET, format!("/api/jobs/{id}")),
        (Method::POST, "/api/jobs".to_owned()),
        (Method::POST, format!("/api/jobs/{id}/review")),
        (Method::POST, format!("/api/jobs/{id}/approve")),
    ] {
        let response = router
            .clone()
            .oneshot(request(
                method,
                &path,
                None,
                None,
                Some("key-unauth-0000001"),
                Some("{}"),
            ))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "path {path}");
    }

    // Missing CSRF / Origin / Idempotency-Key are rejected on job mutations.
    let mut no_csrf = request(
        Method::POST,
        &format!("/api/jobs/{id}/review"),
        Some(&cookie),
        None,
        Some("key-nocsrf-0000001"),
        Some(&serde_json::json!({"expected_revision": revision}).to_string()),
    );
    no_csrf.headers_mut().remove(ORIGIN);
    let response = router.clone().oneshot(no_csrf).await.expect("response");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let no_idem = request(
        Method::POST,
        &format!("/api/jobs/{id}/review"),
        Some(&cookie),
        Some(&csrf),
        None,
        Some(&serde_json::json!({"expected_revision": revision}).to_string()),
    );
    assert_eq!(
        router
            .clone()
            .oneshot(no_idem)
            .await
            .expect("response")
            .status(),
        StatusCode::BAD_REQUEST
    );

    // Login-only approval cannot proceed without a fresh step-up passphrase and nonce.
    let (status, missing_step_up) = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-nostepup-000001",
        &serde_json::json!({
            "expected_revision": revision,
            "expected_digest": digest,
            "step_up_nonce": "a".repeat(64)
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{missing_step_up}");
    assert_eq!(missing_step_up["error"]["code"], "job_replay_rejected");

    let (status, bad_step_up) = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-badstep-0000001",
        &serde_json::json!({
            "expected_revision": revision,
            "expected_digest": digest,
            "credential": "wrong-passphrase"
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{bad_step_up}");
    assert_eq!(bad_step_up["error"]["code"], "job_step_up_invalid");

    // Handoff read requires approved state; no workspace-operation endpoint exists.
    let handoff = router
        .clone()
        .oneshot(request(
            Method::GET,
            &format!("/api/jobs/{id}/handoff"),
            Some(&cookie),
            None,
            None,
            None,
        ))
        .await
        .expect("handoff");
    assert_eq!(handoff.status(), StatusCode::CONFLICT);
    assert_eq!(
        body_json(handoff).await["error"]["code"],
        "job_state_conflict"
    );
    let absent = router
        .oneshot(request(
            Method::GET,
            "/api/workspace-operations/create",
            Some(&cookie),
            None,
            None,
            None,
        ))
        .await
        .expect("absent");
    assert_eq!(absent.status(), StatusCode::NOT_FOUND);
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn intake_rejects_unsafe_inputs_unknown_projects_and_stale_discovery() {
    let dir = temp_state_dir("intake-validation");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects.clone()).await;

    let mut cases: Vec<(&str, serde_json::Value)> = vec![
        (
            "unknown_type",
            serde_json::json!({"expected_revision": 0, "job_type": "refactor_all", "project_path": PROJECT_PATH, "instructions": {}}),
        ),
        (
            "unknown_field",
            serde_json::json!({"expected_revision": 0, "job_type": "fix_bug", "project_path": PROJECT_PATH, "extra": 1, "instructions": {
                "summary": "s", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "shell_syntax",
            serde_json::json!({"expected_revision": 0, "job_type": "fix_bug", "project_path": PROJECT_PATH, "instructions": {
                "summary": "run; rm -rf /", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "control_char",
            serde_json::json!({"expected_revision": 0, "job_type": "fix_bug", "project_path": PROJECT_PATH, "instructions": {
                "summary": "bad\u{0000}char", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "credential_like",
            serde_json::json!({"expected_revision": 0, "job_type": "fix_bug", "project_path": PROJECT_PATH, "instructions": {
                "summary": "token=supersecret", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "unknown_project",
            serde_json::json!({"job_type": "fix_bug", "project_path": "/home/moto/projects/other", "instructions": {
                "summary": "s", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "relative_project",
            serde_json::json!({"job_type": "fix_bug", "project_path": "relative/path", "instructions": {
                "summary": "s", "observed_behavior": "o", "expected_behavior": "e"
            }}),
        ),
        (
            "unknown_worktree",
            serde_json::json!({"expected_revision": 0, "expected_revision": 0, "job_type": "fix_bug", "project_path": PROJECT_PATH,
                "worktree_path": "/home/moto/projects/moto-dev-center-worktrees/nope",
                "instructions": {"summary": "s", "observed_behavior": "o", "expected_behavior": "e"}}),
        ),
    ];
    for (name, payload) in cases.drain(..) {
        let (status, body) = post_json(
            &router,
            "/api/jobs",
            &cookie,
            &csrf,
            &format!("key-invalid-{name}-00001"),
            &payload.to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {body}");
        assert_eq!(body["error"]["code"], "job_validation_error");
    }

    // Detached HEAD, truncated snapshot, and stale snapshot are rejected.
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, true))
        .await;
    let (status, _) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-detached-00000001",
        &fix_bug_body(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    projects
        .record_success(snapshot("main", BASE_COMMIT, true, false))
        .await;
    let (status, _) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-truncated-0000001",
        &fix_bug_body(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    projects
        .record_success_at(
            snapshot("main", BASE_COMMIT, false, false),
            SystemTime::now() - Duration::from_secs(120),
        )
        .await;
    let (status, stale) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-stale-disc-000001",
        &fix_bug_body(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert_eq!(stale["error"]["code"], "job_stale");
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn invalid_transitions_and_stale_revisions_are_rejected() {
    let dir = temp_state_dir("transitions");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects).await;
    let (_, created) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-trans-create-001",
        &fix_bug_body(),
    )
    .await;
    let id = created["job"]["id"].as_str().unwrap();
    let digest = created["job"]["request_digest"].as_str().unwrap();

    // draft -> approve is impossible; draft -> handed_off does not exist.
    let (status, direct) = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-direct-approve-01",
        &serde_json::json!({"expected_revision": 1, "expected_digest": digest, "step_up_nonce": "a".repeat(64)})
            .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{direct}");
    assert_eq!(direct["error"]["code"], "job_state_conflict");

    // Stale expected_revision on review.
    let (status, conflict) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-stale-rev-00001",
        &serde_json::json!({"expected_revision": 99}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "job_revision_conflict");

    let (_, reviewed) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-valid-review-001",
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(reviewed["job"]["revision"], 2);

    // Duplicate review on same revision is rejected.
    let (status, _) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-dup-review-0001",
        &serde_json::json!({"expected_revision": 2}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, rejected) = post_json(
        &router,
        &format!("/api/jobs/{id}/reject"),
        &cookie,
        &csrf,
        "key-reject-00000001",
        &serde_json::json!({"expected_revision": 2}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rejected}");
    assert_eq!(rejected["job"]["status"], "rejected");

    // Terminal state is immutable.
    let (status, terminal) = post_json(
        &router,
        &format!("/api/jobs/{id}/cancel"),
        &cookie,
        &csrf,
        "key-cancel-terminal-1",
        &serde_json::json!({"expected_revision": 3}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{terminal}");
    assert_eq!(terminal["error"]["code"], "job_state_conflict");
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn idempotency_duplicate_submissions_and_key_conflicts() {
    let dir = temp_state_dir("idempotency");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects).await;
    let body = fix_bug_body();

    let (status, first) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-idempotent-000001",
        &body,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, replay) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-idempotent-000001",
        &body,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(first, replay);

    let (status, conflict) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-idempotent-000001",
        &body.replace("Fix stale dashboard state", "Different summary"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "job_idempotency_conflict");

    let (status, second) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-idempotent-000002",
        &body,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_ne!(first["job"]["id"], second["job"]["id"]);

    let (_, listed) = {
        let response = router
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/jobs",
                Some(&cookie),
                None,
                None,
                None,
            ))
            .await
            .expect("list");
        (response.status(), body_json(response).await)
    };
    assert_eq!(listed["total"], 2);
    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("store");
    assert!(store.verify_audit_chain().expect("chain"));
    let created_events: i64 = {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .query_row(
                "SELECT COUNT(*) FROM job_audit_events WHERE event_type = 'job_created'",
                [],
                |row| row.get(0),
            )
            .expect("query")
    };
    assert_eq!(
        created_events, 2,
        "idempotent replay must not append a duplicate event"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn concurrent_approvals_and_transactional_rollback() {
    let dir = temp_state_dir("concurrent");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects).await;
    let job = create_reviewed_job(&router, &cookie, &csrf, "key-conc-create-0001").await;
    let id = job["id"].as_str().unwrap().to_owned();
    let digest = job["request_digest"].as_str().unwrap().to_owned();
    let revision = job["revision"].as_i64().unwrap();

    let step_body = serde_json::json!({
        "expected_revision": revision,
        "expected_digest": digest,
        "credential": PASSPHRASE
    })
    .to_string();
    let (_, first_step) = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-conc-stepup-0001",
        &step_body,
    )
    .await;
    let (_, second_step) = post_json(
        &router,
        &format!("/api/jobs/{id}/step-up"),
        &cookie,
        &csrf,
        "key-conc-stepup-0002",
        &step_body,
    )
    .await;
    let nonce1 = first_step["step_up_nonce"].as_str().unwrap().to_owned();
    let nonce2 = second_step["step_up_nonce"].as_str().unwrap().to_owned();
    assert_ne!(nonce1, nonce2);

    let approve_body1 = serde_json::json!({
        "expected_revision": revision,
        "expected_digest": digest,
        "step_up_nonce": nonce1
    })
    .to_string();
    let approve_body2 = serde_json::json!({
        "expected_revision": revision,
        "expected_digest": digest,
        "step_up_nonce": nonce2
    })
    .to_string();
    let approve_path1 = format!("/api/jobs/{id}/approve");
    let approve_path2 = approve_path1.clone();
    let (first_result, second_result) = tokio::join!(
        post_json(
            &router,
            &approve_path1,
            &cookie,
            &csrf,
            "key-conc-approve-001",
            &approve_body1
        ),
        post_json(
            &router,
            &approve_path2,
            &cookie,
            &csrf,
            "key-conc-approve-002",
            &approve_body2
        ),
    );
    let successes = [first_result.0, second_result.0]
        .iter()
        .filter(|status| **status == StatusCode::OK)
        .count();
    assert_eq!(
        successes,
        1,
        "exactly one concurrent approval may succeed: {:?}",
        [first_result, second_result]
    );

    let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
    let approvals: i64 = connection
        .query_row("SELECT COUNT(*) FROM job_approvals", [], |row| row.get(0))
        .expect("count approvals");
    assert_eq!(approvals, 1);
    let consumed_nonces: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM job_nonces WHERE consumed_at_unix_ms IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .expect("count consumed nonces");
    assert_eq!(consumed_nonces, 1);
    let idempotency_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM job_idempotency WHERE action = 'approve'",
            [],
            |row| row.get(0),
        )
        .expect("count approve idempotency rows");
    assert_eq!(
        idempotency_rows, 1,
        "failed concurrent approval must roll back idempotency row"
    );
    drop(connection);

    // Isolate nonce replay: reset the fixture job to `reviewed` at its pre-approval
    // revision and remove the approval row, leaving consumed nonces intact.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute(
                "UPDATE jobs SET status = 'reviewed', revision = ?1, approved_at_unix_ms = NULL,
                    approval_expires_at_unix_ms = NULL WHERE id = ?2",
                rusqlite::params![revision, id],
            )
            .expect("reset fixture job");
        connection
            .execute("DELETE FROM job_approvals", [])
            .expect("remove fixture approval");
    }
    let (status, replay) = post_json(
        &router,
        &format!("/api/jobs/{id}/approve"),
        &cookie,
        &csrf,
        "key-conc-replay-0001",
        &approve_body1,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{replay}");
    assert_eq!(replay["error"]["code"], "job_replay_rejected");
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        let approvals: i64 = connection
            .query_row("SELECT COUNT(*) FROM job_approvals", [], |row| row.get(0))
            .expect("count approvals");
        assert_eq!(approvals, 0, "replayed nonce must not create an approval");
        let replay_idem: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM job_idempotency WHERE key_hash = ?1",
                rusqlite::params![moto_dev_center_core::sha256_hex(b"key-conc-replay-0001")],
                |row| row.get(0),
            )
            .expect("count replay idempotency");
        assert_eq!(
            replay_idem, 0,
            "failed mutation must roll back idempotency row"
        );
    }
    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("store");
    assert!(store.verify_audit_chain().expect("chain"));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn stale_approval_expiry_and_review_revalidation() {
    let dir = temp_state_dir("stale");
    let projects = ProjectCache::new(Duration::from_secs(30));
    projects
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router, cookie, csrf) = fixture(&dir, projects.clone()).await;
    let (_, created) = post_json(
        &router,
        "/api/jobs",
        &cookie,
        &csrf,
        "key-stale-create-0001",
        &fix_bug_body(),
    )
    .await;
    let id = created["job"]["id"].as_str().unwrap();

    // Discovery base commit changes after intake: review must reject as stale.
    projects
        .record_success(snapshot(
            "main",
            "fedcba9876543210fedcba9876543210fedcba98",
            false,
            false,
        ))
        .await;
    let (status, stale_review) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-stale-review-0001",
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale_review}");
    assert_eq!(stale_review["error"]["code"], "job_stale");

    // Intake expiry is enforced without mutating the job row.
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE jobs SET expires_at_unix_ms = 1", [])
            .expect("expire");
    }
    let (status, expired) = post_json(
        &router,
        &format!("/api/jobs/{id}/review"),
        &cookie,
        &csrf,
        "key-expired-review-001",
        &serde_json::json!({"expected_revision": 1}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{expired}");
    assert_eq!(expired["error"]["code"], "job_expired");
    fs::remove_dir_all(&dir).expect("cleanup");

    // Separate fixture: approval expiry is enforced on subsequent approved-job mutations.
    let dir2 = temp_state_dir("approval-expiry");
    let projects2 = ProjectCache::new(Duration::from_secs(30));
    projects2
        .record_success(snapshot("main", BASE_COMMIT, false, false))
        .await;
    let (router2, cookie2, csrf2) = fixture(&dir2, projects2).await;
    let job = create_reviewed_job(&router2, &cookie2, &csrf2, "key-exp-create-00001").await;
    let id = job["id"].as_str().unwrap().to_owned();
    let digest = job["request_digest"].as_str().unwrap().to_owned();
    let revision = job["revision"].as_i64().unwrap();
    let (_, step) = post_json(
        &router2,
        &format!("/api/jobs/{id}/step-up"),
        &cookie2,
        &csrf2,
        "key-exp-stepup-00001",
        &serde_json::json!({"expected_revision": revision, "expected_digest": digest, "credential": PASSPHRASE}).to_string(),
    )
    .await;
    let (status, approved) = post_json(
        &router2,
        &format!("/api/jobs/{id}/approve"),
        &cookie2,
        &csrf2,
        "key-exp-approve-0001",
        &serde_json::json!({
            "expected_revision": revision,
            "expected_digest": digest,
            "step_up_nonce": step["step_up_nonce"]
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let approved_revision = approved["job"]["revision"].as_i64().unwrap();
    {
        let connection = Connection::open(dir2.join("jobs.sqlite3")).expect("sqlite");
        connection
            .execute("UPDATE jobs SET approval_expires_at_unix_ms = 1", [])
            .expect("expire approval");
    }
    let (status, stale) = post_json(
        &router2,
        &format!("/api/jobs/{id}/cancel"),
        &cookie2,
        &csrf2,
        "key-exp-cancel-00001",
        &serde_json::json!({"expected_revision": approved_revision}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert_eq!(stale["error"]["code"], "approval_expired");
    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir2).expect("store");
    assert!(store.verify_audit_chain().expect("chain"));
    fs::remove_dir_all(&dir2).expect("cleanup");
}

#[tokio::test]
async fn disabled_by_default_preserves_tasks_and_ai_usage_endpoints() {
    let dir = temp_state_dir("compat");
    let projects = ProjectCache::new(Duration::from_secs(30));
    let disabled = router_with(
        JobsService::disabled(),
        projects.clone(),
        TaskService::disabled(),
    );
    let response = disabled
        .clone()
        .oneshot(request(Method::GET, "/api/jobs", None, None, None, None))
        .await
        .expect("jobs");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body_json(response).await["error"]["code"], "jobs_disabled");

    let ai = disabled
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/ai-usage",
            None,
            None,
            None,
            None,
        ))
        .await
        .expect("ai usage");
    assert_eq!(ai.status(), StatusCode::OK);

    // Enabled jobs do not disturb existing Tasks API behavior.
    let tasks_dir = temp_state_dir("compat-tasks");
    let tasks = TaskService::from_config(&moto_dev_center_api::tasks::TasksConfig::from_values(
        Some("true"),
        tasks_dir.to_str(),
        Some(ORIGIN_VALUE),
    ));
    assert!(tasks.is_ready());
    let phc = phc_for(PASSPHRASE);
    let enabled = router_with(
        JobsService::from_config(&config(&dir, &phc, "1800", "600")),
        projects,
        tasks,
    );
    let mut tasks_request = request(Method::GET, "/api/tasks", None, None, None, None);
    tasks_request.headers_mut().remove(ORIGIN);
    let tasks_response = enabled.oneshot(tasks_request).await.expect("tasks");
    assert_eq!(tasks_response.status(), StatusCode::OK);
    fs::remove_dir_all(&dir).expect("cleanup");
    fs::remove_dir_all(&tasks_dir).expect("cleanup tasks");
}

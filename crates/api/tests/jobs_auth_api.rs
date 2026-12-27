//! Authentication and session foundation integration tests.
//!
//! Exercises disabled-by-default behavior, fail-closed configuration, Argon2id
//! login, secure cookies, expiry/rotation/logout, session-bound CSRF, canonical
//! Origin, spoofed identity/forwarding header rejection, throttling, and
//! tamper-evident sanitized audit events using only temporary fixtures.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
use rusqlite::Connection;
use tower::ServiceExt;

const ORIGIN_VALUE: &str = "https://jobs.example.test";
const PASSPHRASE: &str = "correct-operator-passphrase";
const WORKTREE_ROOT: &str = "/home/moto/projects/moto-dev-center-worktrees";
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_state_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "moto-jobs-api-{}-{}-{name}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp state dir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("mode 0700");
    dir
}

fn phc_for(password: &str, memory_kib: u32, iterations: u32) -> String {
    let salt = SaltString::from_b64("AAAAAAAAAAAAAAAAAAAAAA").expect("valid salt");
    let params = Params::new(memory_kib, iterations, 1, None).expect("valid params");
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password(password.as_bytes(), &salt)
        .expect("hash passphrase")
        .to_string()
}

fn config(state_dir: &Path, phc: &str) -> JobsConfig {
    config_with(
        state_dir,
        Some(ORIGIN_VALUE),
        Some(phc),
        Some("900"),
        Some("28800"),
        Some("5"),
        Some("300"),
    )
}

#[allow(clippy::too_many_arguments)]
fn config_with(
    state_dir: &Path,
    origin: Option<&str>,
    phc: Option<&str>,
    idle_ttl_secs: Option<&str>,
    abs_ttl_secs: Option<&str>,
    max_failed_logins: Option<&str>,
    lockout_secs: Option<&str>,
) -> JobsConfig {
    JobsConfig::from_values(
        Some("true"),
        state_dir.to_str(),
        origin,
        phc,
        Some(WORKTREE_ROOT),
        idle_ttl_secs,
        abs_ttl_secs,
        Some("600"),
        Some("1800"),
        max_failed_logins,
        lockout_secs,
        Some("2"),
        Some("65536"),
        Some("2000"),
    )
}

fn router_with_jobs(jobs: JobsService) -> Router {
    let stale_after = CollectorConfig::default().stale_after;
    app_with_all_domain_caches_tasks_jobs_and_static_assets(
        CollectorCache::new(stale_after),
        ProjectCache::new(stale_after),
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
            Some(ORIGIN_VALUE),
            None,
            None,
            Some(&body),
        ))
        .await
        .expect("login response");
    assert_eq!(response.status(), StatusCode::OK);
    let set_cookie = response
        .headers()
        .get(SET_COOKIE)
        .expect("Set-Cookie header")
        .to_str()
        .expect("cookie text")
        .to_owned();
    let cookie = set_cookie
        .split(';')
        .next()
        .expect("cookie pair")
        .to_owned();
    let json = body_json(response).await;
    let csrf = json["csrf_token"].as_str().expect("csrf token").to_owned();
    assert_eq!(json["authenticated"], true);
    (cookie, csrf, response_headers_for_cookie(&set_cookie))
}

fn response_headers_for_cookie(set_cookie: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(set_cookie).expect("header value"),
    );
    headers
}

#[tokio::test]
async fn disabled_by_default_preserves_existing_api() {
    let router = router_with_jobs(JobsService::disabled());
    for (method, path) in [
        (Method::GET, "/api/auth/session"),
        (Method::POST, "/api/auth/session/login"),
        (Method::POST, "/api/auth/session/logout"),
    ] {
        let response = router
            .clone()
            .oneshot(request(
                method,
                path,
                Some(ORIGIN_VALUE),
                None,
                None,
                Some("{}"),
            ))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body_json(response).await["error"]["code"], "jobs_disabled");
    }
    let health = router
        .clone()
        .oneshot(request(Method::GET, "/api/health", None, None, None, None))
        .await
        .expect("health");
    assert_eq!(health.status(), StatusCode::OK);
    assert_eq!(body_json(health).await["status"], "ok");
    let version = router
        .clone()
        .oneshot(request(Method::GET, "/api/version", None, None, None, None))
        .await
        .expect("version");
    assert_eq!(version.status(), StatusCode::OK);
    let absent = router
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/workspace-operations/create",
            Some(ORIGIN_VALUE),
            None,
            None,
            Some("{}"),
        ))
        .await
        .expect("unknown api");
    assert_eq!(absent.status(), StatusCode::NOT_FOUND);
    assert_eq!(body_json(absent).await["error"], "not_found");
}

#[tokio::test]
async fn fail_closed_configuration_rejects_invalid_settings() {
    let dir = temp_state_dir("fail-closed");
    let valid_phc = phc_for(PASSPHRASE, 32768, 1);
    let over_budget_phc = phc_for(PASSPHRASE, 131072, 1);
    let cases = vec![
        config_with(&dir, None, Some(&valid_phc), None, None, None, None),
        config_with(
            &dir,
            Some("http://jobs.example.test"),
            Some(&valid_phc),
            None,
            None,
            None,
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(PASSPHRASE),
            None,
            None,
            None,
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(&over_budget_phc),
            None,
            None,
            None,
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(&valid_phc),
            Some("0"),
            None,
            None,
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(&valid_phc),
            None,
            Some("999999"),
            None,
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(&valid_phc),
            None,
            None,
            Some("0"),
            None,
        ),
        config_with(
            &dir,
            Some(ORIGIN_VALUE),
            Some(&valid_phc),
            None,
            None,
            None,
            Some("999999"),
        ),
        JobsConfig::from_values(
            Some("true"),
            dir.to_str(),
            Some(ORIGIN_VALUE),
            Some(&valid_phc),
            Some("relative/worktrees"),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        ),
    ];
    for config in cases {
        let router = router_with_jobs(JobsService::from_config(&config));
        let status = router
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/auth/session",
                None,
                None,
                None,
                None,
            ))
            .await
            .expect("status");
        assert_eq!(
            status.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "config {:?} must fail closed",
            config
        );
        assert_ne!(body_json(status).await["error"]["code"], "jobs_disabled");
    }
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn login_issues_secure_cookie_and_status_is_truthful() {
    let dir = temp_state_dir("login");
    let phc = phc_for(PASSPHRASE, 32768, 1);
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &phc)));

    let unauthenticated = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            None,
            None,
            None,
        ))
        .await
        .expect("status");
    assert_eq!(unauthenticated.status(), StatusCode::OK);
    let json = body_json(unauthenticated).await;
    assert_eq!(json["authenticated"], false);
    assert!(json.get("csrf_token").is_none());

    let (cookie, csrf, headers) = login(&router, PASSPHRASE).await;
    let set_cookie = headers.get(SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.starts_with("__Host-moto_job_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/"));
    assert!(set_cookie.contains("Max-Age=900"));
    assert!(!set_cookie.contains("Domain="));
    assert_eq!(csrf.len(), 64);

    let authenticated = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
            None,
        ))
        .await
        .expect("status");
    assert_eq!(authenticated.status(), StatusCode::OK);
    let json = body_json(authenticated).await;
    assert_eq!(json["authenticated"], true);
    assert_eq!(json["csrf_token"], csrf);
    assert!(json["expires_at_unix_ms"].as_i64().is_some());
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn logout_rotation_and_credential_revocation_invalidate_sessions() {
    let dir = temp_state_dir("rotation");
    let first_phc = phc_for(PASSPHRASE, 32768, 1);
    let second_phc = phc_for("rotated-operator-passphrase", 32768, 1);
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &first_phc)));

    let (first_cookie, first_csrf, _) = login(&router, PASSPHRASE).await;
    let (second_cookie, second_csrf, _) = login(&router, PASSPHRASE).await;
    let stale = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            Some(&first_cookie),
            None,
            None,
        ))
        .await
        .expect("stale status");
    assert_eq!(body_json(stale).await["authenticated"], false);

    let logout = router
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/auth/session/logout",
            Some(ORIGIN_VALUE),
            Some(&second_cookie),
            Some(&second_csrf),
            Some("{}"),
        ))
        .await
        .expect("logout");
    assert_eq!(logout.status(), StatusCode::OK);
    assert!(
        logout
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );

    let (cookie_before_rotation, _, _) = login(&router, PASSPHRASE).await;
    let rotated = router_with_jobs(JobsService::from_config(&config(&dir, &second_phc)));
    let revoked = rotated
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie_before_rotation),
            None,
            None,
        ))
        .await
        .expect("revoked status");
    assert_eq!(body_json(revoked).await["authenticated"], false);

    let old_password = rotated
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/auth/session/login",
            Some(ORIGIN_VALUE),
            None,
            None,
            Some(&serde_json::json!({"credential": PASSPHRASE}).to_string()),
        ))
        .await
        .expect("old password");
    assert_eq!(old_password.status(), StatusCode::UNAUTHORIZED);

    let (_, _, _) = login(&rotated, "rotated-operator-passphrase").await;
    let _ = first_csrf;
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn idle_and_absolute_session_expiry_are_enforced() {
    let dir = temp_state_dir("expiry");
    let phc = phc_for(PASSPHRASE, 32768, 1);
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &phc)));
    let (cookie, _, _) = login(&router, PASSPHRASE).await;

    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("open sqlite");
        connection
            .execute("UPDATE sessions SET idle_expires_at_unix_ms = 1", [])
            .expect("expire idle");
    }
    let response = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
            None,
        ))
        .await
        .expect("expired status");
    assert_eq!(body_json(response).await["authenticated"], false);

    let (cookie, _, _) = login(&router, PASSPHRASE).await;
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("open sqlite");
        connection
            .execute("UPDATE sessions SET absolute_expires_at_unix_ms = 1", [])
            .expect("expire absolute");
    }
    let response = router
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            Some(&cookie),
            None,
            None,
        ))
        .await
        .expect("expired status");
    assert_eq!(body_json(response).await["authenticated"], false);
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn origin_csrf_content_type_and_spoofed_identity_headers_are_rejected() {
    let dir = temp_state_dir("csrf");
    let phc = phc_for(PASSPHRASE, 32768, 1);
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &phc)));
    let (cookie, csrf, _) = login(&router, PASSPHRASE).await;
    let logout_body = "{}";

    for bad_origin in [
        None,
        Some("null"),
        Some(""),
        Some("https://evil.example.test"),
        Some("https://jobs.example.test/path"),
        Some("https://jobs.example.test, https://evil.example.test"),
    ] {
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/auth/session/logout",
                bad_origin,
                Some(&cookie),
                Some(&csrf),
                Some(logout_body),
            ))
            .await
            .expect("logout");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin")
        );
    }

    for bad_csrf in [None, Some("0".repeat(64).as_str()), Some("short")] {
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/auth/session/logout",
                Some(ORIGIN_VALUE),
                Some(&cookie),
                bad_csrf,
                Some(logout_body),
            ))
            .await
            .expect("logout");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let mut non_json = request(
        Method::POST,
        "/api/auth/session/logout",
        Some(ORIGIN_VALUE),
        Some(&cookie),
        Some(&csrf),
        Some("credential=test"),
    );
    non_json.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    let response = router
        .clone()
        .oneshot(non_json)
        .await
        .expect("non-json logout");
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let preflight = router
        .clone()
        .oneshot(request(
            Method::OPTIONS,
            "/api/auth/session/login",
            Some(ORIGIN_VALUE),
            None,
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

    for forged in [
        "Tailscale-User-Login: operator@tailnet.ts.net",
        "X-Forwarded-User: operator",
        "X-Forwarded-For: 100.64.0.1",
        "Forwarded: for=100.64.0.1;host=jobs.example.test;proto=https",
        "Host: jobs.example.test",
        "X-Forwarded-Host: jobs.example.test",
        "X-Forwarded-Proto: https",
    ] {
        let (name, value) = forged.split_once(':').expect("header pair");
        let mut direct = request(
            Method::POST,
            "/api/auth/session/logout",
            Some(ORIGIN_VALUE),
            None,
            None,
            Some(logout_body),
        );
        direct
            .headers_mut()
            .insert(name, HeaderValue::from_str(value.trim()).expect("header"));
        let response = router
            .clone()
            .oneshot(direct)
            .await
            .expect("direct loopback attempt");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "forged header must not authenticate: {forged}"
        );
    }

    // Authenticated session + forged identity headers cannot create a second identity; logout still succeeds.
    let mut authenticated_spoof = request(
        Method::POST,
        "/api/auth/session/logout",
        Some(ORIGIN_VALUE),
        Some(&cookie),
        Some(&csrf),
        Some(logout_body),
    );
    authenticated_spoof.headers_mut().insert(
        "Tailscale-User-Login",
        HeaderValue::from_static("someone-else@tailnet.ts.net"),
    );
    let response = router
        .oneshot(authenticated_spoof)
        .await
        .expect("authenticated logout");
    assert_eq!(response.status(), StatusCode::OK);
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn login_throttling_and_audit_events_are_sanitized_and_tamper_evident() {
    let dir = temp_state_dir("throttle");
    let phc = phc_for(PASSPHRASE, 32768, 1);
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &phc)));
    let bad_body = serde_json::json!({"credential": "supersecret-wrong-passphrase"}).to_string();
    for _ in 0..5 {
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/auth/session/login",
                Some(ORIGIN_VALUE),
                None,
                None,
                Some(&bad_body),
            ))
            .await
            .expect("bad login");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            body_json(response).await["error"]["message"],
            "Authentication failed"
        );
    }
    let throttled = router
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/auth/session/login",
            Some(ORIGIN_VALUE),
            None,
            None,
            Some(&serde_json::json!({"credential": PASSPHRASE}).to_string()),
        ))
        .await
        .expect("throttled login");
    assert_eq!(throttled.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        body_json(throttled).await["error"]["message"],
        "Authentication is temporarily unavailable"
    );

    let connection = Connection::open(dir.join("jobs.sqlite3")).expect("open sqlite");
    let mut statement = connection
        .prepare("SELECT event_type, reason_code, outcome_code FROM job_audit_events ORDER BY seq")
        .expect("prepare");
    let rows: Vec<(String, Option<String>, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("query")
        .map(|row| row.expect("row"))
        .collect();
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|(event, reason, _)| {
        *event == "auth_failed"
            || (*event == "auth_busy" && reason.as_deref() == Some("login_locked_out"))
    }));
    drop(statement);
    drop(connection);

    // Tamper-evident within API-owned storage, not tamper-proof against DB write access.
    let store = moto_dev_center_api::jobs::store::JobStore::open(&dir).expect("open store");
    assert!(store.verify_audit_chain().expect("verify chain"));
    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("open sqlite");
        connection
            .execute(
                "UPDATE job_audit_events SET outcome_code = 'succeeded' WHERE seq = 1",
                [],
            )
            .expect("tamper");
    }
    assert!(!store.verify_audit_chain().expect("verify tampered chain"));
    fs::remove_dir_all(&dir).expect("cleanup");
}

#[tokio::test]
async fn unsafe_storage_and_newer_schema_fail_closed() {
    let dir = temp_state_dir("unsafe");
    let phc = phc_for(PASSPHRASE, 32768, 1);
    let service = JobsService::from_config(&config(&dir, &phc));
    assert_eq!(service.state_code(), "enabled");
    drop(service);

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o750)).expect("widen");
    assert_eq!(
        JobsService::from_config(&config(&dir, &phc)).state_code(),
        "job_storage_unavailable"
    );
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restore");

    {
        let connection = Connection::open(dir.join("jobs.sqlite3")).expect("open sqlite");
        connection
            .pragma_update(None, "user_version", 99)
            .expect("bump schema");
    }
    let router = router_with_jobs(JobsService::from_config(&config(&dir, &phc)));
    let response = router
        .oneshot(request(
            Method::GET,
            "/api/auth/session",
            None,
            None,
            None,
            None,
        ))
        .await
        .expect("status");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "job_storage_schema_incompatible"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}

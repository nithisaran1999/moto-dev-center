//! Disabled-by-default authenticated job foundation: fail-closed configuration,
//! owner-only SQLite persistence, Argon2id passphrase verification, bounded
//! session lifecycle, and Origin/CSRF layered mutation protection.
//!
//! Job intake, approval, and handoff handlers are added in a later batch.

pub mod auth;
pub mod error;
pub mod handlers;
pub mod store;

use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Extension, Request, State};
use axum::http::header::{CONTENT_TYPE, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use moto_dev_center_core::{
    DEFAULT_JOB_ABS_TTL_SECS, DEFAULT_JOB_APPROVAL_TTL_SECS, DEFAULT_JOB_ARGON2_MAX_CONCURRENCY,
    DEFAULT_JOB_ARGON2_MAX_MEMORY_KIB, DEFAULT_JOB_ARGON2_TIMEOUT_MS, DEFAULT_JOB_IDLE_TTL_SECS,
    DEFAULT_JOB_INTAKE_TTL_SECS, DEFAULT_JOB_LOCKOUT_SECS, DEFAULT_JOB_MAX_FAILED_LOGINS,
    JOB_AUTH_COOKIE_NAME, JOB_CREDENTIAL_MAX_CHARS, JOB_CSRF_HEADER, JOB_LOGIN_MAX_BODY_BYTES,
    JOBS_ABS_TTL_SECS_ENV, JOBS_APPROVAL_TTL_SECS_ENV, JOBS_ARGON2_MAX_CONCURRENCY_ENV,
    JOBS_ARGON2_MAX_MEMORY_KIB_ENV, JOBS_ARGON2_TIMEOUT_MS_ENV, JOBS_ENABLED_ENV,
    JOBS_IDLE_TTL_SECS_ENV, JOBS_INTAKE_TTL_SECS_ENV, JOBS_LOCKOUT_SECS_ENV,
    JOBS_MAX_FAILED_LOGINS_ENV, JOBS_PASSPHRASE_HASH_ENV, JOBS_STATE_DIR_ENV,
    JOBS_TRUSTED_ORIGIN_ENV, JOBS_WORKTREE_ROOT_ENV, JobLoginRequest, JobSessionStatusResponse,
    MAX_JOB_ABS_TTL_SECS, MAX_JOB_APPROVAL_TTL_SECS, MAX_JOB_ARGON2_MAX_CONCURRENCY,
    MAX_JOB_ARGON2_MEMORY_KIB, MAX_JOB_ARGON2_TIMEOUT_MS, MAX_JOB_IDLE_TTL_SECS,
    MAX_JOB_INTAKE_TTL_SECS, MAX_JOB_LOCKOUT_SECS, MAX_JOB_MAX_FAILED_LOGINS,
    MIN_JOB_ARGON2_MEMORY_KIB, normalize_origin, origin_header_matches, sha256_hex,
    validate_canonical_path,
};
use tokio::sync::Semaphore;

use crate::AppState;
use auth::{PhcConfig, VerifyError, parse_argon2id_phc, random_token, verify_passphrase};
use error::{JobError, sanitized_reason, store_error_response};
use store::{JobStore, NewAuditEvent, SessionRecord, now_unix_ms};

/// Raw configuration values for the authenticated job feature.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobsConfig {
    pub enabled_raw: Option<String>,
    pub state_dir_raw: Option<String>,
    pub trusted_origin_raw: Option<String>,
    pub passphrase_hash_raw: Option<String>,
    pub worktree_root_raw: Option<String>,
    pub idle_ttl_secs_raw: Option<String>,
    pub abs_ttl_secs_raw: Option<String>,
    pub approval_ttl_secs_raw: Option<String>,
    pub intake_ttl_secs_raw: Option<String>,
    pub max_failed_logins_raw: Option<String>,
    pub lockout_secs_raw: Option<String>,
    pub argon2_max_concurrency_raw: Option<String>,
    pub argon2_max_memory_kib_raw: Option<String>,
    pub argon2_timeout_ms_raw: Option<String>,
}

impl JobsConfig {
    /// Load raw job configuration from the process environment.
    pub fn from_env() -> Self {
        Self {
            enabled_raw: env::var(JOBS_ENABLED_ENV).ok(),
            state_dir_raw: env::var(JOBS_STATE_DIR_ENV).ok(),
            trusted_origin_raw: env::var(JOBS_TRUSTED_ORIGIN_ENV).ok(),
            passphrase_hash_raw: env::var(JOBS_PASSPHRASE_HASH_ENV).ok(),
            worktree_root_raw: env::var(JOBS_WORKTREE_ROOT_ENV).ok(),
            idle_ttl_secs_raw: env::var(JOBS_IDLE_TTL_SECS_ENV).ok(),
            abs_ttl_secs_raw: env::var(JOBS_ABS_TTL_SECS_ENV).ok(),
            approval_ttl_secs_raw: env::var(JOBS_APPROVAL_TTL_SECS_ENV).ok(),
            intake_ttl_secs_raw: env::var(JOBS_INTAKE_TTL_SECS_ENV).ok(),
            max_failed_logins_raw: env::var(JOBS_MAX_FAILED_LOGINS_ENV).ok(),
            lockout_secs_raw: env::var(JOBS_LOCKOUT_SECS_ENV).ok(),
            argon2_max_concurrency_raw: env::var(JOBS_ARGON2_MAX_CONCURRENCY_ENV).ok(),
            argon2_max_memory_kib_raw: env::var(JOBS_ARGON2_MAX_MEMORY_KIB_ENV).ok(),
            argon2_timeout_ms_raw: env::var(JOBS_ARGON2_TIMEOUT_MS_ENV).ok(),
        }
    }

    /// Build raw job configuration from optional named values.
    #[allow(clippy::too_many_arguments)]
    pub fn from_values(
        enabled: Option<&str>,
        state_dir: Option<&str>,
        trusted_origin: Option<&str>,
        passphrase_hash: Option<&str>,
        worktree_root: Option<&str>,
        idle_ttl_secs: Option<&str>,
        abs_ttl_secs: Option<&str>,
        approval_ttl_secs: Option<&str>,
        intake_ttl_secs: Option<&str>,
        max_failed_logins: Option<&str>,
        lockout_secs: Option<&str>,
        argon2_max_concurrency: Option<&str>,
        argon2_max_memory_kib: Option<&str>,
        argon2_timeout_ms: Option<&str>,
    ) -> Self {
        fn clean(value: Option<&str>) -> Option<String> {
            value
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        }
        Self {
            enabled_raw: clean(enabled),
            state_dir_raw: clean(state_dir),
            trusted_origin_raw: clean(trusted_origin),
            passphrase_hash_raw: clean(passphrase_hash),
            worktree_root_raw: clean(worktree_root),
            idle_ttl_secs_raw: clean(idle_ttl_secs),
            abs_ttl_secs_raw: clean(abs_ttl_secs),
            approval_ttl_secs_raw: clean(approval_ttl_secs),
            intake_ttl_secs_raw: clean(intake_ttl_secs),
            max_failed_logins_raw: clean(max_failed_logins),
            lockout_secs_raw: clean(lockout_secs),
            argon2_max_concurrency_raw: clean(argon2_max_concurrency),
            argon2_max_memory_kib_raw: clean(argon2_max_memory_kib),
            argon2_timeout_ms_raw: clean(argon2_timeout_ms),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct ReadyConfig {
    pub(super) trusted_origin: String,
    pub(super) phc: PhcConfig,
    pub(super) idle_ttl_ms: i64,
    pub(super) abs_ttl_ms: i64,
    pub(super) approval_ttl_ms: i64,
    pub(super) intake_ttl_ms: i64,
    pub(super) max_failed_logins: u32,
    pub(super) lockout_ms: i64,
    pub(super) argon2_timeout: Duration,
    pub(super) argon2_semaphore: Arc<Semaphore>,
    pub(super) worktree_root: String,
}

#[derive(Debug, Clone)]
pub(super) struct ReadyContext {
    store: JobStore,
    config: Arc<ReadyConfig>,
}

#[derive(Debug, Clone)]
enum JobsServiceState {
    Disabled,
    Unavailable {
        code: &'static str,
        message: &'static str,
    },
    Ready(ReadyContext),
}

/// Cloneable, fail-closed service for the authenticated job foundation.
#[derive(Debug, Clone)]
pub struct JobsService {
    inner: Arc<JobsServiceState>,
}

impl JobsService {
    pub fn disabled() -> Self {
        Self {
            inner: Arc::new(JobsServiceState::Disabled),
        }
    }

    /// Validate configuration and open storage only when fully valid.
    pub fn from_config(config: &JobsConfig) -> Self {
        let enabled = match config.enabled_raw.as_deref() {
            None => false,
            Some(raw) if raw.eq_ignore_ascii_case("false") => false,
            Some(raw) if raw.eq_ignore_ascii_case("true") => true,
            Some(_) => {
                return Self::unavailable(
                    "job_configuration_invalid",
                    "Job enablement configuration is invalid",
                );
            }
        };
        if !enabled {
            return Self::disabled();
        }
        let Some(state_dir_raw) = config.state_dir_raw.as_deref() else {
            return Self::unavailable(
                "job_configuration_invalid",
                "Job state directory is not configured",
            );
        };
        if state_dir_raw.contains('\0') {
            return Self::unavailable(
                "job_configuration_invalid",
                "Job state directory configuration is invalid",
            );
        }
        let Some(origin_raw) = config.trusted_origin_raw.as_deref() else {
            return Self::unavailable(
                "job_origin_configuration_invalid",
                "Trusted job origin is not configured",
            );
        };
        let trusted_origin = match normalize_origin(origin_raw) {
            Ok(origin) if origin.starts_with("https://") => origin,
            _ => {
                return Self::unavailable(
                    "job_origin_configuration_invalid",
                    "Trusted job origin must be a single canonical HTTPS origin",
                );
            }
        };
        let Some(worktree_root_raw) = config.worktree_root_raw.as_deref() else {
            return Self::unavailable(
                "job_configuration_invalid",
                "Canonical worktree root is not configured",
            );
        };
        if validate_canonical_path(worktree_root_raw).is_err() {
            return Self::unavailable(
                "job_configuration_invalid",
                "Canonical worktree root configuration is invalid",
            );
        }
        let max_memory_kib = match parse_bounded(
            config.argon2_max_memory_kib_raw.as_deref(),
            u64::from(DEFAULT_JOB_ARGON2_MAX_MEMORY_KIB),
            u64::from(MIN_JOB_ARGON2_MEMORY_KIB),
            u64::from(MAX_JOB_ARGON2_MEMORY_KIB),
        ) {
            Ok(value) => value as u32,
            Err(_) => {
                return Self::unavailable(
                    "job_argon2_configuration_invalid",
                    "Argon2id memory bound is invalid",
                );
            }
        };
        let Some(hash_raw) = config.passphrase_hash_raw.as_deref() else {
            return Self::unavailable(
                "job_passphrase_configuration_invalid",
                "Operator passphrase hash is not configured",
            );
        };
        let phc = match parse_argon2id_phc(hash_raw, max_memory_kib) {
            Ok(parsed) => parsed,
            Err(_) => {
                return Self::unavailable(
                    "job_passphrase_configuration_invalid",
                    "Operator passphrase hash is invalid or outside resource bounds",
                );
            }
        };
        let max_concurrency = match parse_bounded(
            config.argon2_max_concurrency_raw.as_deref(),
            DEFAULT_JOB_ARGON2_MAX_CONCURRENCY as u64,
            1,
            MAX_JOB_ARGON2_MAX_CONCURRENCY as u64,
        ) {
            Ok(value) => value as usize,
            Err(_) => {
                return Self::unavailable(
                    "job_argon2_configuration_invalid",
                    "Argon2id concurrency bound is invalid",
                );
            }
        };
        let argon2_timeout_ms = match parse_bounded(
            config.argon2_timeout_ms_raw.as_deref(),
            DEFAULT_JOB_ARGON2_TIMEOUT_MS,
            100,
            MAX_JOB_ARGON2_TIMEOUT_MS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable(
                    "job_argon2_configuration_invalid",
                    "Argon2id timeout bound is invalid",
                );
            }
        };
        let idle_ttl_secs = match parse_bounded(
            config.idle_ttl_secs_raw.as_deref(),
            DEFAULT_JOB_IDLE_TTL_SECS,
            1,
            MAX_JOB_IDLE_TTL_SECS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable("job_configuration_invalid", "Idle TTL is invalid");
            }
        };
        let abs_ttl_secs = match parse_bounded(
            config.abs_ttl_secs_raw.as_deref(),
            DEFAULT_JOB_ABS_TTL_SECS,
            1,
            MAX_JOB_ABS_TTL_SECS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable("job_configuration_invalid", "Absolute TTL is invalid");
            }
        };
        let approval_ttl_secs = match parse_bounded(
            config.approval_ttl_secs_raw.as_deref(),
            DEFAULT_JOB_APPROVAL_TTL_SECS,
            1,
            MAX_JOB_APPROVAL_TTL_SECS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable("job_configuration_invalid", "Approval TTL is invalid");
            }
        };
        let intake_ttl_secs = match parse_bounded(
            config.intake_ttl_secs_raw.as_deref(),
            DEFAULT_JOB_INTAKE_TTL_SECS,
            1,
            MAX_JOB_INTAKE_TTL_SECS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable("job_configuration_invalid", "Intake TTL is invalid");
            }
        };
        let max_failed_logins = match parse_bounded(
            config.max_failed_logins_raw.as_deref(),
            DEFAULT_JOB_MAX_FAILED_LOGINS as u64,
            1,
            MAX_JOB_MAX_FAILED_LOGINS as u64,
        ) {
            Ok(value) => value as u32,
            Err(_) => {
                return Self::unavailable(
                    "job_configuration_invalid",
                    "Failed-login threshold is invalid",
                );
            }
        };
        let lockout_secs = match parse_bounded(
            config.lockout_secs_raw.as_deref(),
            DEFAULT_JOB_LOCKOUT_SECS,
            1,
            MAX_JOB_LOCKOUT_SECS,
        ) {
            Ok(value) => value,
            Err(_) => {
                return Self::unavailable(
                    "job_configuration_invalid",
                    "Failed-login lockout is invalid",
                );
            }
        };

        let store = match JobStore::open(&PathBuf::from(state_dir_raw)) {
            Ok(store) => store,
            Err(error) => return Self::from_store_error(error),
        };
        // Credential rotation revokes all sessions issued under previous hashes.
        if let Err(error) = store.revoke_sessions_except_credential(&phc.credential_hash_digest) {
            return Self::from_store_error(error);
        }
        Self {
            inner: Arc::new(JobsServiceState::Ready(ReadyContext {
                store,
                config: Arc::new(ReadyConfig {
                    trusted_origin,
                    phc,
                    idle_ttl_ms: (idle_ttl_secs * 1000) as i64,
                    abs_ttl_ms: (abs_ttl_secs * 1000) as i64,
                    approval_ttl_ms: (approval_ttl_secs * 1000) as i64,
                    intake_ttl_ms: (intake_ttl_secs * 1000) as i64,
                    max_failed_logins,
                    lockout_ms: (lockout_secs * 1000) as i64,
                    argon2_timeout: Duration::from_millis(argon2_timeout_ms),
                    argon2_semaphore: Arc::new(Semaphore::new(max_concurrency)),
                    worktree_root: worktree_root_raw.to_owned(),
                }),
            })),
        }
    }

    fn unavailable(code: &'static str, message: &'static str) -> Self {
        Self {
            inner: Arc::new(JobsServiceState::Unavailable { code, message }),
        }
    }

    fn from_store_error(error: store::StoreError) -> Self {
        match error {
            store::StoreError::SchemaIncompatible => Self::unavailable(
                "job_storage_schema_incompatible",
                "Job storage schema is newer than this release supports",
            ),
            _ => Self::unavailable(
                "job_storage_unavailable",
                "Job storage is unavailable or rejected by validation",
            ),
        }
    }

    pub(super) fn ready(&self) -> Result<ReadyContext, JobError> {
        match self.inner.as_ref() {
            JobsServiceState::Disabled => Err(JobError::disabled()),
            JobsServiceState::Unavailable { code, message } => Err(JobError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                code,
                message,
            )),
            JobsServiceState::Ready(context) => Ok(context.clone()),
        }
    }

    pub fn state_code(&self) -> &'static str {
        match self.inner.as_ref() {
            JobsServiceState::Disabled => "disabled",
            JobsServiceState::Unavailable { code, .. } => code,
            JobsServiceState::Ready(_) => "enabled",
        }
    }
}

fn parse_bounded(raw: Option<&str>, default: u64, min: u64, max: u64) -> Result<u64, ()> {
    let Some(value) = raw else {
        return Ok(default);
    };
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    let parsed: u64 = value.parse().map_err(|_| ())?;
    if !(min..=max).contains(&parsed) {
        return Err(());
    }
    Ok(parsed)
}

/// Routes for the authenticated job foundation, guarded by session/Origin/CSRF.
pub(crate) fn router(jobs: JobsService) -> Router<AppState> {
    Router::new()
        .route("/api/auth/session", get(session_status))
        .route("/api/auth/session/login", post(session_login))
        .route("/api/auth/session/logout", post(session_logout))
        .route(
            "/api/jobs",
            get(handlers::list_jobs).post(handlers::create_job),
        )
        .route("/api/jobs/{id}", get(handlers::get_job))
        .route("/api/jobs/{id}/review", post(handlers::review_job))
        .route("/api/jobs/{id}/reject", post(handlers::reject_job))
        .route("/api/jobs/{id}/cancel", post(handlers::cancel_job))
        .route("/api/jobs/{id}/step-up", post(handlers::step_up_job))
        .route("/api/jobs/{id}/approve", post(handlers::approve_job))
        .route("/api/jobs/{id}/handoff", get(handlers::handoff_bundle))
        .route(
            "/api/jobs/{id}/handoff-outcome",
            post(handlers::handoff_outcome),
        )
        .layer(DefaultBodyLimit::max(JOB_LOGIN_MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(jobs, job_guard))
}

#[derive(Clone)]
pub(super) struct AuthSession {
    token_hash: String,
    csrf_hash: String,
    csrf_token: String,
    expires_at_unix_ms: i64,
}

fn csrf_token_for_session(session_token: &str) -> String {
    sha256_hex(format!("moto-job-csrf:{session_token}").as_bytes())
}

pub(super) fn short_session_id(token_hash: &str) -> String {
    token_hash.chars().take(16).collect()
}

fn cookie_session_token(headers: &HeaderMap) -> Option<String> {
    let cookies: Vec<_> = headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| *name == JOB_AUTH_COOKIE_NAME)
        .map(|(_, value)| value.trim())
        .collect();
    let token = cookies.into_iter().next()?;
    if token.len() != 43
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    Some(token.to_owned())
}

fn authenticated_session(context: &ReadyContext, headers: &HeaderMap) -> Option<AuthSession> {
    let session_token = cookie_session_token(headers)?;
    let token_hash = sha256_hex(session_token.as_bytes());
    let record = match context.store.get_session(&token_hash) {
        Ok(Some(record)) => record,
        _ => return None,
    };
    let now = now_unix_ms();
    if record.credential_hash_digest != context.config.phc.credential_hash_digest
        || now >= record.idle_expires_at_unix_ms
        || now >= record.absolute_expires_at_unix_ms
    {
        let _ = context.store.delete_session(&token_hash);
        let _ = context.store.append_audit_event(
            &NewAuditEvent {
                event_type: "auth_logout",
                job_id: None,
                session_id: Some(&short_session_id(&token_hash)),
                approval_id: None,
                request_digest: None,
                outcome_code: "rejected",
                reason_code: Some("session_expired_or_credential_rotated"),
            },
            now,
        );
        return None;
    }
    let csrf_token = csrf_token_for_session(&session_token);
    if !auth::constant_time_eq(
        sha256_hex(csrf_token.as_bytes()).as_bytes(),
        record.csrf_hash.as_bytes(),
    ) {
        let _ = context.store.delete_session(&token_hash);
        return None;
    }
    let idle_expires_at_unix_ms =
        (now.saturating_add(context.config.idle_ttl_ms)).min(record.absolute_expires_at_unix_ms);
    if let Err(error) = context
        .store
        .touch_session(&token_hash, now, idle_expires_at_unix_ms)
    {
        tracing::warn!(error_code = ?error, "job session idle refresh failed");
        return None;
    }
    Some(AuthSession {
        token_hash,
        csrf_hash: record.csrf_hash,
        csrf_token,
        expires_at_unix_ms: idle_expires_at_unix_ms,
    })
}

fn validate_origin_headers(headers: &HeaderMap, trusted_origin: &str) -> Result<(), JobError> {
    let origins: Vec<_> = headers.get_all(ORIGIN).iter().collect();
    if origins.len() != 1 {
        return Err(JobError::forbidden_origin());
    }
    let origin = origins[0]
        .to_str()
        .map_err(|_| JobError::forbidden_origin())?;
    if !origin_header_matches(origin, trusted_origin) {
        return Err(JobError::forbidden_origin());
    }
    Ok(())
}

fn validate_json_content_type(headers: &HeaderMap) -> Result<(), JobError> {
    let content_types: Vec<_> = headers.get_all(CONTENT_TYPE).iter().collect();
    if content_types.len() != 1 {
        return Err(JobError::unsupported_content_type());
    }
    let value = content_types[0]
        .to_str()
        .map_err(|_| JobError::unsupported_content_type())?;
    let media_type = value.split(';').next().unwrap_or("").trim();
    if !media_type.eq_ignore_ascii_case("application/json") {
        return Err(JobError::unsupported_content_type());
    }
    Ok(())
}

fn validate_csrf_header(session: &AuthSession, headers: &HeaderMap) -> Result<(), JobError> {
    let values: Vec<_> = headers.get_all(JOB_CSRF_HEADER).iter().collect();
    if values.len() != 1 {
        return Err(JobError::forbidden_csrf());
    }
    let provided = values[0].to_str().map_err(|_| JobError::forbidden_csrf())?;
    if provided.len() != 64
        || !auth::constant_time_eq(
            sha256_hex(provided.as_bytes()).as_bytes(),
            session.csrf_hash.as_bytes(),
        )
    {
        return Err(JobError::forbidden_csrf());
    }
    Ok(())
}

async fn job_guard(State(jobs): State<JobsService>, mut request: Request, next: Next) -> Response {
    if *request.method() == Method::OPTIONS {
        return JobError::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "job_method_rejected",
            "Unsupported method",
        )
        .into_response();
    }
    let ready = match jobs.ready() {
        Ok(ready) => ready,
        Err(error) => return error.into_response(),
    };
    let path = request.uri().path();
    let is_status =
        path == "/api/auth/session" && matches!(*request.method(), Method::GET | Method::HEAD);
    if is_status {
        let session = authenticated_session(&ready, request.headers());
        request.extensions_mut().insert(session);
        return next.run(request).await;
    }
    if path == "/api/auth/session/login" {
        if let Err(error) = validate_origin_headers(request.headers(), &ready.config.trusted_origin)
        {
            return error.into_response();
        }
        if let Err(error) = validate_json_content_type(request.headers()) {
            return error.into_response();
        }
        request.extensions_mut().insert(None::<AuthSession>);
        return next.run(request).await;
    }
    let Some(session) = authenticated_session(&ready, request.headers()) else {
        return JobError::unauthenticated().into_response();
    };
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        if let Err(error) = validate_origin_headers(request.headers(), &ready.config.trusted_origin)
        {
            return error.into_response();
        }
        if let Err(error) = validate_json_content_type(request.headers()) {
            return error.into_response();
        }
        if let Err(error) = validate_csrf_header(&session, request.headers()) {
            return error.into_response();
        }
        if path.starts_with("/api/jobs") {
            let values: Vec<_> = request
                .headers()
                .get_all(moto_dev_center_core::JOB_IDEMPOTENCY_HEADER)
                .iter()
                .collect();
            if values.len() != 1
                || values[0].to_str().map_or(true, |v| {
                    moto_dev_center_core::validate_idempotency_key(v).is_err()
                })
            {
                return JobError::new(
                    StatusCode::BAD_REQUEST,
                    "job_idempotency_required",
                    "Exactly one valid Idempotency-Key header is required",
                )
                .into_response();
            }
        }
    }
    request.extensions_mut().insert(Some(session));
    next.run(request).await
}

fn session_cookie(token: &str, max_age_secs: i64) -> HeaderValue {
    let value = format!(
        "{JOB_AUTH_COOKIE_NAME}={token}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age={max_age_secs}"
    );
    HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static(""))
}

async fn session_status(
    Extension(session): Extension<Option<AuthSession>>,
) -> Json<JobSessionStatusResponse> {
    Json(JobSessionStatusResponse {
        authenticated: session.is_some(),
        expires_at_unix_ms: session.as_ref().map(|s| s.expires_at_unix_ms),
        csrf_token: session.map(|s| s.csrf_token),
    })
}

async fn session_login(
    State(state): State<AppState>,
    body: Result<Json<JobLoginRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let ready = match state.jobs.ready() {
        Ok(ready) => ready,
        Err(error) => return error.into_response(),
    };
    let now = now_unix_ms();
    let window_ms = ready.config.lockout_ms;
    match ready.store.failed_login_count(now, window_ms) {
        Ok(count) if count >= ready.config.max_failed_logins => {
            let _ = ready.store.append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_busy",
                    job_id: None,
                    session_id: None,
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "rejected",
                    reason_code: Some("login_locked_out"),
                },
                now,
            );
            return JobError::busy().into_response();
        }
        Err(error) => return store_error_response(error).into_response(),
        _ => {}
    }
    let credential = match body {
        Ok(Json(request))
            if !request.credential.is_empty()
                && request.credential.chars().count() <= JOB_CREDENTIAL_MAX_CHARS
                && !request.credential.chars().any(char::is_control) =>
        {
            request.credential
        }
        _ => {
            record_failed_login(&ready, now);
            return JobError::invalid_credential().into_response();
        }
    };
    let verified = verify_passphrase(
        &ready.config.phc,
        &credential,
        ready.config.argon2_timeout,
        &ready.config.argon2_semaphore,
    )
    .await;
    match verified {
        Ok(true) => {
            let now = now_unix_ms();
            let session_token = match random_token() {
                Ok(token) => token,
                Err(_) => return JobError::busy().into_response(),
            };
            let csrf_token = csrf_token_for_session(&session_token);
            let token_hash = sha256_hex(session_token.as_bytes());
            let record = SessionRecord {
                token_hash: token_hash.clone(),
                csrf_hash: sha256_hex(csrf_token.as_bytes()),
                credential_hash_digest: ready.config.phc.credential_hash_digest.clone(),
                created_at_unix_ms: now,
                last_seen_at_unix_ms: now,
                idle_expires_at_unix_ms: now.saturating_add(ready.config.idle_ttl_ms),
                absolute_expires_at_unix_ms: now.saturating_add(ready.config.abs_ttl_ms),
            };
            if let Err(error) = ready.store.replace_session(&record) {
                return store_error_response(error).into_response();
            }
            if let Err(error) = ready.store.clear_login_attempts() {
                return store_error_response(error).into_response();
            }
            let session_id = short_session_id(&token_hash);
            if let Err(error) = ready.store.append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_login",
                    job_id: None,
                    session_id: Some(&session_id),
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                now,
            ) {
                return store_error_response(error).into_response();
            }
            let max_age_secs = (ready.config.idle_ttl_ms / 1000).max(1);
            let mut headers = HeaderMap::new();
            headers.insert(SET_COOKIE, session_cookie(&session_token, max_age_secs));
            (
                headers,
                Json(JobSessionStatusResponse {
                    authenticated: true,
                    expires_at_unix_ms: Some(
                        record
                            .absolute_expires_at_unix_ms
                            .min(record.idle_expires_at_unix_ms),
                    ),
                    csrf_token: Some(csrf_token),
                }),
            )
                .into_response()
        }
        Ok(false) => {
            record_failed_login(&ready, now);
            JobError::invalid_credential().into_response()
        }
        Err(VerifyError::Busy) => {
            let _ = ready.store.append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_busy",
                    job_id: None,
                    session_id: None,
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "rejected",
                    reason_code: Some("verification_saturated"),
                },
                now,
            );
            JobError::busy().into_response()
        }
        Err(VerifyError::Internal) => JobError::busy().into_response(),
    }
}

fn record_failed_login(context: &ReadyContext, now: i64) {
    let window_ms = context.config.lockout_ms;
    match context.store.record_failed_login(now, window_ms) {
        Ok(count) => {
            let reason = sanitized_reason(
                if count >= context.config.max_failed_logins {
                    "invalid_credential_lockout"
                } else {
                    "invalid_credential"
                },
                32,
            );
            let _ = context.store.append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_failed",
                    job_id: None,
                    session_id: None,
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "rejected",
                    reason_code: Some(&reason),
                },
                now,
            );
        }
        Err(error) => tracing::warn!(error_code = ?error, "job login attempt recording failed"),
    }
}

async fn session_logout(
    State(state): State<AppState>,
    Extension(session): Extension<Option<AuthSession>>,
) -> Response {
    let ready = match state.jobs.ready() {
        Ok(ready) => ready,
        Err(error) => return error.into_response(),
    };
    if let Some(session) = session {
        let session_id = short_session_id(&session.token_hash);
        if let Err(error) = ready.store.delete_session(&session.token_hash) {
            return store_error_response(error).into_response();
        }
        let _ = ready.store.append_audit_event(
            &NewAuditEvent {
                event_type: "auth_logout",
                job_id: None,
                session_id: Some(&session_id),
                approval_id: None,
                request_digest: None,
                outcome_code: "succeeded",
                reason_code: None,
            },
            now_unix_ms(),
        );
    }
    let mut headers = HeaderMap::new();
    headers.insert(SET_COOKIE, session_cookie("", 0));
    (
        headers,
        Json(JobSessionStatusResponse {
            authenticated: false,
            expires_at_unix_ms: None,
            csrf_token: None,
        }),
    )
        .into_response()
}

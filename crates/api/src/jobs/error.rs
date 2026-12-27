//! Structured job API errors and sanitized reason/message helpers.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use moto_dev_center_core::bounded_message;
use serde::Serialize;

use super::store::StoreError;

#[derive(Debug, Clone, Serialize)]
struct JobErrorDetail {
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct JobErrorBody {
    error: JobErrorDetail,
}

/// Sanitized structured error with static messages only.
#[derive(Debug, Clone)]
pub(crate) struct JobError {
    pub(crate) status: StatusCode,
    pub(crate) code: &'static str,
    pub(crate) message: &'static str,
    pub(crate) field: Option<String>,
}

impl JobError {
    pub(crate) fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
            field: None,
        }
    }

    pub(crate) fn disabled() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "jobs_disabled",
            "Authenticated job access is disabled by default",
        )
    }

    pub(crate) fn unauthenticated() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "job_auth_unauthenticated",
            "Operator authentication is required",
        )
    }

    pub(crate) fn invalid_credential() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "job_auth_invalid",
            "Authentication failed",
        )
    }

    pub(crate) fn busy() -> Self {
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "job_auth_busy",
            "Authentication is temporarily unavailable",
        )
    }

    pub(crate) fn forbidden_origin() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "job_origin_rejected",
            "Exactly one canonical Origin header is required",
        )
    }

    pub(crate) fn forbidden_csrf() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "job_csrf_rejected",
            "Valid session-bound CSRF token is required",
        )
    }

    pub(crate) fn unsupported_content_type() -> Self {
        Self::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "job_content_type_rejected",
            "Mutations require application/json",
        )
    }

    pub(crate) fn storage_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "job_storage_unavailable",
            "Job storage is unavailable or failed validation",
        )
    }

    pub(crate) fn storage_incompatible() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "job_storage_schema_incompatible",
            "Job storage schema is newer than this release supports",
        )
    }

    pub(crate) fn with_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }
}

impl IntoResponse for JobError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(JobErrorBody {
                error: JobErrorDetail {
                    code: self.code.to_owned(),
                    message: self.message.to_owned(),
                    field: self.field,
                },
            }),
        )
            .into_response()
    }
}

/// Map store errors to static, sanitized API errors without echoing paths or SQL.
pub(crate) fn store_error_response(error: StoreError) -> JobError {
    match error {
        StoreError::SchemaIncompatible => JobError::storage_incompatible(),
        StoreError::UnsafeStorage(_) | StoreError::Database | StoreError::Busy => {
            JobError::storage_unavailable()
        }
    }
}

/// Normalize a raw value into a bounded, sanitized audit reason code.
///
/// Only an explicit allowlist of static reason codes is accepted; any other
/// value becomes a generic code so secrets, paths, SQL, and instructions can
/// never enter audit events or logs even if caller input is untrusted.
pub(crate) fn sanitized_reason(raw: &str, max_chars: usize) -> String {
    const ALLOWED: [&str; 24] = [
        "invalid_credential",
        "invalid_credential_lockout",
        "login_locked_out",
        "verification_saturated",
        "session_expired_or_credential_rotated",
        "job_expired",
        "approval_expired",
        "job_stale",
        "discovery_stale",
        "discovery_truncated",
        "project_missing",
        "base_commit_changed",
        "base_branch_changed",
        "digest_mismatch",
        "invalid_transition",
        "revision_conflict",
        "idempotency_conflict",
        "replay_rejected",
        "unauthorized",
        "step_up_invalid",
        "step_up_replayed",
        "validation_rejected",
        "not_found",
        "sanitized_reason",
    ];
    let chosen = ALLOWED
        .iter()
        .find(|code| *code == &raw)
        .copied()
        .unwrap_or("sanitized_reason");
    bounded_message(chosen).chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_reason_strips_secrets_paths_and_sql() {
        let raw = "SELECT * FROM '/home/moto/.ssh/id_ed25519' pass=supersecret\n;DROP TABLE jobs;";
        let cleaned = sanitized_reason(raw, 64);
        assert_eq!(cleaned, "sanitized_reason");
        assert!(!cleaned.contains('/'));
        assert!(!cleaned.contains('='));
        assert!(!cleaned.contains(';'));
        assert!(!cleaned.contains(' '));
        assert!(!cleaned.contains("supersecret"));
        assert!(cleaned.len() <= 64);
        assert_eq!(
            sanitized_reason("invalid_credential_lockout", 64),
            "invalid_credential_lockout"
        );
    }

    #[test]
    fn store_errors_never_echo_internal_messages() {
        let response = store_error_response(StoreError::UnsafeStorage(
            "symlink at /var/lib/moto-dev-center/jobs.sqlite3".to_owned(),
        ));
        assert_eq!(response.code, "job_storage_unavailable");
        assert_eq!(
            response.message,
            "Job storage is unavailable or failed validation"
        );
    }
}

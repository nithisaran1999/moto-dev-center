//! Shared domain contracts for authenticated web job intake and session state.
//!
//! Web job digests are server-side approval/replay bindings computed only from
//! stored web job fields and cached discovery metadata. They are distinct from
//! `moto-workspace-operator` native plan fingerprints, which are produced only
//! by the operator's CLI preview with live Git inspection.

use serde::{Deserialize, Serialize};

use crate::operations::sha256_hex;

/// Environment variable enabling the authenticated job feature.
pub const JOBS_ENABLED_ENV: &str = "MOTO_JOBS_ENABLED";
/// Environment variable selecting the API-owned job state directory.
pub const JOBS_STATE_DIR_ENV: &str = "MOTO_JOBS_STATE_DIR";
/// Environment variable selecting the single canonical trusted browser origin.
pub const JOBS_TRUSTED_ORIGIN_ENV: &str = "MOTO_JOBS_TRUSTED_ORIGIN";
/// Environment variable holding an operator-generated Argon2id PHC hash.
pub const JOBS_PASSPHRASE_HASH_ENV: &str = "MOTO_JOBS_PASSPHRASE_HASH";
/// Environment variable selecting the canonical sibling worktree root for advisory preview arguments.
pub const JOBS_WORKTREE_ROOT_ENV: &str = "MOTO_JOBS_WORKTREE_ROOT";
/// Environment variable configuring session idle TTL in seconds.
pub const JOBS_IDLE_TTL_SECS_ENV: &str = "MOTO_JOBS_IDLE_TTL_SECS";
/// Environment variable configuring session absolute TTL in seconds.
pub const JOBS_ABS_TTL_SECS_ENV: &str = "MOTO_JOBS_ABS_TTL_SECS";
/// Environment variable configuring approval expiry in seconds.
pub const JOBS_APPROVAL_TTL_SECS_ENV: &str = "MOTO_JOBS_APPROVAL_TTL_SECS";
/// Environment variable configuring job intake expiry in seconds.
pub const JOBS_INTAKE_TTL_SECS_ENV: &str = "MOTO_JOBS_INTAKE_TTL_SECS";
/// Environment variable configuring the failed-login lockout threshold.
pub const JOBS_MAX_FAILED_LOGINS_ENV: &str = "MOTO_JOBS_MAX_FAILED_LOGINS";
/// Environment variable configuring the failed-login lockout duration in seconds.
pub const JOBS_LOCKOUT_SECS_ENV: &str = "MOTO_JOBS_LOCKOUT_SECS";
/// Environment variable bounding concurrent Argon2id verifications.
pub const JOBS_ARGON2_MAX_CONCURRENCY_ENV: &str = "MOTO_JOBS_ARGON2_MAX_CONCURRENCY";
/// Environment variable bounding Argon2id memory in KiB.
pub const JOBS_ARGON2_MAX_MEMORY_KIB_ENV: &str = "MOTO_JOBS_ARGON2_MAX_MEMORY_KIB";
/// Environment variable bounding Argon2id verification time in milliseconds.
pub const JOBS_ARGON2_TIMEOUT_MS_ENV: &str = "MOTO_JOBS_ARGON2_TIMEOUT_MS";

/// `__Host-` prefixed session cookie name (HTTPS, path `/`, no Domain).
pub const JOB_AUTH_COOKIE_NAME: &str = "__Host-moto_job_session";
/// Header carrying the session-bound CSRF token on mutations.
pub const JOB_CSRF_HEADER: &str = "X-Moto-CSRF-Token";
/// Maximum login JSON body size in bytes.
pub const JOB_LOGIN_MAX_BODY_BYTES: usize = 8 * 1024;
/// Maximum credential string length in characters.
pub const JOB_CREDENTIAL_MAX_CHARS: usize = 512;
/// Minimum idempotency key length.
pub const JOB_IDEMPOTENCY_KEY_MIN_CHARS: usize = 16;
/// Maximum idempotency key length.
pub const JOB_IDEMPOTENCY_KEY_MAX_CHARS: usize = 128;

/// Random token byte length for session and CSRF tokens.
pub const JOB_TOKEN_BYTES: usize = 32;
/// Default session idle TTL in seconds.
pub const DEFAULT_JOB_IDLE_TTL_SECS: u64 = 900;
/// Maximum session idle TTL in seconds.
pub const MAX_JOB_IDLE_TTL_SECS: u64 = 3_600;
/// Default session absolute TTL in seconds.
pub const DEFAULT_JOB_ABS_TTL_SECS: u64 = 28_800;
/// Maximum session absolute TTL in seconds.
pub const MAX_JOB_ABS_TTL_SECS: u64 = 86_400;
/// Default approval expiry in seconds.
pub const DEFAULT_JOB_APPROVAL_TTL_SECS: u64 = 600;
/// Maximum approval expiry in seconds.
pub const MAX_JOB_APPROVAL_TTL_SECS: u64 = 1_800;
/// Default job intake expiry in seconds.
pub const DEFAULT_JOB_INTAKE_TTL_SECS: u64 = 1_800;
/// Maximum job intake expiry in seconds.
pub const MAX_JOB_INTAKE_TTL_SECS: u64 = 3_600;
/// Default failed-login threshold before lockout.
pub const DEFAULT_JOB_MAX_FAILED_LOGINS: u32 = 5;
/// Maximum failed-login threshold before lockout.
pub const MAX_JOB_MAX_FAILED_LOGINS: u32 = 20;
/// Default failed-login lockout in seconds.
pub const DEFAULT_JOB_LOCKOUT_SECS: u64 = 300;
/// Maximum failed-login lockout in seconds.
pub const MAX_JOB_LOCKOUT_SECS: u64 = 3_600;
/// Default maximum concurrent Argon2id verifications.
pub const DEFAULT_JOB_ARGON2_MAX_CONCURRENCY: usize = 2;
/// Maximum concurrent Argon2id verifications.
pub const MAX_JOB_ARGON2_MAX_CONCURRENCY: usize = 4;
/// Default Argon2id memory bound in KiB (64 MiB).
pub const DEFAULT_JOB_ARGON2_MAX_MEMORY_KIB: u32 = 65_536;
/// Minimum accepted Argon2id PHC memory cost in KiB (32 MiB).
pub const MIN_JOB_ARGON2_MEMORY_KIB: u32 = 32_768;
/// Maximum accepted Argon2id PHC memory cost in KiB (256 MiB).
pub const MAX_JOB_ARGON2_MEMORY_KIB: u32 = 262_144;
/// Default Argon2id verification timeout in milliseconds.
pub const DEFAULT_JOB_ARGON2_TIMEOUT_MS: u64 = 2_000;
/// Maximum Argon2id verification timeout in milliseconds.
pub const MAX_JOB_ARGON2_TIMEOUT_MS: u64 = 10_000;

/// Maximum summary length in Unicode scalar values.
pub const JOB_SUMMARY_MAX_CHARS: usize = 500;
/// Maximum bounded detail field length in Unicode scalar values.
pub const JOB_DETAIL_MAX_CHARS: usize = 2_000;
/// Maximum optional detail field length in Unicode scalar values.
pub const JOB_OPTIONAL_MAX_CHARS: usize = 1_000;
/// Maximum optional failing-check length in Unicode scalar values.
pub const JOB_CHECK_MAX_CHARS: usize = 256;
/// Maximum total job intake JSON body size in bytes.
pub const JOB_INTAKE_MAX_BODY_BYTES: usize = 8 * 1024;
/// Header carrying the bounded idempotency key on job mutations.
pub const JOB_IDEMPOTENCY_HEADER: &str = "Idempotency-Key";
/// Default one-time step-up nonce lifetime in seconds.
pub const JOB_STEP_UP_NONCE_TTL_SECS: u64 = 60;
/// Maximum step-up nonce lifetime in seconds.
pub const MAX_JOB_STEP_UP_NONCE_TTL_SECS: u64 = 300;
/// Default job list page size.
pub const JOB_DEFAULT_LIMIT: u32 = 50;
/// Maximum job list page size.
pub const JOB_MAX_LIMIT: u32 = 200;
/// Maximum accepted digest hex length.
pub const JOB_DIGEST_HEX_CHARS: usize = 64;

/// Supported web job types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobType {
    FixBug,
    Refactor,
}

impl JobType {
    pub const ALL: [Self; 2] = [Self::FixBug, Self::Refactor];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FixBug => "fix_bug",
            Self::Refactor => "refactor",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "fix_bug" => Some(Self::FixBug),
            "refactor" => Some(Self::Refactor),
            _ => None,
        }
    }
}

/// Explicit web job lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Draft,
    Reviewed,
    Approved,
    HandedOff,
    Rejected,
    Cancelled,
    Expired,
}

impl JobStatus {
    pub const ALL: [Self; 7] = [
        Self::Draft,
        Self::Reviewed,
        Self::Approved,
        Self::HandedOff,
        Self::Rejected,
        Self::Cancelled,
        Self::Expired,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Reviewed => "reviewed",
            Self::Approved => "approved",
            Self::HandedOff => "handed_off",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "reviewed" => Some(Self::Reviewed),
            "approved" => Some(Self::Approved),
            "handed_off" => Some(Self::HandedOff),
            "rejected" => Some(Self::Rejected),
            "cancelled" => Some(Self::Cancelled),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }

    /// Only legal forward state transitions; terminal states have none.
    #[must_use]
    pub fn allows_transition(self, target: Self) -> bool {
        matches!(
            (self, target),
            (
                Self::Draft,
                Self::Reviewed | Self::Cancelled | Self::Expired
            ) | (
                Self::Reviewed,
                Self::Approved | Self::Rejected | Self::Cancelled | Self::Expired
            ) | (
                Self::Approved,
                Self::HandedOff | Self::Cancelled | Self::Expired
            )
        )
    }

    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::HandedOff | Self::Rejected | Self::Cancelled | Self::Expired
        )
    }
}

/// Bounded structured instructions for a `fix_bug` job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixBugInstructions {
    pub summary: String,
    pub observed_behavior: String,
    pub expected_behavior: String,
    #[serde(default)]
    pub failing_check: Option<String>,
}

/// Bounded structured instructions for a `refactor` job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefactorInstructions {
    pub summary: String,
    pub scope: String,
    pub invariant_to_preserve: String,
    #[serde(default)]
    pub rationale: Option<String>,
}

/// Type-bound job instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "job_type", content = "instructions", deny_unknown_fields)]
pub enum JobInstructions {
    #[serde(rename = "fix_bug")]
    FixBug(FixBugInstructions),
    #[serde(rename = "refactor")]
    Refactor(RefactorInstructions),
}

/// Single-operator capabilities; approval and handoff require explicit reauthorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobCapability {
    Create,
    Review,
    Approve,
    HandoffPrepare,
}

impl JobCapability {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "job:create",
            Self::Review => "job:review",
            Self::Approve => "job:approve",
            Self::HandoffPrepare => "job:handoff:prepare",
        }
    }
}

/// Operator-reported structured handoff outcome (never API-verified execution).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffOutcomeCode {
    Succeeded,
    Rejected,
    Failed,
    PartialFailure,
}

impl HandoffOutcomeCode {
    pub const ALL: [Self; 4] = [
        Self::Succeeded,
        Self::Rejected,
        Self::Failed,
        Self::PartialFailure,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
            Self::PartialFailure => "partial_failure",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "succeeded" => Some(Self::Succeeded),
            "rejected" => Some(Self::Rejected),
            "failed" => Some(Self::Failed),
            "partial_failure" => Some(Self::PartialFailure),
            _ => None,
        }
    }
}

/// Explicit operator-reported handoff outcome body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffOutcomeRequest {
    pub expected_revision: i64,
    pub approval_token: String,
    pub outcome_code: HandoffOutcomeCode,
    #[serde(default)]
    pub native_fingerprint: Option<String>,
    #[serde(default)]
    pub recovery_guidance: Option<String>,
}

/// Side-effect-free read-only manual handoff bundle for `moto-workspace-operator`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffBundle {
    pub job_id: String,
    pub revision: i64,
    pub job_type: JobType,
    pub status: JobStatus,
    pub project_path: String,
    pub worktree_path: Option<String>,
    pub base_branch: String,
    pub base_commit: String,
    pub request_digest: String,
    pub approval_id: String,
    pub approval_expires_at_unix_ms: i64,
    pub advisory_preview_arguments: serde_json::Value,
    pub native_cli_fingerprint: Option<String>,
    pub native_fingerprint_required: bool,
    pub operator_binary: String,
    pub preview_command: String,
    pub confirm_command: String,
    pub operator_requirements: Vec<String>,
    pub credential_isolation_notice: String,
    pub execution_performed_by_api: bool,
    pub handoff_is_operator_reported: bool,
}

/// Request body for operator session login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobLoginRequest {
    pub credential: String,
}

/// Request body for creating a bounded web job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateJobRequest {
    pub expected_revision: i64,
    pub job_type: JobType,
    pub project_path: String,
    #[serde(default)]
    pub worktree_path: Option<String>,
    pub instructions: serde_json::Value,
}

/// Request body for explicit status transitions requiring revision checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobRevisionRequest {
    pub expected_revision: i64,
}

/// Request body for step-up reauthorization issuing a one-time nonce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobStepUpRequest {
    pub expected_revision: i64,
    pub expected_digest: String,
    pub credential: String,
}

/// Request body for explicit step-up-bound approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobApproveRequest {
    pub expected_revision: i64,
    pub expected_digest: String,
    pub step_up_nonce: String,
}

/// Step-up response carrying a single-use short-lived nonce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobStepUpResponse {
    pub step_up_nonce: String,
    pub expires_at_unix_ms: i64,
    pub request_digest: String,
}

/// Approval response carrying the single-use server-bound approval token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobApproveResponse {
    pub approval_id: String,
    pub approval_token: String,
    pub expires_at_unix_ms: i64,
    pub request_digest: String,
    pub job: JobView,
}

/// Sanitized stored job view; `preview_arguments` are explicitly non-authoritative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobView {
    pub id: String,
    pub revision: i64,
    pub status: JobStatus,
    pub job_type: JobType,
    pub project_path: String,
    pub worktree_path: Option<String>,
    pub base_branch: String,
    pub base_commit: String,
    pub instructions: serde_json::Value,
    pub request_digest: String,
    pub preview_arguments: serde_json::Value,
    pub created_at_unix_ms: i64,
    pub updated_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
    pub approved_at_unix_ms: Option<i64>,
    pub approval_expires_at_unix_ms: Option<i64>,
}

/// Paginated job list response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobListResponse {
    pub items: Vec<JobView>,
    pub total: u64,
    pub limit: u32,
    pub offset: u32,
}

/// Validate a bounded idempotency key value.
pub fn validate_idempotency_key(value: &str) -> Result<(), String> {
    if value.len() < JOB_IDEMPOTENCY_KEY_MIN_CHARS || value.len() > JOB_IDEMPOTENCY_KEY_MAX_CHARS {
        return Err("idempotency key length is outside bounds".to_owned());
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("idempotency key contains unsupported characters".to_owned());
    }
    Ok(())
}

/// Validate a lowercase SHA-256 digest string.
pub fn validate_digest_hex(value: &str) -> Result<(), String> {
    if value.len() != JOB_DIGEST_HEX_CHARS
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("digest must be a lowercase 64-character SHA-256 hex string".to_owned());
    }
    Ok(())
}

/// Truthful minimal session status response with no identity claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSessionStatusResponse {
    pub authenticated: bool,
    pub expires_at_unix_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub csrf_token: Option<String>,
}

/// Server-side canonical web job digest input (no native operator fingerprint).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebJobDigestInput<'a> {
    pub schema_version: u8,
    pub job_id: &'a str,
    pub job_type: &'a str,
    pub project_path: &'a str,
    pub worktree_path: Option<&'a str>,
    pub base_branch: &'a str,
    pub base_commit: &'a str,
    pub instructions: &'a serde_json::Value,
}

/// Compute the server-side web job digest from allowlisted canonical fields.
///
/// This is an approval/replay binding and MUST NOT be presented as a native
/// `moto-workspace-operator` plan fingerprint.
#[must_use]
pub fn web_job_digest(input: &WebJobDigestInput<'_>) -> String {
    let canonical = serde_json::to_vec(input).unwrap_or_default();
    sha256_hex(&canonical)
}

/// Validate a bounded instruction string for control characters and length.
pub fn validate_instruction_text(value: &str, field: &str, max_chars: usize) -> Result<(), String> {
    if value
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!("{field} contains unsupported control characters"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field} must be at most {max_chars} characters"));
    }
    Ok(())
}

/// Reject shell/argv syntax, absolute paths, and credential-like material in instructions.
pub fn validate_instruction_safety(value: &str, field: &str) -> Result<(), String> {
    for forbidden in ["&&", "||", ";", "|", "`", "$(", "${", "~/.ssh", "/srv/pi"] {
        if value.contains(forbidden) {
            return Err(format!(
                "{field} contains unsupported command or path syntax"
            ));
        }
    }
    if value.contains("-----BEGIN ") || value.to_ascii_lowercase().contains("token=") {
        return Err(format!(
            "{field} contains unsupported credential-like material"
        ));
    }
    for token in value.split_whitespace() {
        if token.starts_with('/')
            || token.starts_with("~/")
            || token.contains(":/")
            || token.contains("\\\\")
        {
            return Err(format!("{field} contains an absolute path"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn job_enums_use_expected_literals_and_transitions() {
        for job_type in JobType::ALL {
            assert_eq!(JobType::parse(job_type.as_str()), Some(job_type));
        }
        for status in JobStatus::ALL {
            assert_eq!(JobStatus::parse(status.as_str()), Some(status));
        }
        assert!(JobStatus::Draft.allows_transition(JobStatus::Reviewed));
        assert!(!JobStatus::Draft.allows_transition(JobStatus::Approved));
        assert!(!JobStatus::Draft.allows_transition(JobStatus::HandedOff));
        assert!(!JobStatus::Reviewed.allows_transition(JobStatus::HandedOff));
        assert!(JobStatus::Approved.allows_transition(JobStatus::HandedOff));
        assert!(JobStatus::HandedOff.is_terminal());
        assert!(!JobStatus::Approved.allows_transition(JobStatus::Approved));
    }

    #[test]
    fn web_job_digest_is_canonical_and_distinct_from_native_plan_fingerprint() {
        let instructions = json!({"summary": "Fix bad state"});
        let first = web_job_digest(&WebJobDigestInput {
            schema_version: 1,
            job_id: "abc",
            job_type: "fix_bug",
            project_path: "/home/moto/projects/moto-dev-center",
            worktree_path: None,
            base_branch: "main",
            base_commit: "0123456789abcdef0123456789abcdef01234567",
            instructions: &instructions,
        });
        let second = web_job_digest(&WebJobDigestInput {
            schema_version: 1,
            job_id: "abc",
            job_type: "fix_bug",
            project_path: "/home/moto/projects/moto-dev-center",
            worktree_path: None,
            base_branch: "main",
            base_commit: "0123456789abcdef0123456789abcdef01234567",
            instructions: &instructions,
        });
        assert_eq!(first, second);
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn idempotency_and_digest_validation_is_bounded() {
        assert!(validate_idempotency_key("key_1234567890abcdef").is_ok());
        assert!(validate_idempotency_key("short").is_err());
        assert!(validate_idempotency_key(&"a".repeat(JOB_IDEMPOTENCY_KEY_MAX_CHARS + 1)).is_err());
        assert!(validate_idempotency_key("bad key/with space").is_err());
        assert!(validate_digest_hex(&"a".repeat(64)).is_ok());
        assert!(validate_digest_hex("ABC").is_err());
    }

    #[test]
    fn instruction_validation_rejects_unsafe_text() {
        assert!(validate_instruction_text("ok\nline", "summary", 10).is_ok());
        assert!(validate_instruction_text("bad\u{0000}", "summary", 10).is_err());
        assert!(validate_instruction_text("too long", "summary", 3).is_err());
        assert!(validate_instruction_safety("run; rm -rf", "summary").is_err());
        assert!(validate_instruction_safety("/home/moto/project", "summary").is_err());
        assert!(validate_instruction_safety("normal description", "summary").is_ok());
    }
}

//! Bounded web job intake, explicit lifecycle transitions, authorization,
//! step-up approval binding, expiry/stale revalidation, and transactional
//! idempotency. No Git, shell, repository access, or execution exists here.

use std::collections::HashMap;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use moto_dev_center_core::{
    CreateJobRequest, DEFAULT_PROTECTED_BRANCHES, DiscoveredProject, FixBugInstructions,
    HandoffBundle, HandoffOutcomeRequest, JOB_DEFAULT_LIMIT, JOB_MAX_LIMIT,
    JOB_STEP_UP_NONCE_TTL_SECS, JobApproveRequest, JobApproveResponse, JobCapability,
    JobListResponse, JobRevisionRequest, JobStatus, JobStepUpRequest, JobStepUpResponse, JobType,
    JobView, ProjectDiscoverySnapshot, RefactorInstructions, SnapshotFreshness, WebJobDigestInput,
    branch_directory_name, normalize_reference, sha256_hex, validate_branch_name,
    validate_canonical_path, validate_commit_id, validate_digest_hex, validate_idempotency_key,
    validate_instruction_safety, validate_instruction_text, web_job_digest,
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::auth::{random_token, verify_passphrase};
use super::error::{JobError, sanitized_reason, store_error_response};
use super::store::{
    JobRecord, MutationError, MutationOutcome, NewAuditEvent, StoreError, insert_audit_event,
    now_unix_ms, select_job,
};
use super::{AuthSession, ReadyContext, short_session_id};
use crate::AppState as ApiAppState;

fn ready(state: &ApiAppState) -> Result<ReadyContext, JobError> {
    state.jobs.ready()
}

fn authorize(
    session: &Option<AuthSession>,
    capability: JobCapability,
) -> Result<&AuthSession, JobError> {
    let Some(session) = session else {
        return Err(JobError::unauthenticated());
    };
    // Single fixed operator principal. `job:approve` additionally requires a
    // fresh Argon2id step-up nonce; this is explicit reauthorization of the
    // same human, not independent two-person approval.
    match capability {
        JobCapability::Create
        | JobCapability::Review
        | JobCapability::Approve
        | JobCapability::HandoffPrepare => Ok(session),
    }
}

fn deny(
    context: &ReadyContext,
    event_type: &str,
    reason: &str,
    job_id: Option<&str>,
    session_id: Option<&str>,
    request_digest: Option<&str>,
    now: i64,
) {
    let reason_code = sanitized_reason(reason, 48);
    let _ = context.store.append_audit_event(
        &NewAuditEvent {
            event_type,
            job_id,
            session_id,
            approval_id: None,
            request_digest,
            outcome_code: "rejected",
            reason_code: Some(&reason_code),
        },
        now,
    );
}

fn mutation_error_response(
    context: &ReadyContext,
    error: MutationError,
    job_id: &str,
    session_id: &str,
    digest: &str,
) -> JobError {
    let now = now_unix_ms();
    match error {
        MutationError::IdempotencyConflict => {
            deny(
                context,
                "access_denied",
                "idempotency_conflict",
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            JobError::new(
                StatusCode::CONFLICT,
                "job_idempotency_conflict",
                "Idempotency key was already used with different content",
            )
        }
        MutationError::RevisionConflict(_) => {
            deny(
                context,
                "access_denied",
                "revision_conflict",
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            JobError::new(
                StatusCode::CONFLICT,
                "job_revision_conflict",
                "Job revision changed; retry with the current revision",
            )
        }
        MutationError::StateConflict => {
            deny(
                context,
                "access_denied",
                "invalid_transition",
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            JobError::new(
                StatusCode::CONFLICT,
                "job_state_conflict",
                "Requested job transition is not allowed",
            )
        }
        MutationError::Stale(reason) => {
            let event_type = if reason == "job_expired" {
                "job_expired"
            } else {
                "access_denied"
            };
            deny(
                context,
                event_type,
                reason,
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            let (code, message) = match reason {
                "job_expired" => ("job_expired", "Job intake expired; create a new job"),
                "approval_expired" => (
                    "approval_expired",
                    "Approval expired; renewed review and approval are required",
                ),
                _ => (
                    "job_stale",
                    "Job or discovery evidence changed; renewed review and approval are required",
                ),
            };
            JobError::new(StatusCode::CONFLICT, code, message)
        }
        MutationError::Replay => {
            deny(
                context,
                "access_denied",
                "replay_rejected",
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            JobError::new(
                StatusCode::CONFLICT,
                "job_replay_rejected",
                "One-time step-up nonce or approval was already consumed or expired",
            )
        }
        MutationError::ReplayUnauthorized => {
            deny(
                context,
                "access_denied",
                "replay_unauthorized",
                Some(job_id),
                Some(session_id),
                Some(digest),
                now,
            );
            JobError::new(
                StatusCode::FORBIDDEN,
                "job_replay_unauthorized",
                "Idempotent replay requires the original session and active authorization",
            )
        }
        MutationError::NotFound => {
            JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found")
        }
        MutationError::Store(error) => store_error_response(error),
    }
}

fn idempotency_hash(headers: &HeaderMap) -> Result<String, JobError> {
    let values: Vec<_> = headers
        .get_all(moto_dev_center_core::JOB_IDEMPOTENCY_HEADER)
        .iter()
        .collect();
    if values.len() != 1 {
        return Err(JobError::new(
            StatusCode::BAD_REQUEST,
            "job_idempotency_required",
            "Exactly one valid Idempotency-Key header is required",
        ));
    }
    let key = values[0].to_str().map_err(|_| {
        JobError::new(
            StatusCode::BAD_REQUEST,
            "job_idempotency_required",
            "Exactly one valid Idempotency-Key header is required",
        )
    })?;
    validate_idempotency_key(key).map_err(|_| {
        JobError::new(
            StatusCode::BAD_REQUEST,
            "job_idempotency_required",
            "Exactly one valid Idempotency-Key header is required",
        )
    })?;
    Ok(sha256_hex(key.as_bytes()))
}

fn validation_error(field: &str, message: &'static str) -> JobError {
    JobError::new(StatusCode::BAD_REQUEST, "job_validation_error", message)
        .with_field(field.to_owned())
}

/// Strictly validate bounded, type-specific instructions and return canonical JSON.
fn validate_canonical_instructions(
    job_type: JobType,
    instructions: &Value,
) -> Result<Value, JobError> {
    fn check_text(field: &str, value: &str, max_chars: usize) -> Result<(), JobError> {
        validate_instruction_text(value, field, max_chars)
            .map_err(|_| validation_error(field, "Instruction field is invalid"))?;
        validate_instruction_safety(value, field)
            .map_err(|_| validation_error(field, "Instruction field is invalid"))?;
        Ok(())
    }
    let canonical = match job_type {
        JobType::FixBug => {
            let parsed: FixBugInstructions = serde_json::from_value(instructions.clone())
                .map_err(|_| validation_error("instructions", "Invalid fix_bug instructions"))?;
            check_text("summary", &parsed.summary, 500)?;
            check_text("observed_behavior", &parsed.observed_behavior, 2000)?;
            check_text("expected_behavior", &parsed.expected_behavior, 2000)?;
            if let Some(check) = &parsed.failing_check {
                check_text("failing_check", check, 256)?;
                if check.trim().is_empty() {
                    return Err(validation_error(
                        "failing_check",
                        "Invalid fix_bug instructions",
                    ));
                }
            }
            serde_json::to_value(parsed)
                .map_err(|_| validation_error("instructions", "Invalid fix_bug instructions"))?
        }
        JobType::Refactor => {
            let parsed: RefactorInstructions = serde_json::from_value(instructions.clone())
                .map_err(|_| validation_error("instructions", "Invalid refactor instructions"))?;
            check_text("summary", &parsed.summary, 500)?;
            check_text("scope", &parsed.scope, 2000)?;
            check_text("invariant_to_preserve", &parsed.invariant_to_preserve, 2000)?;
            if let Some(rationale) = &parsed.rationale {
                check_text("rationale", rationale, 1000)?;
                if rationale.trim().is_empty() {
                    return Err(validation_error(
                        "rationale",
                        "Invalid refactor instructions",
                    ));
                }
            }
            serde_json::to_value(parsed)
                .map_err(|_| validation_error("instructions", "Invalid refactor instructions"))?
        }
    };
    Ok(canonical)
}

/// Require a fresh, connected, non-truncated project discovery snapshot.
async fn fresh_discovery(
    state: &ApiAppState,
    now: i64,
    context: &ReadyContext,
) -> Result<ProjectDiscoverySnapshot, JobError> {
    let response = state.projects.status().await;
    if response.freshness != SnapshotFreshness::Fresh {
        deny(
            context,
            "access_denied",
            "discovery_stale",
            None,
            None,
            None,
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Project discovery snapshot is stale or unavailable",
        ));
    }
    let Some(snapshot) = response.snapshot else {
        deny(
            context,
            "access_denied",
            "discovery_stale",
            None,
            None,
            None,
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Project discovery snapshot is unavailable",
        ));
    };
    if snapshot.truncated {
        deny(
            context,
            "access_denied",
            "discovery_truncated",
            None,
            None,
            None,
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Project discovery snapshot is truncated",
        ));
    }
    Ok(snapshot)
}

fn select_project<'a>(
    snapshot: &'a ProjectDiscoverySnapshot,
    project_path: &str,
    worktree_path: Option<&str>,
) -> Result<&'a DiscoveredProject, JobError> {
    if validate_canonical_path(project_path).is_err() {
        return Err(validation_error("project_path", "Invalid project path"));
    }
    let Some(project) = snapshot.projects.iter().find(|p| p.path == project_path) else {
        return Err(validation_error("project_path", "Unknown project"));
    };
    if project.detached_head || project.branch.as_deref().is_none_or(str::is_empty) {
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Selected project has no resolved base branch",
        ));
    }
    if validate_commit_id(&project.head_commit).is_err() {
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Selected project has no valid pinned base commit",
        ));
    }
    if let Some(worktree) = worktree_path {
        if validate_canonical_path(worktree).is_err() {
            return Err(validation_error("worktree_path", "Invalid worktree path"));
        }
        if !project
            .worktrees
            .iter()
            .any(|entry| entry.path == worktree && !entry.detached_head)
        {
            return Err(validation_error(
                "worktree_path",
                "Unknown or detached worktree",
            ));
        }
    }
    Ok(project)
}

/// Build explicitly non-authoritative advisory preview arguments from cached data only.
fn advisory_preview_arguments(
    config: &ReadyContext,
    job_id: &str,
    job_type: JobType,
    project: &DiscoveredProject,
) -> Result<Value, JobError> {
    let short = sha256_hex(job_id.as_bytes());
    let new_branch = format!("job/{}/{}", job_type.as_str(), &short[..12]);
    validate_branch_name(&new_branch).map_err(|_| {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Advisory branch generation failed",
        )
    })?;
    let candidate_worktree_path = format!(
        "{}/{}",
        config.config.worktree_root,
        branch_directory_name(&new_branch)
    );
    validate_canonical_path(&candidate_worktree_path).map_err(|_| {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Advisory path generation failed",
        )
    })?;
    let mut protected: Vec<String> = DEFAULT_PROTECTED_BRANCHES
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    protected.sort();
    Ok(json!({
        "authoritative": false,
        "source": "cached_discovery_advisory_only",
        "native_cli_fingerprint": null,
        "candidate_project_path": project.path,
        "candidate_worktree_root": config.config.worktree_root,
        "candidate_base_branch": project.branch,
        "candidate_base_commit": project.head_commit,
        "candidate_new_branch": new_branch,
        "candidate_worktree_path": candidate_worktree_path,
        "protected_branches": protected,
        "note": "Run moto-workspace-operator preview as the non-root owner; the CLI preview fingerprint is authoritative, not this advisory data."
    }))
}

fn canonical_digest(
    job_id: &str,
    job_type: &str,
    project_path: &str,
    worktree_path: Option<&str>,
    base_branch: &str,
    base_commit: &str,
    instructions: &Value,
) -> String {
    web_job_digest(&WebJobDigestInput {
        schema_version: 1,
        job_id,
        job_type,
        project_path,
        worktree_path,
        base_branch,
        base_commit,
        instructions,
    })
}

fn record_digest(record: &JobRecord) -> Result<String, JobError> {
    let instructions: Value =
        serde_json::from_str(&record.instructions_json).unwrap_or(Value::Null);
    Ok(canonical_digest(
        &record.id,
        &record.job_type,
        &record.project_path,
        record.worktree_path.as_deref(),
        &record.base_branch,
        &record.base_commit,
        &instructions,
    ))
}

fn job_view(record: &JobRecord, now: i64) -> Result<JobView, JobError> {
    let status = JobStatus::parse(&record.status).ok_or_else(|| {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Stored job status is invalid",
        )
    })?;
    let intake_expired = !status.is_terminal() && now >= record.expires_at_unix_ms;
    let approval_expired = status == JobStatus::Approved
        && record
            .approval_expires_at_unix_ms
            .is_some_and(|expires| now >= expires);
    let effective_status = if intake_expired || approval_expired {
        JobStatus::Expired
    } else {
        status
    };
    let job_type = JobType::parse(&record.job_type).ok_or_else(|| {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Stored job type is invalid",
        )
    })?;
    let instructions: Value =
        serde_json::from_str(&record.instructions_json).unwrap_or(Value::Null);
    let preview_arguments: Value =
        serde_json::from_str(&record.preview_arguments_json).unwrap_or(Value::Null);
    Ok(JobView {
        id: record.id.clone(),
        revision: record.revision,
        status: effective_status,
        job_type,
        project_path: record.project_path.clone(),
        worktree_path: record.worktree_path.clone(),
        base_branch: record.base_branch.clone(),
        base_commit: record.base_commit.clone(),
        instructions,
        request_digest: record.request_digest.clone(),
        preview_arguments,
        created_at_unix_ms: record.created_at_unix_ms,
        updated_at_unix_ms: record.updated_at_unix_ms,
        expires_at_unix_ms: record.expires_at_unix_ms,
        approved_at_unix_ms: record.approved_at_unix_ms,
        approval_expires_at_unix_ms: record.approval_expires_at_unix_ms,
    })
}

fn parse_job_query(params: &HashMap<String, String>) -> Result<(u32, u32), JobError> {
    for key in params.keys() {
        if key != "limit" && key != "offset" {
            return Err(validation_error(key, "Unknown query parameter"));
        }
    }
    let limit = match params.get("limit") {
        None => JOB_DEFAULT_LIMIT,
        Some(raw) => {
            let parsed: u32 = raw
                .parse()
                .map_err(|_| validation_error("limit", "Invalid limit"))?;
            if parsed == 0 || parsed > JOB_MAX_LIMIT {
                return Err(validation_error("limit", "Invalid limit"));
            }
            parsed
        }
    };
    let offset = match params.get("offset") {
        None => 0,
        Some(raw) => {
            let parsed: u32 = raw
                .parse()
                .map_err(|_| validation_error("offset", "Invalid offset"))?;
            if parsed > 1_000_000 {
                return Err(validation_error("offset", "Invalid offset"));
            }
            parsed
        }
    };
    Ok((limit, offset))
}

fn check_expiry(record: &JobRecord, now: i64, context: &ReadyContext) -> Result<(), JobError> {
    let status = JobStatus::parse(&record.status).unwrap_or(JobStatus::Expired);
    if !status.is_terminal() && now >= record.expires_at_unix_ms {
        deny(
            context,
            "job_expired",
            "job_expired",
            Some(&record.id),
            None,
            Some(&record.request_digest),
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_expired",
            "Job intake expired; create a new job",
        ));
    }
    if status == JobStatus::Approved
        && record
            .approval_expires_at_unix_ms
            .is_some_and(|expires| now >= expires)
    {
        deny(
            context,
            "access_denied",
            "approval_expired",
            Some(&record.id),
            None,
            Some(&record.request_digest),
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "approval_expired",
            "Approval expired; renewed review and approval are required",
        ));
    }
    Ok(())
}

async fn revalidate_evidence(
    state: &ApiAppState,
    context: &ReadyContext,
    record: &JobRecord,
    expected_digest: Option<&str>,
    now: i64,
) -> Result<(), JobError> {
    check_expiry(record, now, context)?;
    let snapshot = fresh_discovery(state, now, context).await?;
    let project = select_project(
        &snapshot,
        &record.project_path,
        record.worktree_path.as_deref(),
    )
    .map_err(|_| {
        deny(
            context,
            "access_denied",
            "project_missing",
            Some(&record.id),
            None,
            Some(&record.request_digest),
            now,
        );
        JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Pinned project or worktree is no longer verifiable in discovery",
        )
    })?;
    let reason = if project.branch.as_deref() != Some(record.base_branch.as_str()) {
        Some("base_branch_changed")
    } else if project.head_commit != record.base_commit {
        Some("base_commit_changed")
    } else {
        None
    };
    if let Some(reason) = reason {
        deny(
            context,
            "access_denied",
            reason,
            Some(&record.id),
            None,
            Some(&record.request_digest),
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Underlying discovery evidence changed; renewed review and approval are required",
        ));
    }
    let computed = record_digest(record)?;
    if computed != record.request_digest
        || expected_digest.is_some_and(|expected| expected != computed)
    {
        deny(
            context,
            "access_denied",
            "digest_mismatch",
            Some(&record.id),
            None,
            Some(&record.request_digest),
            now,
        );
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_stale",
            "Canonical web job digest does not match the reviewed request",
        ));
    }
    Ok(())
}

/// Full request fingerprint for idempotency conflict detection, distinct from
/// the canonical web job digest used for approval and audit bindings.
fn mutation_fingerprint(
    action: &str,
    job_digest: &str,
    expected_revision: i64,
    extra: &str,
) -> String {
    sha256_hex(format!("{action}|{job_digest}|{expected_revision}|{extra}").as_bytes())
}

fn basic_replay_check(
    connection: &rusqlite::Connection,
    now: i64,
    record: &super::store::IdempotencyRecord,
) -> Result<(), MutationError> {
    let job = select_job(connection, &record.job_id)
        .map_err(MutationError::Store)?
        .ok_or(MutationError::NotFound)?;
    if !JobStatus::parse(&job.status)
        .unwrap_or(JobStatus::Expired)
        .is_terminal()
        && now >= job.expires_at_unix_ms
    {
        return Err(MutationError::Stale("job_expired"));
    }
    if job.status == "approved"
        && job
            .approval_expires_at_unix_ms
            .is_some_and(|expires| now >= expires)
    {
        return Err(MutationError::Stale("approval_expired"));
    }
    Ok(())
}

fn approve_replay_check(
    connection: &rusqlite::Connection,
    now: i64,
    record: &super::store::IdempotencyRecord,
) -> Result<(), MutationError> {
    basic_replay_check(connection, now, record)?;
    let approval: Option<(i64, String, Option<String>)> = connection
        .query_row(
            "SELECT expires_at_unix_ms, session_hash, consumed_at_unix_ms
             FROM job_approvals WHERE job_id = ?1",
            params![record.job_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
    let Some((expires_at, session_hash, consumed_at)) = approval else {
        return Err(MutationError::ReplayUnauthorized);
    };
    if session_hash != record.session_hash {
        return Err(MutationError::ReplayUnauthorized);
    }
    if now >= expires_at {
        return Err(MutationError::Stale("approval_expired"));
    }
    if consumed_at.is_some() {
        return Err(MutationError::Replay);
    }
    Ok(())
}

fn step_up_replay_check(
    connection: &rusqlite::Connection,
    now: i64,
    record: &super::store::IdempotencyRecord,
) -> Result<(), MutationError> {
    basic_replay_check(connection, now, record)?;
    let job = select_job(connection, &record.job_id)
        .map_err(MutationError::Store)?
        .ok_or(MutationError::NotFound)?;
    let nonce: Option<(i64, String, Option<i64>)> = connection
        .query_row(
            "SELECT expires_at_unix_ms, session_hash, consumed_at_unix_ms
             FROM job_nonces WHERE job_id = ?1 AND request_digest = ?2
             ORDER BY created_at_unix_ms DESC LIMIT 1",
            params![record.job_id, job.request_digest],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
    let Some((expires_at, session_hash, consumed_at)) = nonce else {
        return Err(MutationError::ReplayUnauthorized);
    };
    if session_hash != record.session_hash {
        return Err(MutationError::ReplayUnauthorized);
    }
    if consumed_at.is_some() || now >= expires_at {
        return Err(MutationError::Replay);
    }
    Ok(())
}

fn mutation_response(
    context: &ReadyContext,
    outcome: Result<MutationOutcome, MutationError>,
    job_id: &str,
    session_id: &str,
    digest: &str,
) -> Result<(StatusCode, Json<Value>), JobError> {
    match outcome {
        Ok(MutationOutcome::Applied { status, body })
        | Ok(MutationOutcome::IdempotentReplay { status, body }) => Ok((
            StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
            Json(body),
        )),
        Err(error) => Err(mutation_error_response(
            context, error, job_id, session_id, digest,
        )),
    }
}

pub(crate) async fn list_jobs(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<JobListResponse>, JobError> {
    let context = ready(&state)?;
    authorize(&session, JobCapability::Create)?;
    let (limit, offset) = parse_job_query(&params)?;
    let (records, total) = context
        .store
        .list_jobs(limit, offset)
        .map_err(store_error_response)?;
    let now = now_unix_ms();
    let items: Vec<JobView> = records
        .iter()
        .map(|record| job_view(record, now))
        .collect::<Result<_, _>>()?;
    Ok(Json(JobListResponse {
        items,
        total,
        limit,
        offset,
    }))
}

pub(crate) async fn get_job(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
) -> Result<Json<JobView>, JobError> {
    let context = ready(&state)?;
    authorize(&session, JobCapability::Create)?;
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    Ok(Json(job_view(&record, now_unix_ms())?))
}

pub(crate) async fn create_job(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    headers: HeaderMap,
    body: Result<Json<CreateJobRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::Create)?;
    let key_hash = idempotency_hash(&headers)?;
    let body = body
        .map_err(|_| validation_error("body", "Invalid job request"))?
        .0;
    if body.expected_revision != 0 {
        return Err(validation_error(
            "expected_revision",
            "Invalid expected revision",
        ));
    }
    if body.project_path.chars().count() > moto_dev_center_core::MAX_PATH_CHARS
        || body
            .worktree_path
            .as_deref()
            .is_some_and(|p| p.chars().count() > moto_dev_center_core::MAX_PATH_CHARS)
    {
        return Err(validation_error("project_path", "Invalid path"));
    }
    let worktree_path = normalize_reference(body.worktree_path.as_deref(), "worktree_path")
        .map_err(|_| validation_error("worktree_path", "Invalid worktree path"))?;
    let canonical_instructions =
        validate_canonical_instructions(body.job_type, &body.instructions)?;
    let now = now_unix_ms();
    let snapshot = fresh_discovery(&state, now, &context).await?;
    let project = select_project(&snapshot, &body.project_path, worktree_path.as_deref())?;
    let job_id = sha256_hex(format!("moto-job:{key_hash}").as_bytes());
    let job_id = job_id[..32].to_owned();
    let advisory = advisory_preview_arguments(&context, &job_id, body.job_type, project)?;
    let base_branch = project.branch.clone().expect("validated branch");
    let digest = canonical_digest(
        &job_id,
        body.job_type.as_str(),
        &body.project_path,
        worktree_path.as_deref(),
        &base_branch,
        &project.head_commit,
        &canonical_instructions,
    );
    let instructions_json = serde_json::to_string(&canonical_instructions)
        .map_err(|_| validation_error("instructions", "Invalid instructions"))?;
    let advisory_json = serde_json::to_string(&advisory).map_err(|_| {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Advisory generation failed",
        )
    })?;
    let expires_at_unix_ms = now.saturating_add(context.config.intake_ttl_ms);
    let session_id = short_session_id(&session.token_hash);
    let idem_digest = mutation_fingerprint("create", &digest, 0, &instructions_json);
    let outcome = context.store.execute_mutation(
        &key_hash,
        &job_id,
        "create",
        &idem_digest,
        &session.token_hash,
        now,
        basic_replay_check,
        |connection, tx_now| {
            connection
                .execute(
                    "INSERT INTO jobs (
                        id, revision, status, job_type, project_path, worktree_path,
                        base_branch, base_commit, instructions_json, request_digest,
                        preview_arguments_json, created_at_unix_ms, updated_at_unix_ms,
                        expires_at_unix_ms, approved_at_unix_ms, approval_expires_at_unix_ms,
                        handoff_outcome_code, handoff_native_fingerprint, handoff_recovery_guidance
                     ) VALUES (?1,1,'draft',?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,?11,NULL,NULL,NULL,NULL,NULL)",
                    params![
                        job_id,
                        body.job_type.as_str(),
                        body.project_path,
                        worktree_path,
                        base_branch,
                        project.head_commit,
                        instructions_json,
                        digest,
                        advisory_json,
                        tx_now,
                        expires_at_unix_ms,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            let record = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            insert_audit_event(
                connection,
                &NewAuditEvent {
                    event_type: "job_created",
                    job_id: Some(&job_id),
                    session_id: Some(&session_id),
                    approval_id: None,
                    request_digest: Some(&digest),
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                tx_now,
            )
            .map_err(MutationError::Store)?;
            let view = job_view(&record, tx_now).map_err(|_| MutationError::StateConflict)?;
            Ok((
                201,
                json!({ "job": view.clone() }),
                json!({ "job": view }),
            ))
        },
    );
    mutation_response(&context, outcome, &job_id, &session_id, &digest)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn transition_job(
    state: State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobRevisionRequest>, JsonRejection>,
    action: &'static str,
    target: JobStatus,
    allowed_sources: &'static [JobStatus],
    audit_event_type: &'static str,
) -> Result<(StatusCode, Json<Value>), JobError> {
    let State(state) = state;
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::Review)?;
    let key_hash = idempotency_hash(&headers)?;
    let body = body
        .map_err(|_| validation_error("body", "Invalid job request"))?
        .0;
    if body.expected_revision < 1 {
        return Err(validation_error(
            "expected_revision",
            "Invalid expected revision",
        ));
    }
    let now = now_unix_ms();
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    revalidate_evidence(&state, &context, &record, None, now).await?;
    let digest = record.request_digest.clone();
    let session_id = short_session_id(&session.token_hash);
    let idem_digest = mutation_fingerprint(action, &digest, body.expected_revision, "");
    let outcome = context.store.execute_mutation(
        &key_hash,
        &job_id,
        action,
        &idem_digest,
        &session.token_hash,
        now,
        basic_replay_check,
        |connection, tx_now| {
            let current = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            let current_status = JobStatus::parse(&current.status).unwrap_or(JobStatus::Expired);
            if !current_status.is_terminal() && tx_now >= current.expires_at_unix_ms {
                return Err(MutationError::Stale("job_expired"));
            }
            if current_status == JobStatus::Approved
                && current
                    .approval_expires_at_unix_ms
                    .is_some_and(|expires| tx_now >= expires)
            {
                return Err(MutationError::Stale("approval_expired"));
            }
            if current.revision != body.expected_revision {
                return Err(MutationError::RevisionConflict(current.revision));
            }
            let current_status = JobStatus::parse(&current.status).unwrap_or(JobStatus::Expired);
            if !allowed_sources.contains(&current_status)
                || !current_status.allows_transition(target)
            {
                return Err(MutationError::StateConflict);
            }
            let updated = connection
                .execute(
                    "UPDATE jobs SET status = ?1, revision = revision + 1, updated_at_unix_ms = ?2
                     WHERE id = ?3 AND revision = ?4",
                    params![target.as_str(), tx_now, job_id, body.expected_revision],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            if updated != 1 {
                return Err(MutationError::RevisionConflict(body.expected_revision));
            }
            insert_audit_event(
                connection,
                &NewAuditEvent {
                    event_type: audit_event_type,
                    job_id: Some(&job_id),
                    session_id: Some(&session_id),
                    approval_id: None,
                    request_digest: Some(&digest),
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                tx_now,
            )
            .map_err(MutationError::Store)?;
            let stored = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            let view = job_view(&stored, tx_now).map_err(|_| MutationError::StateConflict)?;
            Ok((200, json!({ "job": view.clone() }), json!({ "job": view })))
        },
    );
    mutation_response(&context, outcome, &job_id, &session_id, &digest)
}

pub(crate) async fn review_job(
    state: State<ApiAppState>,
    session: Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobRevisionRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    transition_job(
        state,
        session,
        Path(job_id),
        headers,
        body,
        "review",
        JobStatus::Reviewed,
        &[JobStatus::Draft],
        "job_reviewed",
    )
    .await
}

pub(crate) async fn reject_job(
    state: State<ApiAppState>,
    session: Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobRevisionRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    transition_job(
        state,
        session,
        Path(job_id),
        headers,
        body,
        "reject",
        JobStatus::Rejected,
        &[JobStatus::Reviewed],
        "job_rejected",
    )
    .await
}

pub(crate) async fn cancel_job(
    state: State<ApiAppState>,
    session: Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobRevisionRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    transition_job(
        state,
        session,
        Path(job_id),
        headers,
        body,
        "cancel",
        JobStatus::Cancelled,
        &[JobStatus::Draft, JobStatus::Reviewed, JobStatus::Approved],
        "job_cancelled",
    )
    .await
}

pub(crate) async fn step_up_job(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobStepUpRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::Approve)?;
    let key_hash = idempotency_hash(&headers)?;
    let body = body
        .map_err(|_| validation_error("body", "Invalid step-up request"))?
        .0;
    if body.expected_revision < 1
        || validate_digest_hex(&body.expected_digest).is_err()
        || body.credential.is_empty()
        || body.credential.chars().count() > moto_dev_center_core::JOB_CREDENTIAL_MAX_CHARS
        || body.credential.chars().any(char::is_control)
    {
        return Err(validation_error("body", "Invalid step-up request"));
    }
    let now = now_unix_ms();
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    revalidate_evidence(&state, &context, &record, Some(&body.expected_digest), now).await?;
    let verified = verify_passphrase(
        &context.config.phc,
        &body.credential,
        context.config.argon2_timeout,
        &context.config.argon2_semaphore,
    )
    .await;
    match verified {
        Ok(true) => {}
        Ok(false) => {
            deny(
                &context,
                "auth_failed",
                "step_up_invalid",
                Some(&job_id),
                Some(&short_session_id(&session.token_hash)),
                Some(&record.request_digest),
                now,
            );
            return Err(JobError::new(
                StatusCode::FORBIDDEN,
                "job_step_up_invalid",
                "Step-up credential verification failed",
            ));
        }
        Err(_) => return Err(JobError::busy()),
    }
    let nonce = sha256_hex(random_token().map_err(|_| JobError::busy())?.as_bytes());
    let nonce_hash = sha256_hex(nonce.as_bytes());
    let nonce_expires_at = now.saturating_add((JOB_STEP_UP_NONCE_TTL_SECS * 1000) as i64);
    let session_id = short_session_id(&session.token_hash);
    let digest = record.request_digest.clone();
    let idem_digest = mutation_fingerprint(
        "step_up",
        &digest,
        body.expected_revision,
        &body.expected_digest,
    );
    let outcome = context.store.execute_mutation(
        &key_hash,
        &job_id,
        "step_up",
        &idem_digest,
        &session.token_hash,
        now,
        step_up_replay_check,
        |connection, tx_now| {
            let stored = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            if stored.revision != body.expected_revision || stored.request_digest != digest {
                return Err(MutationError::RevisionConflict(stored.revision));
            }
            if JobStatus::parse(&stored.status) != Some(JobStatus::Reviewed) {
                return Err(MutationError::StateConflict);
            }
            connection
                .execute(
                    "INSERT INTO job_nonces (
                        nonce_hash, session_hash, job_id, job_revision, request_digest,
                        created_at_unix_ms, expires_at_unix_ms, consumed_at_unix_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL)",
                    params![
                        nonce_hash,
                        session.token_hash,
                        job_id,
                        body.expected_revision,
                        digest,
                        tx_now,
                        nonce_expires_at,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            insert_audit_event(
                connection,
                &NewAuditEvent {
                    event_type: "job_step_up",
                    job_id: Some(&job_id),
                    session_id: Some(&session_id),
                    approval_id: None,
                    request_digest: Some(&digest),
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                tx_now,
            )
            .map_err(MutationError::Store)?;
            let response = JobStepUpResponse {
                step_up_nonce: nonce.clone(),
                expires_at_unix_ms: nonce_expires_at,
                request_digest: digest.clone(),
            };
            let live = serde_json::to_value(response).unwrap_or_default();
            let replay = json!({
                "expires_at_unix_ms": nonce_expires_at,
                "request_digest": digest,
                "consumed": true
            });
            Ok((200, live, replay))
        },
    );
    mutation_response(&context, outcome, &job_id, &session_id, &digest)
}

pub(crate) async fn approve_job(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<JobApproveRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::Approve)?;
    let key_hash = idempotency_hash(&headers)?;
    let body = body
        .map_err(|_| validation_error("body", "Invalid approval request"))?
        .0;
    if body.expected_revision < 1
        || validate_digest_hex(&body.expected_digest).is_err()
        || validate_digest_hex(&body.step_up_nonce).is_err()
    {
        return Err(validation_error("body", "Invalid approval request"));
    }
    let now = now_unix_ms();
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    revalidate_evidence(&state, &context, &record, Some(&body.expected_digest), now).await?;
    let approval_id = random_token().map_err(|_| JobError::busy())?;
    let approval_token = random_token().map_err(|_| JobError::busy())?;
    let approval_expires_at = now.saturating_add(context.config.approval_ttl_ms);
    let digest = record.request_digest.clone();
    let session_id = short_session_id(&session.token_hash);
    let idem_digest = mutation_fingerprint(
        "approve",
        &digest,
        body.expected_revision,
        &body.step_up_nonce,
    );
    let outcome = context.store.execute_mutation(
        &key_hash,
        &job_id,
        "approve",
        &idem_digest,
        &session.token_hash,
        now,
        approve_replay_check,
        |connection, tx_now| {
            let current = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            if !current.status.eq("approved") && tx_now >= current.expires_at_unix_ms {
                return Err(MutationError::Stale("job_expired"));
            }
            if current.revision != body.expected_revision
                || JobStatus::parse(&current.status) != Some(JobStatus::Reviewed)
            {
                return Err(MutationError::StateConflict);
            }
            if record_digest(&current).map_err(|_| MutationError::Stale("digest_mismatch"))?
                != body.expected_digest
                || current.request_digest != body.expected_digest
            {
                return Err(MutationError::Stale("digest_mismatch"));
            }
            let nonce_hash = sha256_hex(body.step_up_nonce.as_bytes());
            let consumed = connection
                .execute(
                    "UPDATE job_nonces SET consumed_at_unix_ms = ?1
                     WHERE nonce_hash = ?2 AND consumed_at_unix_ms IS NULL
                       AND expires_at_unix_ms > ?1 AND session_hash = ?3
                       AND job_id = ?4 AND job_revision = ?5 AND request_digest = ?6",
                    params![
                        tx_now,
                        nonce_hash,
                        session.token_hash,
                        job_id,
                        body.expected_revision,
                        body.expected_digest,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            if consumed != 1 {
                return Err(MutationError::Replay);
            }
            connection
                .execute(
                    "INSERT INTO job_approvals (
                        approval_id, job_id, job_revision, request_digest, session_hash,
                        step_up_nonce_hash, approval_token_hash, created_at_unix_ms,
                        expires_at_unix_ms, consumed_at_unix_ms
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL)",
                    params![
                        approval_id,
                        job_id,
                        body.expected_revision + 1,
                        body.expected_digest,
                        session.token_hash,
                        nonce_hash,
                        sha256_hex(approval_token.as_bytes()),
                        tx_now,
                        approval_expires_at,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            let updated = connection
                .execute(
                    "UPDATE jobs SET status = 'approved', revision = revision + 1,
                        updated_at_unix_ms = ?1, approved_at_unix_ms = ?1,
                        approval_expires_at_unix_ms = ?2
                     WHERE id = ?3 AND revision = ?4",
                    params![tx_now, approval_expires_at, job_id, body.expected_revision],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            if updated != 1 {
                return Err(MutationError::RevisionConflict(body.expected_revision));
            }
            insert_audit_event(
                connection,
                &NewAuditEvent {
                    event_type: "job_approved",
                    job_id: Some(&job_id),
                    session_id: Some(&session_id),
                    approval_id: Some(&approval_id),
                    request_digest: Some(&body.expected_digest),
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                tx_now,
            )
            .map_err(MutationError::Store)?;
            let stored = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            let view = job_view(&stored, tx_now).map_err(|_| MutationError::StateConflict)?;
            let live = json!(JobApproveResponse {
                approval_id: approval_id.clone(),
                approval_token: approval_token.clone(),
                expires_at_unix_ms: approval_expires_at,
                request_digest: body.expected_digest.clone(),
                job: view.clone(),
            });
            let replay = json!({
                "approval_id": approval_id,
                "expires_at_unix_ms": approval_expires_at,
                "request_digest": body.expected_digest,
                "consumed": true,
                "job": view
            });
            Ok((200, live, replay))
        },
    );
    mutation_response(&context, outcome, &job_id, &session_id, &digest)
}

fn quote_argv(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn handoff_commands(advisory: &Value) -> Result<(String, String), JobError> {
    let invalid = || {
        JobError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "job_internal_error",
            "Advisory preview arguments are invalid",
        )
    };
    let project = advisory["candidate_project_path"]
        .as_str()
        .ok_or_else(invalid)?;
    let root = advisory["candidate_worktree_root"]
        .as_str()
        .ok_or_else(invalid)?;
    let base_branch = advisory["candidate_base_branch"]
        .as_str()
        .ok_or_else(invalid)?;
    let new_branch = advisory["candidate_new_branch"]
        .as_str()
        .ok_or_else(invalid)?;
    let protected = advisory["protected_branches"]
        .as_array()
        .ok_or_else(invalid)?;
    if validate_canonical_path(project).is_err()
        || validate_canonical_path(root).is_err()
        || validate_branch_name(base_branch).is_err()
        || validate_branch_name(new_branch).is_err()
    {
        return Err(invalid());
    }
    const BINARY: &str = "/opt/moto-dev-center/current/bin/moto-workspace-operator";
    let mut prefix = format!(
        "{BINARY} preview --project-path {} --worktree-root {} --base-branch {} --new-branch {}",
        quote_argv(project),
        quote_argv(root),
        quote_argv(base_branch),
        quote_argv(new_branch),
    );
    for branch in protected {
        let branch = branch.as_str().ok_or_else(invalid)?;
        if validate_branch_name(branch).is_err() {
            return Err(invalid());
        }
        prefix.push_str(&format!(" --protected-branch {}", quote_argv(branch)));
    }
    let preview_command = format!("{prefix} --json");
    let create_prefix = prefix.replacen(" preview ", " create ", 1);
    let confirm_command = format!(
        "{create_prefix} --expected-fingerprint '<NATIVE_CLI_FINGERPRINT_FROM_PREVIEW>' --confirm --json"
    );
    Ok((preview_command, confirm_command))
}

fn handoff_outcome_replay_check(
    connection: &rusqlite::Connection,
    now: i64,
    record: &super::store::IdempotencyRecord,
) -> Result<(), MutationError> {
    basic_replay_check(connection, now, record)?;
    let approval: Option<(String, Option<i64>)> = connection
        .query_row(
            "SELECT session_hash, consumed_at_unix_ms FROM job_approvals WHERE job_id = ?1",
            params![record.job_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
    match approval {
        Some((session_hash, Some(_))) if session_hash == record.session_hash => Ok(()),
        Some(_) => Err(MutationError::ReplayUnauthorized),
        None => Err(MutationError::Replay),
    }
}

/// Side-effect-free, repeatable read of a reviewed manual handoff bundle.
pub(crate) async fn handoff_bundle(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
) -> Result<Json<HandoffBundle>, JobError> {
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::HandoffPrepare)?;
    let now = now_unix_ms();
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    check_expiry(&record, now, &context)?;
    if JobStatus::parse(&record.status) != Some(JobStatus::Approved) {
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "job_state_conflict",
            "Handoff requires an approved job",
        ));
    }
    revalidate_evidence(&state, &context, &record, None, now).await?;
    let approval = context
        .store
        .get_approval(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| {
            JobError::new(
                StatusCode::FORBIDDEN,
                "approval_scope_mismatch",
                "No approval is bound to this job",
            )
        })?;
    if approval.session_hash != session.token_hash
        || approval.job_revision != record.revision
        || approval.request_digest != record.request_digest
    {
        return Err(JobError::new(
            StatusCode::FORBIDDEN,
            "approval_scope_mismatch",
            "Approval is bound to a different session, revision, or digest",
        ));
    }
    if approval.consumed_at_unix_ms.is_some() || now >= approval.expires_at_unix_ms {
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "approval_stale",
            "Approval was consumed or expired",
        ));
    }
    let advisory: Value =
        serde_json::from_str(&record.preview_arguments_json).unwrap_or(Value::Null);
    let (preview_command, confirm_command) = handoff_commands(&advisory)?;
    Ok(Json(HandoffBundle {
        job_id: record.id,
        revision: record.revision,
        job_type: JobType::parse(&record.job_type).unwrap_or(JobType::FixBug),
        status: JobStatus::Approved,
        project_path: record.project_path,
        worktree_path: record.worktree_path,
        base_branch: record.base_branch,
        base_commit: record.base_commit,
        request_digest: record.request_digest,
        approval_id: approval.approval_id,
        approval_expires_at_unix_ms: approval.expires_at_unix_ms,
        advisory_preview_arguments: advisory,
        native_cli_fingerprint: None,
        native_fingerprint_required: true,
        operator_binary: "/opt/moto-dev-center/current/bin/moto-workspace-operator".to_owned(),
        preview_command,
        confirm_command,
        operator_requirements: vec![
            "Run as the existing non-root workspace owner in the owner container/session.".to_owned(),
            "Run preview first and verify the live plan against the approved job parameters.".to_owned(),
            "Substitute the exact SHA-256 native preview fingerprint into --expected-fingerprint for create --confirm.".to_owned(),
            "Never use shell execution, fetch, force, branch deletion, cleanup, or automatic agent launch.".to_owned(),
        ],
        credential_isolation_notice: "This bundle contains no SSH agent socket, private keys, /srv/pi content, passphrase, session cookie, step-up nonce, or approval token.".to_owned(),
        execution_performed_by_api: false,
        handoff_is_operator_reported: true,
    }))
}

/// Explicit, authenticated, authorized, audited operator outcome write.
pub(crate) async fn handoff_outcome(
    State(state): State<ApiAppState>,
    Extension(session): Extension<Option<AuthSession>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<HandoffOutcomeRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), JobError> {
    let context = ready(&state)?;
    let session = authorize(&session, JobCapability::HandoffPrepare)?;
    let key_hash = idempotency_hash(&headers)?;
    let body = body
        .map_err(|_| validation_error("body", "Invalid handoff outcome request"))?
        .0;
    if body.expected_revision < 1
        || body.approval_token.len() < 16
        || body.approval_token.len() > 128
        || !body
            .approval_token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(validation_error("body", "Invalid handoff outcome request"));
    }
    if let Some(fingerprint) = &body.native_fingerprint {
        if moto_dev_center_core::validate_fingerprint(fingerprint).is_err() {
            return Err(validation_error(
                "native_fingerprint",
                "Invalid native CLI fingerprint",
            ));
        }
    }
    let recovery_guidance = match &body.recovery_guidance {
        Some(text) => {
            if text.chars().count() > 256 || text.chars().any(char::is_control) {
                return Err(validation_error(
                    "recovery_guidance",
                    "Invalid recovery guidance",
                ));
            }
            Some(moto_dev_center_core::bounded_message(text))
        }
        None => None,
    };
    let now = now_unix_ms();
    let record = context
        .store
        .get_job(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| JobError::new(StatusCode::NOT_FOUND, "job_not_found", "Job not found"))?;
    check_expiry(&record, now, &context)?;
    revalidate_evidence(&state, &context, &record, None, now).await?;
    let approval = context
        .store
        .get_approval(&job_id)
        .map_err(store_error_response)?
        .ok_or_else(|| {
            JobError::new(
                StatusCode::FORBIDDEN,
                "approval_scope_mismatch",
                "No approval is bound to this job",
            )
        })?;
    if approval.consumed_at_unix_ms.is_some() || now >= approval.expires_at_unix_ms {
        return Err(JobError::new(
            StatusCode::CONFLICT,
            "approval_stale",
            "Approval was consumed or expired",
        ));
    }
    if approval.session_hash != session.token_hash
        || approval.job_revision != record.revision
        || approval.request_digest != record.request_digest
        || approval.approval_token_hash != sha256_hex(body.approval_token.as_bytes())
    {
        return Err(JobError::new(
            StatusCode::FORBIDDEN,
            "approval_scope_mismatch",
            "Approval token does not match the active approval binding",
        ));
    }
    let digest = record.request_digest.clone();
    let session_id = short_session_id(&session.token_hash);
    let approval_id = approval.approval_id.clone();
    let outcome_code = body.outcome_code.as_str();
    let idem_digest = mutation_fingerprint(
        "handoff_outcome",
        &digest,
        body.expected_revision,
        &format!(
            "{}:{}",
            outcome_code,
            body.native_fingerprint.as_deref().unwrap_or("")
        ),
    );
    let outcome = context.store.execute_mutation(
        &key_hash,
        &job_id,
        "handoff_outcome",
        &idem_digest,
        &session.token_hash,
        now,
        handoff_outcome_replay_check,
        |connection, tx_now| {
            let current = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            if current.revision != body.expected_revision
                || JobStatus::parse(&current.status) != Some(JobStatus::Approved)
            {
                return Err(MutationError::StateConflict);
            }
            let consumed = connection
                .execute(
                    "UPDATE job_approvals SET consumed_at_unix_ms = ?1
                     WHERE approval_id = ?2 AND consumed_at_unix_ms IS NULL
                       AND expires_at_unix_ms > ?1 AND session_hash = ?3
                       AND approval_token_hash = ?4",
                    params![
                        tx_now,
                        approval_id,
                        session.token_hash,
                        approval.approval_token_hash,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            if consumed != 1 {
                return Err(MutationError::Replay);
            }
            let updated = connection
                .execute(
                    "UPDATE jobs SET status = 'handed_off', revision = revision + 1,
                        updated_at_unix_ms = ?1, handoff_outcome_code = ?2,
                        handoff_native_fingerprint = ?3, handoff_recovery_guidance = ?4
                     WHERE id = ?5 AND revision = ?6",
                    params![
                        tx_now,
                        outcome_code,
                        body.native_fingerprint,
                        recovery_guidance,
                        job_id,
                        body.expected_revision,
                    ],
                )
                .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
            if updated != 1 {
                return Err(MutationError::RevisionConflict(body.expected_revision));
            }
            insert_audit_event(
                connection,
                &NewAuditEvent {
                    event_type: "job_handoff_outcome",
                    job_id: Some(&job_id),
                    session_id: Some(&session_id),
                    approval_id: Some(&approval_id),
                    request_digest: Some(&digest),
                    outcome_code,
                    reason_code: None,
                },
                tx_now,
            )
            .map_err(MutationError::Store)?;
            let stored = select_job(connection, &job_id)
                .map_err(MutationError::Store)?
                .ok_or(MutationError::NotFound)?;
            let view = job_view(&stored, tx_now).map_err(|_| MutationError::StateConflict)?;
            let response = json!({
                "job": view,
                "operator_reported": true,
                "execution_verified_by_api": false
            });
            Ok((200, response.clone(), response))
        },
    );
    mutation_response(&context, outcome, &job_id, &session_id, &digest)
}

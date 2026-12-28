//! Dedicated owner-only SQLite persistence for authenticated job sessions,
//! future job records, and tamper-evident sanitized audit events.

use std::fs::{self, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use moto_dev_center_core::sha256_hex;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;

const DATABASE_FILE: &str = "jobs.sqlite3";
const SIDECAR_SUFFIXES: [&str; 2] = ["-wal", "-shm"];
/// Highest existing schema this binary can open; not a migration target.
pub const SCHEMA_VERSION: i64 = 2;
pub const INITIAL_SCHEMA_VERSION: i64 = 1;
// Read by release packaging. Release A has no forward-migration entry point.
const _: () = assert!(INITIAL_SCHEMA_VERSION <= SCHEMA_VERSION);
const DEFAULT_BUSY_TIMEOUT_MS: u64 = 5000;

const INITIAL_SCHEMA_SQL: &str =
    "
    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        csrf_hash TEXT NOT NULL,
        credential_hash_digest TEXT NOT NULL,
        created_at_unix_ms INTEGER NOT NULL,
        last_seen_at_unix_ms INTEGER NOT NULL,
        idle_expires_at_unix_ms INTEGER NOT NULL,
        absolute_expires_at_unix_ms INTEGER NOT NULL
    );
    CREATE TABLE login_attempts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        occurred_at_unix_ms INTEGER NOT NULL
    );
    CREATE INDEX idx_login_attempts_time ON login_attempts(occurred_at_unix_ms);
    CREATE TABLE jobs (
        id TEXT PRIMARY KEY,
        revision INTEGER NOT NULL CHECK(revision > 0),
        status TEXT NOT NULL CHECK(status IN ('draft','reviewed','approved','handed_off','rejected','cancelled','expired')),
        job_type TEXT NOT NULL CHECK(job_type IN ('fix_bug','refactor')),
        project_path TEXT NOT NULL,
        worktree_path TEXT,
        base_branch TEXT NOT NULL,
        base_commit TEXT NOT NULL,
        instructions_json TEXT NOT NULL,
        request_digest TEXT NOT NULL,
        preview_arguments_json TEXT NOT NULL,
        created_at_unix_ms INTEGER NOT NULL,
        updated_at_unix_ms INTEGER NOT NULL,
        expires_at_unix_ms INTEGER NOT NULL,
        approved_at_unix_ms INTEGER,
        approval_expires_at_unix_ms INTEGER,
        handoff_outcome_code TEXT,
        handoff_native_fingerprint TEXT,
        handoff_recovery_guidance TEXT
    );
    CREATE TABLE job_nonces (
        nonce_hash TEXT PRIMARY KEY,
        session_hash TEXT NOT NULL,
        job_id TEXT NOT NULL,
        job_revision INTEGER NOT NULL,
        request_digest TEXT NOT NULL,
        created_at_unix_ms INTEGER NOT NULL,
        expires_at_unix_ms INTEGER NOT NULL,
        consumed_at_unix_ms INTEGER
    );
    CREATE TABLE job_approvals (
        approval_id TEXT PRIMARY KEY,
        job_id TEXT NOT NULL UNIQUE,
        job_revision INTEGER NOT NULL,
        request_digest TEXT NOT NULL,
        session_hash TEXT NOT NULL,
        step_up_nonce_hash TEXT NOT NULL,
        approval_token_hash TEXT NOT NULL,
        created_at_unix_ms INTEGER NOT NULL,
        expires_at_unix_ms INTEGER NOT NULL,
        consumed_at_unix_ms INTEGER
    );
    CREATE TABLE job_idempotency (
        key_hash TEXT PRIMARY KEY,
        job_id TEXT NOT NULL,
        action TEXT NOT NULL,
        request_digest TEXT NOT NULL,
        session_hash TEXT NOT NULL,
        response_status INTEGER NOT NULL,
        response_body TEXT NOT NULL,
        response_digest TEXT NOT NULL,
        created_at_unix_ms INTEGER NOT NULL
    );
    CREATE TABLE job_audit_events (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        created_at_unix_ms INTEGER NOT NULL,
        event_type TEXT NOT NULL CHECK(event_type IN (
            'auth_login','auth_logout','auth_failed','auth_busy',
            'job_created','job_reviewed','job_approved','job_rejected',
            'job_cancelled','job_expired','job_step_up','job_handoff_outcome','access_denied'
        )),
        job_id TEXT,
        session_id TEXT,
        approval_id TEXT,
        request_digest TEXT,
        outcome_code TEXT NOT NULL,
        reason_code TEXT,
        prev_event_hash TEXT NOT NULL,
        event_hash TEXT NOT NULL
    );
    ";

/// Store error categories. Messages are internal/sanitized and never echo row data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    UnsafeStorage(String),
    SchemaIncompatible,
    Busy,
    Database,
}

impl StoreError {
    pub(crate) fn map_db_error(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::SqliteFailure(code, _)
                if matches!(
                    code.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) =>
            {
                Self::Busy
            }
            _ => Self::Database,
        }
    }
}

/// Authenticated operator session record. Only hashes are persisted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub token_hash: String,
    pub csrf_hash: String,
    pub credential_hash_digest: String,
    pub created_at_unix_ms: i64,
    pub last_seen_at_unix_ms: i64,
    pub idle_expires_at_unix_ms: i64,
    pub absolute_expires_at_unix_ms: i64,
}

/// Sanitized append-only audit event fields (all text externally bounded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAuditEvent<'a> {
    pub event_type: &'a str,
    pub job_id: Option<&'a str>,
    pub session_id: Option<&'a str>,
    pub approval_id: Option<&'a str>,
    pub request_digest: Option<&'a str>,
    pub outcome_code: &'a str,
    pub reason_code: Option<&'a str>,
}

/// Stored job row with canonical fields only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRecord {
    pub id: String,
    pub revision: i64,
    pub status: String,
    pub job_type: String,
    pub project_path: String,
    pub worktree_path: Option<String>,
    pub base_branch: String,
    pub base_commit: String,
    pub instructions_json: String,
    pub request_digest: String,
    pub preview_arguments_json: String,
    pub created_at_unix_ms: i64,
    pub updated_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
    pub approved_at_unix_ms: Option<i64>,
    pub approval_expires_at_unix_ms: Option<i64>,
}

/// Stored approval binding (never returns the raw approval token).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRecord {
    pub approval_id: String,
    pub job_id: String,
    pub job_revision: i64,
    pub request_digest: String,
    pub session_hash: String,
    pub approval_token_hash: String,
    pub created_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
    pub consumed_at_unix_ms: Option<i64>,
}

/// Previously stored idempotent mutation response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyRecord {
    pub job_id: String,
    pub action: String,
    pub request_digest: String,
    pub session_hash: String,
    pub response_status: u16,
    pub response_body: String,
}

/// Transactional mutation failure categories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationError {
    IdempotencyConflict,
    RevisionConflict(i64),
    StateConflict,
    Stale(&'static str),
    Replay,
    ReplayUnauthorized,
    NotFound,
    Store(StoreError),
}

/// Outcome of an idempotency-guarded transactional mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MutationOutcome {
    Applied {
        status: u16,
        body: serde_json::Value,
    },
    IdempotentReplay {
        status: u16,
        body: serde_json::Value,
    },
}

/// Stored audit event including its chain hashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAuditEvent {
    pub seq: i64,
    pub created_at_unix_ms: i64,
    pub event_type: String,
    pub job_id: Option<String>,
    pub session_id: Option<String>,
    pub approval_id: Option<String>,
    pub request_digest: Option<String>,
    pub outcome_code: String,
    pub reason_code: Option<String>,
    pub prev_event_hash: String,
    pub event_hash: String,
}

#[derive(Serialize)]
struct AuditHashInput<'a> {
    created_at_unix_ms: i64,
    event_type: &'a str,
    job_id: Option<&'a str>,
    session_id: Option<&'a str>,
    approval_id: Option<&'a str>,
    request_digest: Option<&'a str>,
    outcome_code: &'a str,
    reason_code: Option<&'a str>,
    prev_event_hash: &'a str,
}

fn audit_event_hash(input: &AuditHashInput<'_>) -> String {
    let canonical = serde_json::to_vec(input).unwrap_or_default();
    sha256_hex(&canonical)
}

/// Shared cloneable handle to the dedicated SQLite job database.
#[derive(Clone)]
pub struct JobStore {
    connection: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for JobStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("JobStore")
    }
}

impl JobStore {
    /// Open a supported schema or initialize a new database at schema 1.
    /// This service path never migrates an existing Jobs database forward.
    pub fn open(state_dir: &Path) -> Result<Self, StoreError> {
        Self::open_with_busy_timeout(
            state_dir,
            std::time::Duration::from_millis(DEFAULT_BUSY_TIMEOUT_MS),
        )
    }

    pub(crate) fn open_with_busy_timeout(
        state_dir: &Path,
        busy_timeout: std::time::Duration,
    ) -> Result<Self, StoreError> {
        validate_state_directory(state_dir)?;
        let db_path = state_dir.join(DATABASE_FILE);
        let existing_sidecars = validate_or_prepare_database_files(state_dir, &db_path)?;

        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut connection =
            Connection::open_with_flags(&db_path, flags).map_err(StoreError::map_db_error)?;
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(StoreError::map_db_error)?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(StoreError::SchemaIncompatible);
        }
        connection
            .busy_timeout(busy_timeout)
            .map_err(StoreError::map_db_error)?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
            )
            .map_err(StoreError::map_db_error)?;
        ensure_sidecar_permissions(state_dir, &existing_sidecars)?;
        if version == 0 {
            initialize_schema(&mut connection)?;
        }
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    fn lock_connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StoreError> {
        self.connection.lock().map_err(|_| StoreError::Database)
    }

    /// Record a failed login and return the number of failures inside the window.
    pub fn record_failed_login(&self, now_unix_ms: i64, window_ms: i64) -> Result<u32, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        transaction
            .execute(
                "DELETE FROM login_attempts WHERE occurred_at_unix_ms < ?1",
                params![now_unix_ms.saturating_sub(window_ms)],
            )
            .map_err(StoreError::map_db_error)?;
        transaction
            .execute(
                "INSERT INTO login_attempts (occurred_at_unix_ms) VALUES (?1)",
                params![now_unix_ms],
            )
            .map_err(StoreError::map_db_error)?;
        let count: i64 = transaction
            .query_row("SELECT COUNT(*) FROM login_attempts", [], |row| row.get(0))
            .map_err(StoreError::map_db_error)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(count.min(u32::MAX as i64) as u32)
    }

    /// Current failed-login count within the lockout window without inserting.
    pub fn failed_login_count(&self, now_unix_ms: i64, window_ms: i64) -> Result<u32, StoreError> {
        let connection = self.lock_connection()?;
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM login_attempts WHERE occurred_at_unix_ms >= ?1",
                params![now_unix_ms.saturating_sub(window_ms)],
                |row| row.get(0),
            )
            .map_err(StoreError::map_db_error)?;
        Ok(count.min(u32::MAX as i64) as u32)
    }

    /// Clear failed-login history after successful authentication.
    pub fn clear_login_attempts(&self) -> Result<(), StoreError> {
        let connection = self.lock_connection()?;
        connection
            .execute("DELETE FROM login_attempts", [])
            .map_err(StoreError::map_db_error)?;
        Ok(())
    }

    /// Replace all operator sessions with one new session (login rotation).
    pub fn replace_session(&self, session: &SessionRecord) -> Result<(), StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        transaction
            .execute("DELETE FROM sessions", [])
            .map_err(StoreError::map_db_error)?;
        transaction
            .execute(
                "INSERT INTO sessions (
                    token_hash, csrf_hash, credential_hash_digest, created_at_unix_ms,
                    last_seen_at_unix_ms, idle_expires_at_unix_ms, absolute_expires_at_unix_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    session.token_hash,
                    session.csrf_hash,
                    session.credential_hash_digest,
                    session.created_at_unix_ms,
                    session.last_seen_at_unix_ms,
                    session.idle_expires_at_unix_ms,
                    session.absolute_expires_at_unix_ms,
                ],
            )
            .map_err(StoreError::map_db_error)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(())
    }

    /// Fetch a session by its token hash.
    pub fn get_session(&self, token_hash: &str) -> Result<Option<SessionRecord>, StoreError> {
        let connection = self.lock_connection()?;
        connection
            .query_row(
                "SELECT token_hash, csrf_hash, credential_hash_digest, created_at_unix_ms,
                        last_seen_at_unix_ms, idle_expires_at_unix_ms, absolute_expires_at_unix_ms
                 FROM sessions WHERE token_hash = ?1",
                params![token_hash],
                |row| {
                    Ok(SessionRecord {
                        token_hash: row.get(0)?,
                        csrf_hash: row.get(1)?,
                        credential_hash_digest: row.get(2)?,
                        created_at_unix_ms: row.get(3)?,
                        last_seen_at_unix_ms: row.get(4)?,
                        idle_expires_at_unix_ms: row.get(5)?,
                        absolute_expires_at_unix_ms: row.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(StoreError::map_db_error)
    }

    /// Refresh the idle window of an active session without extending absolute expiry.
    pub fn touch_session(
        &self,
        token_hash: &str,
        now_unix_ms: i64,
        idle_expires_at_unix_ms: i64,
    ) -> Result<(), StoreError> {
        let connection = self.lock_connection()?;
        connection
            .execute(
                "UPDATE sessions SET last_seen_at_unix_ms = ?1, idle_expires_at_unix_ms = ?2
                 WHERE token_hash = ?3",
                params![now_unix_ms, idle_expires_at_unix_ms, token_hash],
            )
            .map_err(StoreError::map_db_error)?;
        Ok(())
    }

    /// Revoke a single session (logout or expiry).
    pub fn delete_session(&self, token_hash: &str) -> Result<(), StoreError> {
        let connection = self.lock_connection()?;
        connection
            .execute(
                "DELETE FROM sessions WHERE token_hash = ?1",
                params![token_hash],
            )
            .map_err(StoreError::map_db_error)?;
        Ok(())
    }

    /// Revoke all sessions bound to a credential hash other than the active one.
    pub fn revoke_sessions_except_credential(
        &self,
        credential_hash_digest: &str,
    ) -> Result<usize, StoreError> {
        let connection = self.lock_connection()?;
        connection
            .execute(
                "DELETE FROM sessions WHERE credential_hash_digest != ?1",
                params![credential_hash_digest],
            )
            .map_err(StoreError::map_db_error)
    }

    /// Append one sanitized event to the SHA-256 hash chain.
    pub fn append_audit_event(
        &self,
        event: &NewAuditEvent<'_>,
        now_unix_ms: i64,
    ) -> Result<StoredAuditEvent, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let stored = insert_audit_event(&transaction, event, now_unix_ms)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(stored)
    }

    /// Fetch a job row by identifier.
    pub fn get_job(&self, job_id: &str) -> Result<Option<JobRecord>, StoreError> {
        let connection = self.lock_connection()?;
        select_job(&connection, job_id)
    }

    /// List job rows deterministically for the operator view.
    pub fn list_jobs(&self, limit: u32, offset: u32) -> Result<(Vec<JobRecord>, u64), StoreError> {
        let connection = self.lock_connection()?;
        let total: u64 = connection
            .query_row("SELECT COUNT(*) FROM jobs", [], |row| row.get(0))
            .map_err(StoreError::map_db_error)?;
        let mut statement = connection
            .prepare(
                "SELECT id, revision, status, job_type, project_path, worktree_path,
                        base_branch, base_commit, instructions_json, request_digest,
                        preview_arguments_json, created_at_unix_ms, updated_at_unix_ms,
                        expires_at_unix_ms, approved_at_unix_ms, approval_expires_at_unix_ms
                 FROM jobs ORDER BY created_at_unix_ms DESC, id ASC LIMIT ?1 OFFSET ?2",
            )
            .map_err(StoreError::map_db_error)?;
        let rows = statement
            .query_map(params![limit, offset], map_job_row)
            .map_err(StoreError::map_db_error)?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(StoreError::map_db_error)?);
        }
        Ok((items, total))
    }

    /// Fetch the approval bound to a job.
    pub fn get_approval(&self, job_id: &str) -> Result<Option<ApprovalRecord>, StoreError> {
        let connection = self.lock_connection()?;
        connection
            .query_row(
                "SELECT approval_id, job_id, job_revision, request_digest, session_hash,
                        approval_token_hash, created_at_unix_ms, expires_at_unix_ms,
                        consumed_at_unix_ms
                 FROM job_approvals WHERE job_id = ?1",
                params![job_id],
                |row| {
                    Ok(ApprovalRecord {
                        approval_id: row.get(0)?,
                        job_id: row.get(1)?,
                        job_revision: row.get(2)?,
                        request_digest: row.get(3)?,
                        session_hash: row.get(4)?,
                        approval_token_hash: row.get(5)?,
                        created_at_unix_ms: row.get(6)?,
                        expires_at_unix_ms: row.get(7)?,
                        consumed_at_unix_ms: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(StoreError::map_db_error)
    }

    /// Create a short-lived single-use step-up nonce.
    #[allow(clippy::too_many_arguments)]
    pub fn create_nonce(
        &self,
        nonce_hash: &str,
        session_hash: &str,
        job_id: &str,
        job_revision: i64,
        request_digest: &str,
        created_at_unix_ms: i64,
        expires_at_unix_ms: i64,
    ) -> Result<(), StoreError> {
        let connection = self.lock_connection()?;
        connection
            .execute(
                "INSERT INTO job_nonces (
                    nonce_hash, session_hash, job_id, job_revision, request_digest,
                    created_at_unix_ms, expires_at_unix_ms, consumed_at_unix_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL)",
                params![
                    nonce_hash,
                    session_hash,
                    job_id,
                    job_revision,
                    request_digest,
                    created_at_unix_ms,
                    expires_at_unix_ms,
                ],
            )
            .map_err(StoreError::map_db_error)?;
        Ok(())
    }

    /// Execute one job mutation atomically with idempotency recording.
    ///
    /// The `apply` closure runs inside a single `IMMEDIATE` transaction and must
    /// append its audit event(s) through `insert_audit_event`; any error rolls
    /// back all job, nonce, approval, idempotency, and audit changes together.
    ///
    /// `apply` returns `(status, live_body, replay_body)`: only the redacted
    /// `replay_body` is persisted so one-time secrets (step-up nonces, approval
    /// tokens) are never stored in plaintext. `replay_check` reauthorizes every
    /// idempotent replay against current job/approval/session state.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_mutation<F, G>(
        &self,
        key_hash: &str,
        job_id: &str,
        action: &str,
        request_digest: &str,
        session_hash: &str,
        now_unix_ms: i64,
        replay_check: G,
        apply: F,
    ) -> Result<MutationOutcome, MutationError>
    where
        G: FnOnce(&Connection, i64, &IdempotencyRecord) -> Result<(), MutationError>,
        F: FnOnce(
            &Connection,
            i64,
        ) -> Result<(u16, serde_json::Value, serde_json::Value), MutationError>,
    {
        let mut connection = self.lock_connection().map_err(MutationError::Store)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
        let existing: Option<(String, String, String, String, i64, String)> = transaction
            .query_row(
                "SELECT job_id, action, request_digest, session_hash, response_status, response_body
                 FROM job_idempotency WHERE key_hash = ?1",
                params![key_hash],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
        if let Some((
            existing_job,
            existing_action,
            existing_digest,
            existing_session,
            status,
            body,
        )) = existing
        {
            if existing_job == job_id
                && existing_action == action
                && existing_digest == request_digest
            {
                if existing_session != session_hash {
                    return Err(MutationError::ReplayUnauthorized);
                }
                let record = IdempotencyRecord {
                    job_id: existing_job,
                    action: existing_action,
                    request_digest: existing_digest,
                    session_hash: existing_session,
                    response_status: status as u16,
                    response_body: body.clone(),
                };
                replay_check(&transaction, now_unix_ms, &record)?;
                let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
                return Ok(MutationOutcome::IdempotentReplay {
                    status: status as u16,
                    body: parsed,
                });
            }
            return Err(MutationError::IdempotencyConflict);
        }
        let (status, live_body, replay_body) = apply(&transaction, now_unix_ms)?;
        let body_text = serde_json::to_string(&replay_body)
            .map_err(|_| MutationError::Store(StoreError::Database))?;
        let response_digest = sha256_hex(body_text.as_bytes());
        transaction
            .execute(
                "INSERT INTO job_idempotency (
                    key_hash, job_id, action, request_digest, session_hash,
                    response_status, response_body, response_digest, created_at_unix_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    key_hash,
                    job_id,
                    action,
                    request_digest,
                    session_hash,
                    status as i64,
                    body_text,
                    response_digest,
                    now_unix_ms,
                ],
            )
            .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
        transaction
            .commit()
            .map_err(|error| MutationError::Store(StoreError::map_db_error(error)))?;
        Ok(MutationOutcome::Applied {
            status,
            body: live_body,
        })
    }

    /// Verify the audit hash chain within the API-owned storage trust boundary.
    pub fn verify_audit_chain(&self) -> Result<bool, StoreError> {
        let connection = self.lock_connection()?;
        let mut statement = connection
            .prepare(
                "SELECT seq, created_at_unix_ms, event_type, job_id, session_id, approval_id,
                        request_digest, outcome_code, reason_code, prev_event_hash, event_hash
                 FROM job_audit_events ORDER BY seq ASC",
            )
            .map_err(StoreError::map_db_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok(StoredAuditEvent {
                    seq: row.get(0)?,
                    created_at_unix_ms: row.get(1)?,
                    event_type: row.get(2)?,
                    job_id: row.get(3)?,
                    session_id: row.get(4)?,
                    approval_id: row.get(5)?,
                    request_digest: row.get(6)?,
                    outcome_code: row.get(7)?,
                    reason_code: row.get(8)?,
                    prev_event_hash: row.get(9)?,
                    event_hash: row.get(10)?,
                })
            })
            .map_err(StoreError::map_db_error)?;
        let mut expected_prev = "genesis".to_owned();
        for row in rows {
            let event = row.map_err(StoreError::map_db_error)?;
            if event.prev_event_hash != expected_prev {
                return Ok(false);
            }
            let computed = audit_event_hash(&AuditHashInput {
                created_at_unix_ms: event.created_at_unix_ms,
                event_type: &event.event_type,
                job_id: event.job_id.as_deref(),
                session_id: event.session_id.as_deref(),
                approval_id: event.approval_id.as_deref(),
                request_digest: event.request_digest.as_deref(),
                outcome_code: &event.outcome_code,
                reason_code: event.reason_code.as_deref(),
                prev_event_hash: &expected_prev,
            });
            if computed != event.event_hash {
                return Ok(false);
            }
            expected_prev = event.event_hash;
        }
        Ok(true)
    }
}

fn map_job_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<JobRecord> {
    Ok(JobRecord {
        id: row.get(0)?,
        revision: row.get(1)?,
        status: row.get(2)?,
        job_type: row.get(3)?,
        project_path: row.get(4)?,
        worktree_path: row.get(5)?,
        base_branch: row.get(6)?,
        base_commit: row.get(7)?,
        instructions_json: row.get(8)?,
        request_digest: row.get(9)?,
        preview_arguments_json: row.get(10)?,
        created_at_unix_ms: row.get(11)?,
        updated_at_unix_ms: row.get(12)?,
        expires_at_unix_ms: row.get(13)?,
        approved_at_unix_ms: row.get(14)?,
        approval_expires_at_unix_ms: row.get(15)?,
    })
}

pub(crate) fn select_job(
    connection: &Connection,
    job_id: &str,
) -> Result<Option<JobRecord>, StoreError> {
    connection
        .query_row(
            "SELECT id, revision, status, job_type, project_path, worktree_path,
                    base_branch, base_commit, instructions_json, request_digest,
                    preview_arguments_json, created_at_unix_ms, updated_at_unix_ms,
                    expires_at_unix_ms, approved_at_unix_ms, approval_expires_at_unix_ms
             FROM jobs WHERE id = ?1",
            params![job_id],
            map_job_row,
        )
        .optional()
        .map_err(StoreError::map_db_error)
}

pub(crate) fn insert_audit_event(
    connection: &Connection,
    event: &NewAuditEvent<'_>,
    now_unix_ms: i64,
) -> Result<StoredAuditEvent, StoreError> {
    let prev_event_hash: String = connection
        .query_row(
            "SELECT event_hash FROM job_audit_events ORDER BY seq DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(StoreError::map_db_error)?
        .unwrap_or_else(|| "genesis".to_owned());
    let event_hash = audit_event_hash(&AuditHashInput {
        created_at_unix_ms: now_unix_ms,
        event_type: event.event_type,
        job_id: event.job_id,
        session_id: event.session_id,
        approval_id: event.approval_id,
        request_digest: event.request_digest,
        outcome_code: event.outcome_code,
        reason_code: event.reason_code,
        prev_event_hash: &prev_event_hash,
    });
    connection
        .execute(
            "INSERT INTO job_audit_events (
                created_at_unix_ms, event_type, job_id, session_id, approval_id,
                request_digest, outcome_code, reason_code, prev_event_hash, event_hash
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                now_unix_ms,
                event.event_type,
                event.job_id,
                event.session_id,
                event.approval_id,
                event.request_digest,
                event.outcome_code,
                event.reason_code,
                prev_event_hash,
                event_hash,
            ],
        )
        .map_err(StoreError::map_db_error)?;
    let seq = connection.last_insert_rowid();
    Ok(StoredAuditEvent {
        seq,
        created_at_unix_ms: now_unix_ms,
        event_type: event.event_type.to_owned(),
        job_id: event.job_id.map(str::to_owned),
        session_id: event.session_id.map(str::to_owned),
        approval_id: event.approval_id.map(str::to_owned),
        request_digest: event.request_digest.map(str::to_owned),
        outcome_code: event.outcome_code.to_owned(),
        reason_code: event.reason_code.map(str::to_owned),
        prev_event_hash,
        event_hash,
    })
}

pub(crate) fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn validate_state_directory(state_dir: &Path) -> Result<(), StoreError> {
    if !state_dir.is_absolute() {
        return Err(StoreError::UnsafeStorage(
            "job state directory must be absolute".to_owned(),
        ));
    }
    if state_dir == Path::new("/")
        || state_dir.starts_with("/home")
        || state_dir.starts_with("/srv/pi")
    {
        return Err(StoreError::UnsafeStorage(
            "job state directory must be outside home, repository, and shared Pi paths".to_owned(),
        ));
    }
    let metadata = fs::symlink_metadata(state_dir).map_err(|_| {
        StoreError::UnsafeStorage("job state directory is missing or unreadable".to_owned())
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(StoreError::UnsafeStorage(
            "job state directory must be a real non-symlink directory".to_owned(),
        ));
    }
    let effective_uid = unsafe { libc::geteuid() };
    if metadata.uid() != effective_uid {
        return Err(StoreError::UnsafeStorage(
            "job state directory owner does not match the API user".to_owned(),
        ));
    }
    if metadata.permissions().mode() & 0o7777 != 0o700 {
        return Err(StoreError::UnsafeStorage(
            "job state directory must have owner-only mode 0700".to_owned(),
        ));
    }
    Ok(())
}

fn validate_or_prepare_database_files(
    state_dir: &Path,
    db_path: &Path,
) -> Result<[bool; 2], StoreError> {
    let effective_uid = unsafe { libc::geteuid() };
    let mut existed = [false; 2];
    for (index, suffix) in SIDECAR_SUFFIXES.iter().enumerate() {
        let path = state_dir.join(format!("{DATABASE_FILE}{suffix}"));
        if fs::symlink_metadata(&path).is_ok() {
            validate_database_file(&path, effective_uid)?;
            existed[index] = true;
        }
    }
    if fs::symlink_metadata(db_path).is_ok() {
        validate_database_file(db_path, effective_uid)?;
    } else {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(db_path)
            .map_err(|_| {
                StoreError::UnsafeStorage("job database could not be created safely".to_owned())
            })?;
        drop(file);
        validate_database_file(db_path, effective_uid)?;
    }
    Ok(existed)
}

fn validate_database_file(path: &Path, effective_uid: u32) -> Result<(), StoreError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| StoreError::UnsafeStorage("job database file is unreadable".to_owned()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(StoreError::UnsafeStorage(
            "job database must be a regular non-symlink file".to_owned(),
        ));
    }
    if metadata.uid() != effective_uid {
        return Err(StoreError::UnsafeStorage(
            "job database owner does not match the API user".to_owned(),
        ));
    }
    if metadata.permissions().mode() & 0o7777 != 0o600 {
        return Err(StoreError::UnsafeStorage(
            "job database must have owner-only mode 0600".to_owned(),
        ));
    }
    Ok(())
}

fn ensure_sidecar_permissions(
    state_dir: &Path,
    existed_before: &[bool; 2],
) -> Result<(), StoreError> {
    let effective_uid = unsafe { libc::geteuid() };
    for (index, suffix) in SIDECAR_SUFFIXES.iter().enumerate() {
        let path = state_dir.join(format!("{DATABASE_FILE}{suffix}"));
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.uid() != effective_uid
        {
            return Err(StoreError::UnsafeStorage(
                "job database sidecar file is unsafe".to_owned(),
            ));
        }
        if !existed_before[index] {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|_| {
                StoreError::UnsafeStorage("job database sidecar permissions failed".to_owned())
            })?;
        }
        validate_database_file(&path, effective_uid)?;
    }
    Ok(())
}

fn initialize_schema(connection: &mut Connection) -> Result<(), StoreError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(StoreError::map_db_error)?;
    // Another initializer may have won the write lock.
    let current: i64 = transaction
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(StoreError::map_db_error)?;
    match current {
        0 => {
            let empty: bool = transaction
                .query_row(
                    "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)",
                    [],
                    |row| row.get(0),
                )
                .map_err(StoreError::map_db_error)?;
            if !empty {
                return Err(StoreError::Database);
            }
            transaction
                .execute_batch(INITIAL_SCHEMA_SQL)
                .map_err(StoreError::map_db_error)?;
            transaction
                .pragma_update(None, "user_version", INITIAL_SCHEMA_VERSION)
                .map_err(StoreError::map_db_error)?;
            transaction.commit().map_err(StoreError::map_db_error)
        }
        INITIAL_SCHEMA_VERSION..=SCHEMA_VERSION => Ok(()),
        _ => Err(StoreError::SchemaIncompatible),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "moto-jobs-auth-{}-{}-{}",
            name,
            std::process::id(),
            now_unix_ms()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("mode 0700");
        dir
    }

    #[test]
    fn opens_with_safe_permissions_persists_sessions_and_rejects_unsafe_paths() {
        let dir = temp_dir("store");
        let store = JobStore::open_with_busy_timeout(&dir, Duration::from_millis(100))
            .expect("valid owner-only state dir");
        assert_eq!(
            fs::symlink_metadata(dir.join(DATABASE_FILE))
                .expect("db")
                .permissions()
                .mode()
                & 0o7777,
            0o600
        );
        let record = SessionRecord {
            token_hash: "a".repeat(64),
            csrf_hash: "b".repeat(64),
            credential_hash_digest: "c".repeat(64),
            created_at_unix_ms: 100,
            last_seen_at_unix_ms: 100,
            idle_expires_at_unix_ms: 1000,
            absolute_expires_at_unix_ms: 2000,
        };
        store.replace_session(&record).expect("insert session");
        drop(store);
        let reopened = JobStore::open(&dir).expect("reopen");
        assert_eq!(
            reopened.get_session(&record.token_hash).unwrap(),
            Some(record)
        );

        fs::set_permissions(&dir, fs::Permissions::from_mode(0o750)).expect("widen");
        assert!(matches!(
            JobStore::open(&dir),
            Err(StoreError::UnsafeStorage(_))
        ));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restore");

        let link = temp_dir("symlink");
        fs::remove_dir_all(&link).expect("remove empty dir");
        std::os::unix::fs::symlink(&dir, &link).expect("symlink");
        assert!(matches!(
            JobStore::open(&link),
            Err(StoreError::UnsafeStorage(_))
        ));
        let _ = fs::remove_file(&link);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn newer_schema_fails_closed_without_changing_database() {
        let dir = temp_dir("schema");
        let store = JobStore::open(&dir).expect("open");
        drop(store);
        let connection = Connection::open(dir.join(DATABASE_FILE)).expect("open sqlite");
        connection
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .expect("bump schema");
        drop(connection);
        assert!(matches!(
            JobStore::open(&dir),
            Err(StoreError::SchemaIncompatible)
        ));
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn failed_migration_rolls_back_transaction_without_changing_schema_or_rows() {
        let dir = temp_dir("failed-migration");
        let connection = Connection::open(dir.join(DATABASE_FILE)).expect("open sqlite");
        connection
            .execute_batch(
                "PRAGMA user_version = 0; \
                 CREATE TABLE sentinel (id TEXT PRIMARY KEY); \
                 INSERT INTO sentinel (id) VALUES ('preserved'); \
                 CREATE TABLE sessions (incompatible INTEGER NOT NULL);",
            )
            .expect("seed conflicting schema");
        drop(connection);
        let db_path = dir.join(DATABASE_FILE);
        fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600)).expect("database mode");
        for suffix in SIDECAR_SUFFIXES {
            let sidecar = PathBuf::from(format!("{}{}", db_path.display(), suffix));
            if sidecar.exists() {
                fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o600))
                    .expect("sidecar mode");
            }
        }

        assert!(matches!(JobStore::open(&dir), Err(StoreError::Database)));
        let check = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("reopen read-only");
        let version: i64 = check
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("read user_version");
        assert_eq!(version, 0);
        let sentinel: String = check
            .query_row("SELECT id FROM sentinel", [], |row| row.get(0))
            .expect("read sentinel");
        assert_eq!(sentinel, "preserved");
        let tables: i64 = check
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='job_nonces'",
                [],
                |row| row.get(0),
            )
            .expect("check migration table");
        assert_eq!(tables, 0);
        drop(check);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn audit_chain_is_tamper_evident_and_never_stores_raw_content() {
        let dir = temp_dir("audit");
        let store = JobStore::open(&dir).expect("open");
        let secret = "passphrase=supersecret /home/moto/.ssh/id_ed25519 SELECT * FROM jobs";
        let reason = crate::jobs::error::sanitized_reason(secret, 64);
        let first = store
            .append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_failed",
                    job_id: None,
                    session_id: None,
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "rejected",
                    reason_code: Some(&reason),
                },
                1000,
            )
            .expect("first event");
        assert_eq!(first.prev_event_hash, "genesis");
        let second = store
            .append_audit_event(
                &NewAuditEvent {
                    event_type: "auth_login",
                    job_id: None,
                    session_id: Some("0123456789abcdef"),
                    approval_id: None,
                    request_digest: None,
                    outcome_code: "succeeded",
                    reason_code: None,
                },
                2000,
            )
            .expect("second event");
        assert_eq!(second.prev_event_hash, first.event_hash);
        assert!(store.verify_audit_chain().expect("verify"));
        assert!(!reason.contains('/'));
        assert!(!reason.contains('='));
        assert!(!reason.contains("supersecret"));

        {
            let connection = Connection::open(dir.join(DATABASE_FILE)).expect("open sqlite");
            let stored: String = connection
                .query_row(
                    "SELECT reason_code FROM job_audit_events WHERE seq = ?1",
                    params![first.seq],
                    |row| row.get(0),
                )
                .expect("row");
            assert!(!stored.contains("supersecret"));
            connection
                .execute(
                    "UPDATE job_audit_events SET outcome_code = 'succeeded' WHERE seq = ?1",
                    params![first.seq],
                )
                .expect("tamper");
        }
        assert!(!store.verify_audit_chain().expect("verify after tamper"));
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}

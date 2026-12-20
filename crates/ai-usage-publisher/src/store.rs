//! Owner-only SQLite persistence for hybrid AI usage scopes.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::Duration;

use moto_dev_center_core::{
    AiUsageAccountDailyRow, AiUsageAccountSummary, AiUsageAvailability, AiUsageCostBasis,
    AiUsageCostStatus, AiUsageEventRecord, AiUsageLimitWindow, AiUsageSourceKind,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::config::validate_state_directory;

const DATABASE_FILE: &str = "usage.sqlite3";
const SCHEMA_VERSION: i64 = 1;

/// Open and validate the persistent usage database.
pub fn open_store(state_dir: &Path, owner_uid: u32) -> Result<Connection, String> {
    validate_state_directory(state_dir, owner_uid)?;
    let db_path = state_dir.join(DATABASE_FILE);
    if let Ok(metadata) = fs::symlink_metadata(&db_path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err("AI usage database must be a regular non-symlink file".to_owned());
        }
        if metadata.uid() != owner_uid {
            return Err("AI usage database owner mismatch".to_owned());
        }
        if (metadata.permissions().mode() & 0o7777) != 0o600 {
            return Err("AI usage database must have owner-only mode 0600".to_owned());
        }
    }
    let connection = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "AI usage database could not be opened".to_owned())?;
    let _ = fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600));
    connection
        .busy_timeout(Duration::from_millis(5000))
        .map_err(|_| "AI usage database busy timeout failed".to_owned())?;
    connection
        .execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;")
        .map_err(|_| "AI usage database pragmas failed".to_owned())?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|_| "AI usage database version read failed".to_owned())?;
    if version == 0 {
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS subscription_meter (
                    provider TEXT NOT NULL,
                    limit_id TEXT NOT NULL,
                    limit_name TEXT,
                    window_key TEXT NOT NULL,
                    window_label TEXT NOT NULL,
                    window_status TEXT NOT NULL,
                    used_percent REAL,
                    remaining_percent REAL,
                    resets_at_unix_sec INTEGER,
                    window_duration_minutes INTEGER,
                    plan_type TEXT,
                    updated_at_unix_ms INTEGER NOT NULL,
                    PRIMARY KEY(provider, limit_id, window_key)
                );
                CREATE TABLE IF NOT EXISTS account_daily (
                    provider TEXT NOT NULL,
                    day TEXT NOT NULL,
                    provider_name TEXT NOT NULL DEFAULT '',
                    model TEXT NOT NULL DEFAULT '',
                    requests INTEGER,
                    total_tokens INTEGER,
                    input_tokens INTEGER,
                    output_tokens INTEGER,
                    cache_read_tokens INTEGER,
                    cache_write_tokens_5m INTEGER,
                    cache_write_tokens_1h INTEGER,
                    cache_write_tokens INTEGER,
                    cost_nano_usd INTEGER,
                    cost_status TEXT NOT NULL,
                    cost_basis TEXT NOT NULL,
                    updated_at_unix_ms INTEGER NOT NULL,
                    PRIMARY KEY(provider, day, provider_name, model)
                );
                CREATE TABLE IF NOT EXISTS account_summary (
                    provider TEXT PRIMARY KEY,
                    lifetime_tokens INTEGER,
                    peak_daily_tokens INTEGER,
                    longest_running_turn_sec INTEGER,
                    current_streak_days INTEGER,
                    longest_streak_days INTEGER,
                    updated_at_unix_ms INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS local_events (
                    event_id TEXT PRIMARY KEY,
                    session_key TEXT NOT NULL,
                    source_kind TEXT NOT NULL,
                    workspace_path TEXT NOT NULL,
                    occurred_at_unix_ms INTEGER NOT NULL,
                    observed_at_unix_ms INTEGER NOT NULL,
                    provider TEXT,
                    model TEXT,
                    input_tokens INTEGER NOT NULL,
                    output_tokens INTEGER NOT NULL,
                    cache_read_tokens INTEGER NOT NULL,
                    cache_write_tokens INTEGER NOT NULL,
                    reasoning_tokens INTEGER,
                    cost_nano_usd INTEGER,
                    cost_basis TEXT NOT NULL,
                    request_count INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_local_events_occurred
                    ON local_events(occurred_at_unix_ms);
                CREATE TABLE IF NOT EXISTS integration_state (
                    provider TEXT PRIMARY KEY,
                    enabled INTEGER NOT NULL,
                    last_attempt_unix_ms INTEGER,
                    last_success_unix_ms INTEGER,
                    backoff_until_unix_ms INTEGER,
                    last_error TEXT,
                    supported_fields TEXT NOT NULL DEFAULT '',
                    unsupported_fields TEXT NOT NULL DEFAULT '',
                    updated_at_unix_ms INTEGER NOT NULL
                );
                PRAGMA user_version = 1;",
            )
            .map_err(|_| "AI usage database schema creation failed".to_owned())?;
    } else if version != SCHEMA_VERSION {
        return Err("unsupported AI usage database schema version".to_owned());
    }
    Ok(connection)
}

pub fn cutoff_unix_ms(now_unix_ms: u64, retention_days: u32) -> u64 {
    now_unix_ms.saturating_sub(u64::from(retention_days).saturating_mul(86_400_000))
}

/// Prune local events and account daily rows older than retention cutoff.
pub fn prune_expired(
    connection: &Connection,
    now_unix_ms: u64,
    retention_days: u32,
) -> Result<(), String> {
    let cutoff = cutoff_unix_ms(now_unix_ms, retention_days);
    let cutoff_day = moto_dev_center_workspace::ai_usage::format_day(
        (cutoff / 86_400_000).try_into().unwrap_or(0),
    );
    connection
        .execute(
            "DELETE FROM local_events WHERE occurred_at_unix_ms < ?1",
            params![cutoff as i64],
        )
        .map_err(|_| "AI usage local retention prune failed".to_owned())?;
    connection
        .execute(
            "DELETE FROM account_daily WHERE day < ?1",
            params![cutoff_day],
        )
        .map_err(|_| "AI usage account retention prune failed".to_owned())?;
    Ok(())
}

/// Replace subscription meters for a provider atomically.
pub fn replace_meters(
    connection: &mut Connection,
    provider: &str,
    plan: Option<&str>,
    windows: &[(String, String, String, AiUsageLimitWindow)],
    now_unix_ms: u64,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|_| "AI usage meter transaction failed".to_owned())?;
    transaction
        .execute(
            "DELETE FROM subscription_meter WHERE provider=?1",
            params![provider],
        )
        .map_err(|_| "AI usage meter replace failed".to_owned())?;
    for (limit_id, limit_name, status, window) in windows {
        transaction
            .execute(
                "INSERT INTO subscription_meter (
                    provider, limit_id, limit_name, window_key, window_label, window_status,
                    used_percent, remaining_percent, resets_at_unix_sec,
                    window_duration_minutes, plan_type, updated_at_unix_ms
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    provider,
                    limit_id,
                    limit_name,
                    window.key,
                    window.label,
                    if status.is_empty() {
                        &window.status
                    } else {
                        status
                    },
                    window.used_percent,
                    window.remaining_percent,
                    window.resets_at_unix_sec.map(|value| value as i64),
                    window.window_duration_minutes.map(i64::from),
                    plan,
                    now_unix_ms as i64,
                ],
            )
            .map_err(|_| "AI usage meter insert failed".to_owned())?;
    }
    transaction
        .commit()
        .map_err(|_| "AI usage meter commit failed".to_owned())
}

/// Upsert account-wide daily aggregates (replaces updated daily values).
pub fn upsert_account_daily(
    connection: &mut Connection,
    provider: &str,
    rows: &[AiUsageAccountDailyRow],
    now_unix_ms: u64,
) -> Result<(), String> {
    let transaction = connection
        .transaction()
        .map_err(|_| "AI usage account transaction failed".to_owned())?;
    for row in rows {
        transaction
            .execute(
                "INSERT INTO account_daily (
                    provider, day, provider_name, model, requests, total_tokens, input_tokens,
                    output_tokens, cache_read_tokens, cache_write_tokens_5m,
                    cache_write_tokens_1h, cache_write_tokens, cost_nano_usd,
                    cost_status, cost_basis, updated_at_unix_ms
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
                ON CONFLICT(provider, day, provider_name, model) DO UPDATE SET
                    requests=excluded.requests,
                    total_tokens=excluded.total_tokens,
                    input_tokens=excluded.input_tokens,
                    output_tokens=excluded.output_tokens,
                    cache_read_tokens=excluded.cache_read_tokens,
                    cache_write_tokens_5m=excluded.cache_write_tokens_5m,
                    cache_write_tokens_1h=excluded.cache_write_tokens_1h,
                    cache_write_tokens=excluded.cache_write_tokens,
                    cost_nano_usd=excluded.cost_nano_usd,
                    cost_status=excluded.cost_status,
                    cost_basis=excluded.cost_basis,
                    updated_at_unix_ms=excluded.updated_at_unix_ms",
                params![
                    provider,
                    row.day,
                    row.provider_name.as_deref().unwrap_or(""),
                    row.model.as_deref().unwrap_or(""),
                    row.requests.map(|value| value as i64),
                    row.total_tokens.map(|value| value as i64),
                    row.input_tokens.map(|value| value as i64),
                    row.output_tokens.map(|value| value as i64),
                    row.cache_read_tokens.map(|value| value as i64),
                    row.cache_write_tokens_5m.map(|value| value as i64),
                    row.cache_write_tokens_1h.map(|value| value as i64),
                    row.cache_write_tokens.map(|value| value as i64),
                    row.cost_nano_usd.map(|value| value as i64),
                    cost_status_str(row.cost_status),
                    cost_basis_str(row.cost_basis),
                    now_unix_ms as i64,
                ],
            )
            .map_err(|_| "AI usage account upsert failed".to_owned())?;
    }
    transaction
        .commit()
        .map_err(|_| "AI usage account commit failed".to_owned())
}

/// Upsert optional account summary.
pub fn upsert_account_summary(
    connection: &mut Connection,
    provider: &str,
    summary: &AiUsageAccountSummary,
    now_unix_ms: u64,
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO account_summary (
                provider, lifetime_tokens, peak_daily_tokens, longest_running_turn_sec,
                current_streak_days, longest_streak_days, updated_at_unix_ms
            ) VALUES (?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(provider) DO UPDATE SET
                lifetime_tokens=excluded.lifetime_tokens,
                peak_daily_tokens=excluded.peak_daily_tokens,
                longest_running_turn_sec=excluded.longest_running_turn_sec,
                current_streak_days=excluded.current_streak_days,
                longest_streak_days=excluded.longest_streak_days,
                updated_at_unix_ms=excluded.updated_at_unix_ms",
            params![
                provider,
                summary.lifetime_tokens.map(|v| v as i64),
                summary.peak_daily_tokens.map(|v| v as i64),
                summary.longest_running_turn_sec.map(|v| v as i64),
                summary.current_streak_days.map(|v| v as i64),
                summary.longest_streak_days.map(|v| v as i64),
                now_unix_ms as i64,
            ],
        )
        .map_err(|_| "AI usage account summary upsert failed".to_owned())?;
    Ok(())
}

/// Insert a deduplicated local Pi usage event; returns true when newly inserted.
pub fn insert_local_event(
    connection: &Connection,
    event: &AiUsageEventRecord,
) -> Result<bool, String> {
    event.validate()?;
    let changes = connection
        .execute(
            "INSERT OR IGNORE INTO local_events (
                event_id, session_key, source_kind, workspace_path, occurred_at_unix_ms,
                observed_at_unix_ms, provider, model, input_tokens, output_tokens,
                cache_read_tokens, cache_write_tokens, reasoning_tokens, cost_nano_usd,
                cost_basis, request_count
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            params![
                event.event_id,
                event.session_key,
                source_kind_str(event.source_kind),
                event.workspace_path,
                event.occurred_at_unix_ms as i64,
                event.observed_at_unix_ms as i64,
                event.provider,
                event.model,
                event.input_tokens as i64,
                event.output_tokens as i64,
                event.cache_read_tokens as i64,
                event.cache_write_tokens as i64,
                event.reasoning_tokens.map(|value| value as i64),
                event.cost_nano_usd.map(|value| value as i64),
                cost_basis_str(event.cost_basis),
                event.request_count as i64,
            ],
        )
        .map_err(|_| "AI usage local event insert failed".to_owned())?;
    Ok(changes > 0)
}

/// Load local events within retention cutoff.
pub fn load_local_events(
    connection: &Connection,
    cutoff_unix_ms_value: u64,
) -> Result<Vec<AiUsageEventRecord>, String> {
    let mut statement = connection
        .prepare(
            "SELECT event_id, session_key, source_kind, workspace_path, occurred_at_unix_ms,
                    observed_at_unix_ms, provider, model, input_tokens, output_tokens,
                    cache_read_tokens, cache_write_tokens, reasoning_tokens, cost_nano_usd,
                    cost_basis, request_count
             FROM local_events WHERE occurred_at_unix_ms >= ?1
             ORDER BY occurred_at_unix_ms, event_id",
        )
        .map_err(|_| "AI usage local event query failed".to_owned())?;
    let rows = statement
        .query_map(params![cutoff_unix_ms_value as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, i64>(9)?,
                row.get::<_, i64>(10)?,
                row.get::<_, i64>(11)?,
                row.get::<_, Option<i64>>(12)?,
                row.get::<_, Option<i64>>(13)?,
                row.get::<_, String>(14)?,
                row.get::<_, i64>(15)?,
            ))
        })
        .map_err(|_| "AI usage local event query failed".to_owned())?;
    let mut events = Vec::new();
    for row in rows {
        let (
            event_id,
            session_key,
            source_kind,
            workspace_path,
            occurred,
            observed,
            provider,
            model,
            input,
            output,
            cache_read,
            cache_write,
            reasoning,
            cost,
            cost_basis,
            requests,
        ) = row.map_err(|_| "AI usage local row decode failed".to_owned())?;
        events.push(AiUsageEventRecord {
            schema_version: 1,
            event_id,
            agent_type: "pi".to_owned(),
            source_kind: parse_source_kind(&source_kind)?,
            workspace_path,
            session_key,
            occurred_at_unix_ms: occurred.max(0) as u64,
            observed_at_unix_ms: observed.max(0) as u64,
            provider,
            model,
            input_tokens: input.max(0) as u64,
            output_tokens: output.max(0) as u64,
            cache_read_tokens: cache_read.max(0) as u64,
            cache_write_tokens: cache_write.max(0) as u64,
            reasoning_tokens: reasoning.map(|value| value.max(0) as u64),
            cost_nano_usd: cost.map(|value| value.max(0) as u64),
            cost_basis: parse_cost_basis(&cost_basis)?,
            request_count: requests.max(0) as u64,
        });
    }
    Ok(events)
}

/// Load subscription windows grouped by provider.
#[allow(clippy::type_complexity)]
pub fn load_meters(
    connection: &Connection,
) -> Result<
    Vec<(
        String,
        Option<String>,
        Vec<(String, String, String, AiUsageLimitWindow)>,
    )>,
    String,
> {
    let mut statement = connection
        .prepare(
            "SELECT provider, limit_id, limit_name, window_key, window_label, window_status,
                    used_percent, remaining_percent, resets_at_unix_sec,
                    window_duration_minutes, plan_type
             FROM subscription_meter
             ORDER BY provider,
                      CASE limit_id
                          WHEN 'rolling' THEN 0
                          WHEN 'weekly' THEN 1
                          WHEN 'monthly' THEN 2
                          ELSE 3
                      END,
                      limit_id,
                      CASE window_key
                          WHEN 'rolling' THEN 0
                          WHEN 'weekly' THEN 1
                          WHEN 'monthly' THEN 2
                          ELSE 3
                      END,
                      window_key",
        )
        .map_err(|_| "AI usage meter query failed".to_owned())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<f64>>(6)?,
                row.get::<_, Option<f64>>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })
        .map_err(|_| "AI usage meter query failed".to_owned())?;
    let mut grouped: Vec<(
        String,
        Option<String>,
        Vec<(String, String, String, AiUsageLimitWindow)>,
    )> = Vec::new();
    for row in rows {
        let (
            provider,
            limit_id,
            limit_name,
            key,
            label,
            status,
            used,
            remaining,
            resets,
            duration,
            plan,
        ) = row.map_err(|_| "AI usage meter decode failed".to_owned())?;
        let window = AiUsageLimitWindow {
            key,
            label,
            status: status.clone(),
            used_percent: used,
            remaining_percent: remaining,
            resets_at_unix_sec: resets.map(|v| v.max(0) as u64),
            window_duration_minutes: duration.map(|v| v.max(0) as u32),
        };
        let entry = if let Some(existing) = grouped.iter_mut().find(|item| item.0 == provider) {
            existing
        } else {
            grouped.push((provider.clone(), plan.clone(), Vec::new()));
            grouped.last_mut().expect("just pushed")
        };
        if entry.1.is_none() {
            entry.1 = plan;
        }
        entry
            .2
            .push((limit_id, limit_name.unwrap_or_default(), status, window));
    }
    Ok(grouped)
}

/// Load account daily rows grouped by provider.
pub fn load_account_daily(
    connection: &Connection,
) -> Result<Vec<(String, Vec<AiUsageAccountDailyRow>)>, String> {
    let mut statement = connection
        .prepare(
            "SELECT provider, day, provider_name, model, requests, total_tokens, input_tokens,
                    output_tokens, cache_read_tokens, cache_write_tokens_5m,
                    cache_write_tokens_1h, cache_write_tokens, cost_nano_usd, cost_status,
                    cost_basis
             FROM account_daily ORDER BY provider, day, provider_name, model",
        )
        .map_err(|_| "AI usage account query failed".to_owned())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<i64>>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<i64>>(10)?,
                row.get::<_, Option<i64>>(11)?,
                row.get::<_, Option<i64>>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, String>(14)?,
            ))
        })
        .map_err(|_| "AI usage account query failed".to_owned())?;
    let mut grouped: Vec<(String, Vec<AiUsageAccountDailyRow>)> = Vec::new();
    for row in rows {
        let (
            provider,
            day,
            provider_name,
            model,
            requests,
            total_tokens,
            input,
            output,
            cache_read,
            write_5m,
            write_1h,
            cache_write,
            cost,
            cost_status,
            cost_basis,
        ) = row.map_err(|_| "AI usage account decode failed".to_owned())?;
        let row = AiUsageAccountDailyRow {
            day,
            provider_name: if provider_name.is_empty() {
                None
            } else {
                Some(provider_name)
            },
            model: if model.is_empty() { None } else { Some(model) },
            requests: requests.map(|v| v.max(0) as u64),
            total_tokens: total_tokens.map(|v| v.max(0) as u64),
            input_tokens: input.map(|v| v.max(0) as u64),
            output_tokens: output.map(|v| v.max(0) as u64),
            cache_read_tokens: cache_read.map(|v| v.max(0) as u64),
            cache_write_tokens_5m: write_5m.map(|v| v.max(0) as u64),
            cache_write_tokens_1h: write_1h.map(|v| v.max(0) as u64),
            cache_write_tokens: cache_write.map(|v| v.max(0) as u64),
            cost_nano_usd: cost.map(|v| v.max(0) as u64),
            cost_status: parse_cost_status(&cost_status)?,
            cost_basis: parse_cost_basis(&cost_basis)?,
        };
        if let Some(existing) = grouped.iter_mut().find(|item| item.0 == provider) {
            existing.1.push(row);
        } else {
            grouped.push((provider, vec![row]));
        }
    }
    Ok(grouped)
}

pub fn load_account_summary(
    connection: &Connection,
    provider: &str,
) -> Result<Option<AiUsageAccountSummary>, String> {
    connection
        .query_row(
            "SELECT lifetime_tokens, peak_daily_tokens, longest_running_turn_sec,
                    current_streak_days, longest_streak_days
             FROM account_summary WHERE provider=?1",
            params![provider],
            |row| {
                Ok(AiUsageAccountSummary {
                    lifetime_tokens: row.get::<_, Option<i64>>(0)?.map(|v| v.max(0) as u64),
                    peak_daily_tokens: row.get::<_, Option<i64>>(1)?.map(|v| v.max(0) as u64),
                    longest_running_turn_sec: row
                        .get::<_, Option<i64>>(2)?
                        .map(|v| v.max(0) as u64),
                    current_streak_days: row.get::<_, Option<i64>>(3)?.map(|v| v.max(0) as u64),
                    longest_streak_days: row.get::<_, Option<i64>>(4)?.map(|v| v.max(0) as u64),
                })
            },
        )
        .optional()
        .map_err(|_| "AI usage summary query failed".to_owned())
}

pub fn load_state(
    connection: &Connection,
    provider: &str,
) -> Result<Option<IntegrationRecord>, String> {
    connection
        .query_row(
            "SELECT enabled, last_attempt_unix_ms, last_success_unix_ms, backoff_until_unix_ms,
                    last_error, supported_fields, unsupported_fields
             FROM integration_state WHERE provider=?1",
            params![provider],
            |row| {
                Ok(IntegrationRecord {
                    enabled: row.get::<_, i64>(0)? != 0,
                    last_attempt_unix_ms: row.get::<_, Option<i64>>(1)?.map(|v| v.max(0) as u64),
                    last_success_unix_ms: row.get::<_, Option<i64>>(2)?.map(|v| v.max(0) as u64),
                    backoff_until_unix_ms: row.get::<_, Option<i64>>(3)?.map(|v| v.max(0) as u64),
                    last_error: row.get::<_, Option<String>>(4)?,
                    supported_fields: split_list(&row.get::<_, String>(5)?),
                    unsupported_fields: split_list(&row.get::<_, String>(6)?),
                })
            },
        )
        .optional()
        .map_err(|_| "AI usage integration state query failed".to_owned())
}

#[derive(Debug, Clone, Default)]
pub struct IntegrationRecord {
    pub enabled: bool,
    pub last_attempt_unix_ms: Option<u64>,
    pub last_success_unix_ms: Option<u64>,
    pub backoff_until_unix_ms: Option<u64>,
    pub last_error: Option<String>,
    pub supported_fields: Vec<String>,
    pub unsupported_fields: Vec<String>,
}

pub fn record_integration_success(
    connection: &Connection,
    provider: &str,
    now_unix_ms: u64,
    supported: &[&str],
    unsupported: &[&str],
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO integration_state (
                provider, enabled, last_attempt_unix_ms, last_success_unix_ms,
                backoff_until_unix_ms, last_error, supported_fields, unsupported_fields,
                updated_at_unix_ms
            ) VALUES (?1,1,?2,?2,NULL,NULL,?3,?4,?2)
            ON CONFLICT(provider) DO UPDATE SET
                enabled=1, last_attempt_unix_ms=excluded.last_attempt_unix_ms,
                last_success_unix_ms=excluded.last_success_unix_ms,
                backoff_until_unix_ms=NULL, last_error=NULL,
                supported_fields=excluded.supported_fields,
                unsupported_fields=excluded.unsupported_fields,
                updated_at_unix_ms=excluded.updated_at_unix_ms",
            params![
                provider,
                now_unix_ms as i64,
                supported.join(","),
                unsupported.join(","),
            ],
        )
        .map_err(|_| "AI usage integration success write failed".to_owned())?;
    Ok(())
}

pub fn record_integration_failure(
    connection: &Connection,
    provider: &str,
    now_unix_ms: u64,
    backoff_until_unix_ms: Option<u64>,
    error: &str,
    supported: &[&str],
    unsupported: &[&str],
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO integration_state (
                provider, enabled, last_attempt_unix_ms, last_success_unix_ms,
                backoff_until_unix_ms, last_error, supported_fields, unsupported_fields,
                updated_at_unix_ms
            ) VALUES (?1,1,?2,NULL,?3,?4,?5,?6,?2)
            ON CONFLICT(provider) DO UPDATE SET
                enabled=1, last_attempt_unix_ms=excluded.last_attempt_unix_ms,
                backoff_until_unix_ms=excluded.backoff_until_unix_ms,
                last_error=excluded.last_error,
                supported_fields=excluded.supported_fields,
                unsupported_fields=excluded.unsupported_fields,
                updated_at_unix_ms=excluded.updated_at_unix_ms",
            params![
                provider,
                now_unix_ms as i64,
                backoff_until_unix_ms.map(|v| v as i64),
                error,
                supported.join(","),
                unsupported.join(","),
            ],
        )
        .map_err(|_| "AI usage integration failure write failed".to_owned())?;
    Ok(())
}

pub fn record_integration_disabled(
    connection: &Connection,
    provider: &str,
    now_unix_ms: u64,
    supported: &[&str],
    unsupported: &[&str],
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO integration_state (
                provider, enabled, last_attempt_unix_ms, last_success_unix_ms,
                backoff_until_unix_ms, last_error, supported_fields, unsupported_fields,
                updated_at_unix_ms
            ) VALUES (?1,0,NULL,NULL,NULL,NULL,?2,?3,?4)
            ON CONFLICT(provider) DO UPDATE SET
                enabled=0, backoff_until_unix_ms=NULL, last_error=NULL,
                supported_fields=excluded.supported_fields,
                unsupported_fields=excluded.unsupported_fields,
                updated_at_unix_ms=excluded.updated_at_unix_ms",
            params![
                provider,
                supported.join(","),
                unsupported.join(","),
                now_unix_ms as i64
            ],
        )
        .map_err(|_| "AI usage integration disabled write failed".to_owned())?;
    Ok(())
}

pub fn get_meta(connection: &Connection, key: &str) -> Option<String> {
    connection
        .query_row("SELECT value FROM meta WHERE key=?1", params![key], |row| {
            row.get::<_, String>(0)
        })
        .optional()
        .ok()
        .flatten()
}

pub fn set_meta(connection: &Connection, key: &str, value: &str) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )
        .map_err(|_| "AI usage metadata write failed".to_owned())?;
    Ok(())
}

pub fn availability_from_status(value: AiUsageAvailability) -> &'static str {
    match value {
        AiUsageAvailability::Disabled => "disabled",
        AiUsageAvailability::Available => "available",
        AiUsageAvailability::Partial => "partial",
        AiUsageAvailability::Unavailable => "unavailable",
        AiUsageAvailability::Unsupported => "unsupported",
    }
}

fn split_list(value: &str) -> Vec<String> {
    if value.trim().is_empty() {
        Vec::new()
    } else {
        value
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

fn source_kind_str(kind: AiUsageSourceKind) -> &'static str {
    match kind {
        AiUsageSourceKind::AssistantMessage => "assistant_message",
        AiUsageSourceKind::ToolResult => "tool_result",
        AiUsageSourceKind::CompactionSummary => "compaction_summary",
        AiUsageSourceKind::BranchSummary => "branch_summary",
    }
}

fn parse_source_kind(value: &str) -> Result<AiUsageSourceKind, String> {
    match value {
        "assistant_message" => Ok(AiUsageSourceKind::AssistantMessage),
        "tool_result" => Ok(AiUsageSourceKind::ToolResult),
        "compaction_summary" => Ok(AiUsageSourceKind::CompactionSummary),
        "branch_summary" => Ok(AiUsageSourceKind::BranchSummary),
        _ => Err("invalid usage source kind".to_owned()),
    }
}

fn cost_basis_str(basis: AiUsageCostBasis) -> &'static str {
    match basis {
        AiUsageCostBasis::CatalogEstimate => "catalog_estimate",
        AiUsageCostBasis::ProviderReported => "provider_reported",
        AiUsageCostBasis::Mixed => "mixed",
        AiUsageCostBasis::Unavailable => "unavailable",
    }
}

fn parse_cost_basis(value: &str) -> Result<AiUsageCostBasis, String> {
    match value {
        "catalog_estimate" => Ok(AiUsageCostBasis::CatalogEstimate),
        "provider_reported" => Ok(AiUsageCostBasis::ProviderReported),
        "mixed" => Ok(AiUsageCostBasis::Mixed),
        "unavailable" => Ok(AiUsageCostBasis::Unavailable),
        _ => Err("invalid cost basis".to_owned()),
    }
}

fn cost_status_str(status: AiUsageCostStatus) -> &'static str {
    match status {
        AiUsageCostStatus::Available => "available",
        AiUsageCostStatus::Partial => "partial",
        AiUsageCostStatus::Unavailable => "unavailable",
    }
}

fn parse_cost_status(value: &str) -> Result<AiUsageCostStatus, String> {
    match value {
        "available" => Ok(AiUsageCostStatus::Available),
        "partial" => Ok(AiUsageCostStatus::Partial),
        "unavailable" => Ok(AiUsageCostStatus::Unavailable),
        _ => Err("invalid cost status".to_owned()),
    }
}

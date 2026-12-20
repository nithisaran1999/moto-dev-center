//! Local Pi usage event ingestion and exact workspace association.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::time::{Duration, Instant};

use moto_dev_center_core::{
    AiUsageCostBasis, AiUsageCostStatus, AiUsageDailyRow, AiUsageEventRecord, AiUsageSourceKind,
    AiUsageWorkspaceMatch, ProjectDiscoverySnapshot,
};
use moto_dev_center_workspace::ai_usage::{build_workspace_association_map, day_for_unix_ms};
use moto_dev_center_workspace::bridge::{BridgeAccess, read_validated_snapshot};
use rusqlite::Connection;

use crate::config::{LocalConfig, WorkspaceBridgeInputConfig};
use crate::store::{cutoff_unix_ms, insert_local_event, load_local_events, set_meta};

const MAX_LOCAL_EVENT_BYTES: usize = 4096;
const MAX_LOCAL_RECORDS_PER_SCAN: usize = 1000;
const LOCAL_SCAN_TIMEOUT: Duration = Duration::from_millis(250);

/// Result of one bounded local input scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalScanOutcome {
    pub scanned: usize,
    pub inserted: usize,
    pub invalid: usize,
    pub truncated: bool,
    pub association_warning: Option<String>,
}

impl LocalScanOutcome {
    #[must_use]
    pub fn partial(&self) -> bool {
        self.invalid > 0 || self.truncated
    }
}

/// Validate production/development Pi local usage input directory.
pub fn validate_local_input_directory(config: &LocalConfig) -> Result<(), String> {
    let dir = config
        .dir
        .as_deref()
        .ok_or_else(|| "local input directory missing".to_owned())?;
    let owner = config
        .owner_uid
        .ok_or_else(|| "local owner UID missing".to_owned())?;
    let group = config
        .group_gid
        .ok_or_else(|| "local group GID missing".to_owned())?;
    moto_dev_center_workspace::ai_usage::validate_group_restricted_directory(
        dir,
        owner,
        group,
        0o750,
        &[],
        None,
    )?;
    Ok(())
}

/// Scan bounded Pi event files and insert deduplicated local events into SQLite.
pub fn ingest_local_events(
    connection: &Connection,
    config: &LocalConfig,
    _now_unix_ms: u64,
) -> Result<LocalScanOutcome, String> {
    validate_local_input_directory(config)?;
    let dir = config.dir.as_deref().expect("validated dir");
    let owner = config.owner_uid.expect("validated owner");
    let group = config.group_gid.expect("validated group");
    let mut outcome = LocalScanOutcome::default();
    let started = Instant::now();
    let mut entries: Vec<(String, std::path::PathBuf)> = fs::read_dir(dir)
        .map_err(|_| "local input directory could not be read".to_owned())?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("usage-") && name.ends_with(".json") {
                Some((name, entry.path()))
            } else {
                None
            }
        })
        .collect();
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    for (_, path) in entries {
        if outcome.scanned >= MAX_LOCAL_RECORDS_PER_SCAN || started.elapsed() > LOCAL_SCAN_TIMEOUT {
            outcome.truncated = true;
            break;
        }
        outcome.scanned += 1;
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => {
                outcome.invalid += 1;
                continue;
            }
        };
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.uid() != owner
            || metadata.gid() != group
            || (metadata.permissions().mode() & 0o7777) != 0o640
            || metadata.len() == 0
            || metadata.len() > MAX_LOCAL_EVENT_BYTES as u64
        {
            outcome.invalid += 1;
            continue;
        }
        let mut options = OpenOptions::new();
        options.read(true).custom_flags(libc::O_NOFOLLOW);
        let Ok(file) = options.open(&path) else {
            outcome.invalid += 1;
            continue;
        };
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        if file
            .take(MAX_LOCAL_EVENT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() > MAX_LOCAL_EVENT_BYTES
        {
            outcome.invalid += 1;
            continue;
        }
        let Ok(event) = serde_json::from_slice::<AiUsageEventRecord>(&bytes) else {
            outcome.invalid += 1;
            continue;
        };
        if event.validate().is_err() {
            outcome.invalid += 1;
            continue;
        }
        match insert_local_event(connection, &event) {
            Ok(true) => outcome.inserted += 1,
            Ok(false) => {}
            Err(_) => {
                outcome.invalid += 1;
            }
        }
    }
    Ok(outcome)
}

/// Read validated workspace metadata snapshot for project/worktree association.
pub fn load_workspace_projects(
    config: &WorkspaceBridgeInputConfig,
) -> Result<Option<ProjectDiscoverySnapshot>, String> {
    let Some(dir) = config.dir.as_deref() else {
        return Ok(None);
    };
    let access = BridgeAccess {
        group_gid: config.group_gid,
        owner_uid: config.owner_uid,
        max_file_bytes: 262_144,
    };
    let snapshot = read_validated_snapshot(dir, &access).map_err(|error| error.to_string())?;
    Ok(snapshot.domains.projects.snapshot)
}

/// Build local UTC daily rows from persisted events and workspace association map.
pub fn build_local_daily(
    connection: &Connection,
    projects: Option<&ProjectDiscoverySnapshot>,
    now_unix_ms: u64,
    retention_days: u32,
) -> Result<Vec<AiUsageDailyRow>, String> {
    let cutoff = cutoff_unix_ms(now_unix_ms, retention_days);
    let events = load_local_events(connection, cutoff)?;
    let associations = projects
        .map(build_workspace_association_map)
        .unwrap_or_default();
    struct Accum {
        day: String,
        source_kind: AiUsageSourceKind,
        provider: Option<String>,
        model: Option<String>,
        workspace_path: String,
        session_key: String,
        match_kind: AiUsageWorkspaceMatch,
        project_name: Option<String>,
        project_path: Option<String>,
        worktree_path: Option<String>,
        branch: Option<String>,
        input: u64,
        output: u64,
        cache_read: u64,
        cache_write: u64,
        reasoning: Option<u64>,
        requests: u64,
        cost_total: Option<u64>,
        cost_available_count: u64,
        cost_unavailable_count: u64,
        basis: AiUsageCostBasis,
    }
    let mut groups: BTreeMap<String, Accum> = BTreeMap::new();
    for event in events {
        let day = day_for_unix_ms(event.occurred_at_unix_ms);
        let association = associations.get(&event.workspace_path);
        let (match_kind, project_name, project_path, worktree_path, branch) = association
            .map_or_else(
                || (AiUsageWorkspaceMatch::Unmatched, None, None, None, None),
                |value| {
                    (
                        value.match_kind,
                        value.project_name.clone(),
                        value.project_path.clone(),
                        value.worktree_path.clone(),
                        value.branch.clone(),
                    )
                },
            );
        let key = format!(
            "{day}\u{0}{}\u{0}{}\u{0}{}\u{0}{}\u{0}{}\u{0}{:?}",
            source_kind_str(event.source_kind),
            event.provider.as_deref().unwrap_or(""),
            event.model.as_deref().unwrap_or(""),
            event.workspace_path,
            event.session_key,
            match_kind
        );
        let entry = groups.entry(key).or_insert_with(|| Accum {
            day: day.clone(),
            source_kind: event.source_kind,
            provider: event.provider.clone(),
            model: event.model.clone(),
            workspace_path: event.workspace_path.clone(),
            session_key: event.session_key.clone(),
            match_kind,
            project_name: project_name.clone(),
            project_path: project_path.clone(),
            worktree_path: worktree_path.clone(),
            branch: branch.clone(),
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            reasoning: None,
            requests: 0,
            cost_total: None,
            cost_available_count: 0,
            cost_unavailable_count: 0,
            basis: AiUsageCostBasis::Unavailable,
        });
        entry.input = entry.input.saturating_add(event.input_tokens);
        entry.output = entry.output.saturating_add(event.output_tokens);
        entry.cache_read = entry.cache_read.saturating_add(event.cache_read_tokens);
        entry.cache_write = entry.cache_write.saturating_add(event.cache_write_tokens);
        if let Some(reasoning) = event.reasoning_tokens {
            entry.reasoning = Some(entry.reasoning.unwrap_or(0).saturating_add(reasoning));
        }
        entry.requests = entry.requests.saturating_add(event.request_count);
        if let Some(cost) = event.cost_nano_usd {
            entry.cost_total = Some(entry.cost_total.unwrap_or(0).saturating_add(cost));
            entry.cost_available_count += 1;
            entry.basis = if entry.cost_available_count == 1 {
                event.cost_basis
            } else {
                moto_dev_center_workspace::ai_usage::merge_cost_basis(
                    entry.basis,
                    AiUsageCostStatus::Available,
                    event.cost_basis,
                    AiUsageCostStatus::Available,
                )
            };
        } else {
            entry.cost_unavailable_count += 1;
        }
    }
    let mut rows = Vec::new();
    for accum in groups.into_values() {
        let total = accum
            .input
            .saturating_add(accum.output)
            .saturating_add(accum.cache_read)
            .saturating_add(accum.cache_write);
        let cost_status = if accum.cost_available_count == 0 {
            AiUsageCostStatus::Unavailable
        } else if accum.cost_unavailable_count > 0 {
            AiUsageCostStatus::Partial
        } else {
            AiUsageCostStatus::Available
        };
        let cost_basis = if accum.cost_available_count == 0 {
            AiUsageCostBasis::Unavailable
        } else {
            accum.basis
        };
        let row = AiUsageDailyRow {
            day: accum.day,
            source_kind: accum.source_kind,
            provider: accum.provider,
            model: accum.model,
            workspace_path: Some(accum.workspace_path),
            session_key: Some(accum.session_key),
            workspace_match: accum.match_kind,
            project_name: accum.project_name,
            project_path: accum.project_path,
            worktree_path: accum.worktree_path,
            branch: accum.branch,
            input_tokens: accum.input,
            output_tokens: accum.output,
            cache_read_tokens: accum.cache_read,
            cache_write_tokens: accum.cache_write,
            reasoning_tokens: accum.reasoning,
            total_tokens: total,
            request_count: accum.requests,
            cost_nano_usd: accum.cost_total,
            cost_status,
            cost_basis,
        };
        if row.validate().is_ok() {
            rows.push(row);
        }
    }
    rows.sort_by(|left, right| {
        left.day
            .cmp(&right.day)
            .then_with(|| source_kind_str(left.source_kind).cmp(source_kind_str(right.source_kind)))
            .then_with(|| left.provider.cmp(&right.provider))
            .then_with(|| left.model.cmp(&right.model))
            .then_with(|| left.workspace_path.cmp(&right.workspace_path))
            .then_with(|| left.session_key.cmp(&right.session_key))
    });
    Ok(rows)
}

/// Run one local sync cycle (ingest, record state, update monitoring start).
pub fn sync_local(
    connection: &Connection,
    config: &LocalConfig,
    workspace_bridge: &WorkspaceBridgeInputConfig,
    now_unix_ms: u64,
) -> Result<LocalScanOutcome, String> {
    let mut outcome = ingest_local_events(connection, config, now_unix_ms)?;
    if outcome.inserted > 0
        && crate::store::get_meta(connection, "local_monitoring_since_unix_ms").is_none()
    {
        set_meta(
            connection,
            "local_monitoring_since_unix_ms",
            &now_unix_ms.to_string(),
        )?;
    }
    match load_workspace_projects(workspace_bridge) {
        Ok(_) => {}
        Err(error) => {
            outcome.association_warning = Some(error);
        }
    }
    set_meta(
        connection,
        "local_partial",
        if outcome.partial() { "true" } else { "false" },
    )?;
    let _ = crate::store::record_integration_success(
        connection,
        moto_dev_center_core::AI_USAGE_INTEGRATION_LOCAL,
        now_unix_ms,
        &[
            "project_attribution",
            "worktree_attribution",
            "session_attribution",
            "daily_tokens",
            "requests",
            "cache_tokens",
            "cost_estimate",
            "model_breakdown",
        ],
        &[],
    );
    Ok(outcome)
}

fn source_kind_str(kind: AiUsageSourceKind) -> &'static str {
    match kind {
        AiUsageSourceKind::AssistantMessage => "assistant_message",
        AiUsageSourceKind::ToolResult => "tool_result",
        AiUsageSourceKind::CompactionSummary => "compaction_summary",
        AiUsageSourceKind::BranchSummary => "branch_summary",
    }
}

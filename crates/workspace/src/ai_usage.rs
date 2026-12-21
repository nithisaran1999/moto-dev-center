//! Shared local AI usage accounting, UTC bucketing, and workspace association helpers.

use std::collections::HashMap;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use moto_dev_center_core::{
    AI_USAGE_SCHEMA_VERSION, AiUsageAvailableFilters, AiUsageBreakdown, AiUsageBucket,
    AiUsageCostBasis, AiUsageCostStatus, AiUsageCostSummary, AiUsageDailyRow, AiUsageEventRecord,
    AiUsageMetrics, AiUsageSummary, AiUsageWorkspaceMatch, ProjectDiscoverySnapshot, validate_day,
};

/// Association data used to attach locally observed usage to discovered projects/worktrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceAssociation {
    /// Exact match kind (project, linked worktree, or unmatched).
    pub match_kind: AiUsageWorkspaceMatch,
    /// Owning project name when matched.
    pub project_name: Option<String>,
    /// Owning project main path when matched.
    pub project_path: Option<String>,
    /// Linked worktree path when matched to a worktree.
    pub worktree_path: Option<String>,
    /// Branch name when matched and not detached.
    pub branch: Option<String>,
}

/// Build exact canonical-path associations from a validated project discovery snapshot.
#[must_use]
pub fn build_workspace_association_map(
    snapshot: &ProjectDiscoverySnapshot,
) -> HashMap<String, WorkspaceAssociation> {
    let mut map = HashMap::new();
    for project in &snapshot.projects {
        map.insert(
            project.path.clone(),
            WorkspaceAssociation {
                match_kind: AiUsageWorkspaceMatch::Project,
                project_name: Some(project.name.clone()),
                project_path: Some(project.path.clone()),
                worktree_path: None,
                branch: project.branch.clone(),
            },
        );
        for worktree in &project.worktrees {
            map.insert(
                worktree.path.clone(),
                WorkspaceAssociation {
                    match_kind: AiUsageWorkspaceMatch::Worktree,
                    project_name: Some(project.name.clone()),
                    project_path: Some(project.path.clone()),
                    worktree_path: Some(worktree.path.clone()),
                    branch: worktree.branch.clone(),
                },
            );
        }
    }
    map
}

/// Convert Pi's USD cost number into bounded integer nano-USD and basis.
#[must_use]
pub fn cost_to_nano_usd(total: f64, total_from_provider: bool) -> (Option<u64>, AiUsageCostBasis) {
    if !total.is_finite() || total < 0.0 {
        return (None, AiUsageCostBasis::Unavailable);
    }
    let scaled = (total * 1_000_000_000.0).round();
    if !scaled.is_finite() || scaled < 0.0 || scaled > 1_000_000_000_000_000_000.0 {
        return (None, AiUsageCostBasis::Unavailable);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let amount = scaled as u64;
    let basis = if total_from_provider {
        AiUsageCostBasis::ProviderReported
    } else {
        AiUsageCostBasis::CatalogEstimate
    };
    (Some(amount), basis)
}

/// Cache hit ratio from summed prompt-side token counters.
#[must_use]
pub fn cache_hit_ratio(input: u64, cache_read: u64, cache_write: u64) -> Option<f64> {
    let denominator = input.saturating_add(cache_read).saturating_add(cache_write);
    if denominator == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    Some(cache_read as f64 / denominator as f64)
}

/// Merge two cost basis values for aggregation.
#[must_use]
pub fn merge_cost_basis(
    left: AiUsageCostBasis,
    left_status: AiUsageCostStatus,
    right: AiUsageCostBasis,
    right_status: AiUsageCostStatus,
) -> AiUsageCostBasis {
    if left_status == AiUsageCostStatus::Unavailable {
        return right;
    }
    if right_status == AiUsageCostStatus::Unavailable {
        return left;
    }
    if left == right {
        return left;
    }
    match (left, right) {
        (AiUsageCostBasis::CatalogEstimate, AiUsageCostBasis::ProviderReported)
        | (AiUsageCostBasis::ProviderReported, AiUsageCostBasis::CatalogEstimate)
        | (AiUsageCostBasis::Mixed, _)
        | (_, AiUsageCostBasis::Mixed) => AiUsageCostBasis::Mixed,
        _ => AiUsageCostBasis::Unavailable,
    }
}

/// Aggregate cost state across rows.
#[must_use]
pub fn aggregate_cost<'a>(
    rows: impl IntoIterator<Item = &'a AiUsageDailyRow>,
) -> AiUsageCostSummary {
    let mut partial_or_unavailable = 0_u64;
    let mut total = 0_u64;
    let mut saw_cost = false;
    let mut basis = AiUsageCostBasis::Unavailable;
    let mut basis_status = AiUsageCostStatus::Unavailable;
    for row in rows {
        match row.cost_status {
            AiUsageCostStatus::Available | AiUsageCostStatus::Partial => {
                if row.cost_status == AiUsageCostStatus::Partial {
                    partial_or_unavailable = partial_or_unavailable.saturating_add(1);
                }
                if let Some(amount) = row.cost_nano_usd {
                    total = total.saturating_add(amount);
                    saw_cost = true;
                }
                basis = merge_cost_basis(basis, basis_status, row.cost_basis, row.cost_status);
                basis_status = AiUsageCostStatus::Available;
            }
            AiUsageCostStatus::Unavailable => {
                partial_or_unavailable = partial_or_unavailable.saturating_add(1);
            }
        }
    }
    if !saw_cost {
        return AiUsageCostSummary::unavailable();
    }
    let status = if partial_or_unavailable == 0 {
        AiUsageCostStatus::Available
    } else {
        AiUsageCostStatus::Partial
    };
    AiUsageCostSummary {
        status,
        basis,
        total_nano_usd: Some(total),
    }
}

/// Aggregate token/request/cost metrics from daily rows.
#[must_use]
pub fn aggregate_metrics<'a>(
    rows: impl IntoIterator<Item = &'a AiUsageDailyRow> + Clone,
) -> AiUsageMetrics {
    let mut input = 0_u64;
    let mut output = 0_u64;
    let mut cache_read = 0_u64;
    let mut cache_write = 0_u64;
    let mut requests = 0_u64;
    for row in rows.clone() {
        input = input.saturating_add(row.input_tokens);
        output = output.saturating_add(row.output_tokens);
        cache_read = cache_read.saturating_add(row.cache_read_tokens);
        cache_write = cache_write.saturating_add(row.cache_write_tokens);
        requests = requests.saturating_add(row.request_count);
    }
    let total_tokens = input
        .saturating_add(output)
        .saturating_add(cache_read)
        .saturating_add(cache_write);
    AiUsageMetrics {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
        total_tokens,
        request_count: requests,
        cache_hit_ratio: cache_hit_ratio(input, cache_read, cache_write),
        cost: aggregate_cost(rows),
    }
}

/// Build a summary from dated local rows filtered by an optional [from, to] day range.
#[must_use]
pub fn summarize_rows(
    rows: &[AiUsageDailyRow],
    from: Option<&str>,
    to: Option<&str>,
) -> AiUsageSummary {
    let filtered: Vec<&AiUsageDailyRow> = rows
        .iter()
        .filter(|row| from.is_none_or(|start| row.day.as_str() >= start))
        .filter(|row| to.is_none_or(|end| row.day.as_str() <= end))
        .collect();
    let metrics = aggregate_metrics(filtered.iter().copied());
    let status = if metrics.cost.status == AiUsageCostStatus::Partial {
        "partial"
    } else {
        "available"
    };
    AiUsageSummary {
        status: status.to_owned(),
        metrics,
    }
}

/// Parse a `YYYY-MM-DD` UTC day into days since Unix epoch.
#[must_use]
pub fn parse_day(day: &str) -> Option<i64> {
    if validate_day(day).is_err() {
        return None;
    }
    let year: i64 = day[0..4].parse().ok()?;
    let month: i64 = day[5..7].parse().ok()?;
    let day_num: i64 = day[8..10].parse().ok()?;
    let epoch = days_from_civil(year, month, day_num);
    let (y, m, d) = civil_from_days(epoch);
    if y != year || m != month || d != day_num {
        return None;
    }
    Some(epoch)
}

/// Format days since Unix epoch as `YYYY-MM-DD`.
#[must_use]
pub fn format_day(epoch_days: i64) -> String {
    let (year, month, day) = civil_from_days(epoch_days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// UTC day string for milliseconds since Unix epoch.
#[must_use]
pub fn day_for_unix_ms(unix_ms: u64) -> String {
    #[allow(clippy::cast_possible_wrap)]
    let days = (unix_ms / 1000) as i64 / 86_400;
    format_day(days)
}

/// UTC day start timestamp in milliseconds.
#[must_use]
pub fn day_start_unix_ms(day: &str) -> Option<u64> {
    let days = parse_day(day)?;
    u64::try_from(days).ok()?.checked_mul(86_400_000)
}

/// Bucket key and label for a day at the requested granularity (`daily`, `weekly`, `monthly`).
#[must_use]
pub fn bucket_for_day(day: &str, period: &str) -> (String, String) {
    let Some(epoch) = parse_day(day) else {
        return (day.to_owned(), day.to_owned());
    };
    match period {
        "weekly" => {
            let weekday = (epoch + 3).rem_euclid(7);
            let monday = epoch - weekday;
            let (iso_year, iso_week) = iso_week_for_day(monday);
            let key = format!("{iso_year:04}-W{iso_week:02}");
            (key, format!("Week of {}", format_day(monday)))
        }
        "monthly" => {
            let (year, month, _) = civil_from_days(epoch);
            let key = format!("{year:04}-{month:02}");
            (key.clone(), key)
        }
        _ => (day.to_owned(), day.to_owned()),
    }
}

fn iso_week_for_day(monday_epoch: i64) -> (i64, i64) {
    let (year, _, _) = civil_from_days(monday_epoch + 3);
    let jan1 = days_from_civil(year, 1, 1);
    let week = (monday_epoch - jan1) / 7 + 1;
    (year, week.clamp(1, 53))
}

/// Group local row metrics into buckets for the requested period.
#[must_use]
pub fn aggregate_buckets(rows: &[AiUsageDailyRow], period: &str) -> Vec<AiUsageBucket> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<String, (String, Vec<&AiUsageDailyRow>)> = BTreeMap::new();
    for row in rows {
        let (key, label) = bucket_for_day(&row.day, period);
        map.entry(key)
            .or_insert_with(|| (label, Vec::new()))
            .1
            .push(row);
    }
    map.into_iter()
        .map(|(bucket_start, (label, bucket_rows))| AiUsageBucket {
            bucket_start,
            label,
            metrics: aggregate_metrics(bucket_rows),
        })
        .collect()
}

/// Build local breakdown rows for a dimension (`model`, `project`, or `worktree`).
#[must_use]
pub fn aggregate_breakdown(rows: &[AiUsageDailyRow], dimension: &str) -> Vec<AiUsageBreakdown> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<String, (AiUsageBreakdown, Vec<&AiUsageDailyRow>)> = BTreeMap::new();
    for row in rows {
        let key = match dimension {
            "model" => format!(
                "{}\u{0}{}",
                row.provider.as_deref().unwrap_or(""),
                row.model.as_deref().unwrap_or("")
            ),
            "project" => format!(
                "{}\u{0}{}\u{0}{}\u{0}{:?}",
                row.project_name.as_deref().unwrap_or(""),
                row.project_path.as_deref().unwrap_or(""),
                row.workspace_path.as_deref().unwrap_or(""),
                row.workspace_match
            ),
            "session" => row.session_key.clone().unwrap_or_default(),
            _ => format!(
                "{}\u{0}{}\u{0}{}",
                row.worktree_path.as_deref().unwrap_or(""),
                row.workspace_path.as_deref().unwrap_or(""),
                row.branch.as_deref().unwrap_or("")
            ),
        };
        map.entry(key)
            .or_insert_with(|| {
                let base = AiUsageBreakdown {
                    provider: if dimension == "model" {
                        row.provider.clone()
                    } else {
                        None
                    },
                    model: if dimension == "model" {
                        row.model.clone()
                    } else {
                        None
                    },
                    project_name: if dimension == "project" {
                        row.project_name.clone()
                    } else {
                        None
                    },
                    project_path: if dimension == "project" {
                        row.project_path.clone()
                    } else {
                        None
                    },
                    worktree_path: if dimension == "project" || dimension == "worktree" {
                        row.worktree_path.clone()
                    } else {
                        None
                    },
                    branch: if dimension == "project" || dimension == "worktree" {
                        row.branch.clone()
                    } else {
                        None
                    },
                    workspace_path: if dimension == "project" || dimension == "worktree" {
                        row.workspace_path.clone()
                    } else {
                        None
                    },
                    workspace_match: if dimension == "project" || dimension == "worktree" {
                        Some(row.workspace_match)
                    } else {
                        None
                    },
                    session_key: if dimension == "session" {
                        row.session_key.clone()
                    } else {
                        None
                    },
                    metrics: aggregate_metrics(Vec::<&AiUsageDailyRow>::new()),
                };
                (base, Vec::new())
            })
            .1
            .push(row);
    }
    map.into_values()
        .map(|(mut base, group)| {
            base.metrics = aggregate_metrics(group);
            base
        })
        .collect()
}

/// Filter local rows by exact query dimensions.
#[must_use]
pub fn filter_rows<'a>(
    rows: &'a [AiUsageDailyRow],
    provider: Option<&str>,
    model: Option<&str>,
    project: Option<&str>,
    worktree: Option<&str>,
    session: Option<&str>,
) -> Vec<&'a AiUsageDailyRow> {
    rows.iter()
        .filter(|row| provider.is_none_or(|value| row.provider.as_deref() == Some(value)))
        .filter(|row| model.is_none_or(|value| row.model.as_deref() == Some(value)))
        .filter(|row| {
            project.is_none_or(|value| {
                row.project_name.as_deref() == Some(value)
                    || row.project_path.as_deref() == Some(value)
            })
        })
        .filter(|row| worktree.is_none_or(|value| row.worktree_path.as_deref() == Some(value)))
        .filter(|row| session.is_none_or(|value| row.session_key.as_deref() == Some(value)))
        .collect()
}

/// Available exact filter values derived from local rows.
#[must_use]
pub fn available_filters(rows: &[AiUsageDailyRow]) -> AiUsageAvailableFilters {
    use std::collections::BTreeSet;
    let mut providers = BTreeSet::new();
    let mut models = BTreeSet::new();
    let mut projects = BTreeSet::new();
    let mut worktrees = BTreeSet::new();
    let mut sessions = BTreeSet::new();
    for row in rows {
        if let Some(value) = &row.provider {
            providers.insert(value.clone());
        }
        if let Some(value) = &row.model {
            models.insert(value.clone());
        }
        if let Some(value) = &row.project_name {
            projects.insert(value.clone());
        }
        if let Some(value) = &row.worktree_path {
            worktrees.insert(value.clone());
        }
        if let Some(value) = &row.session_key {
            sessions.insert(value.clone());
        }
    }
    AiUsageAvailableFilters {
        providers: providers.into_iter().collect(),
        models: models.into_iter().collect(),
        projects: projects.into_iter().collect(),
        worktrees: worktrees.into_iter().collect(),
        sessions: sessions.into_iter().collect(),
    }
}

/// Validate a local usage event before ingestion.
pub fn validate_event(event: &AiUsageEventRecord) -> Result<(), String> {
    event.validate()
}

/// Validate an owner-only local usage input/state directory (default privacy mode).
pub fn validate_usage_directory(
    dir: &Path,
    owner_uid: u32,
    forbidden_roots: &[PathBuf],
    excluded_dir: Option<&Path>,
) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("AI usage directory must be absolute".to_owned());
    }
    if dir.starts_with("/srv/pi") {
        return Err("AI usage directory must not be under /srv/pi".to_owned());
    }
    if let Some(excluded) = excluded_dir {
        if dir == excluded || dir.starts_with(excluded) {
            return Err("AI usage directory must not overlap the bridge directory".to_owned());
        }
    }
    for root in forbidden_roots {
        if dir == root || dir.starts_with(root) {
            return Err(
                "AI usage directory must not be inside a configured project root".to_owned(),
            );
        }
    }
    let metadata = std::fs::symlink_metadata(dir)
        .map_err(|_| "AI usage directory is missing or unreadable".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("AI usage directory must be a real non-symlink directory".to_owned());
    }
    if metadata.uid() != owner_uid {
        return Err("AI usage directory owner does not match publisher user".to_owned());
    }
    if (metadata.permissions().mode() & 0o7777) != 0o700 {
        return Err("AI usage directory must have owner-only mode 0700".to_owned());
    }
    Ok(())
}

/// Validate a restricted group-readable input directory (e.g. production Pi usage spool).
pub fn validate_group_restricted_directory(
    dir: &Path,
    owner_uid: u32,
    group_gid: u32,
    mode: u32,
    forbidden_roots: &[PathBuf],
    excluded_dir: Option<&Path>,
) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("AI usage directory must be absolute".to_owned());
    }
    if dir.starts_with("/srv/pi") {
        return Err("AI usage directory must not be under /srv/pi".to_owned());
    }
    if let Some(excluded) = excluded_dir {
        if dir == excluded || dir.starts_with(excluded) {
            return Err("AI usage directory must not overlap the bridge directory".to_owned());
        }
    }
    for root in forbidden_roots {
        if dir == root || dir.starts_with(root) {
            return Err(
                "AI usage directory must not be inside a configured project root".to_owned(),
            );
        }
    }
    let metadata = std::fs::symlink_metadata(dir)
        .map_err(|_| "AI usage directory is missing or unreadable".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("AI usage directory must be a real non-symlink directory".to_owned());
    }
    if metadata.uid() != owner_uid {
        return Err("AI usage directory owner mismatch".to_owned());
    }
    if metadata.gid() != group_gid {
        return Err("AI usage directory group mismatch".to_owned());
    }
    if (metadata.permissions().mode() & 0o7777) != mode {
        return Err("AI usage directory mode mismatch".to_owned());
    }
    Ok(())
}

/// Convenience marker used by tests to ensure schema constants are exported consistently.
#[must_use]
pub fn schema_version() -> u32 {
    AI_USAGE_SCHEMA_VERSION
}

/// Checked sum helper for local row construction/tests.
#[allow(dead_code)]
pub fn row_totals_checked(
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
) -> Option<u64> {
    input
        .checked_add(output)?
        .checked_add(cache_read)?
        .checked_add(cache_write)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::{
        AiUsageEventRecord, AiUsageSourceKind, CollectionEnvironment, DiscoveredProject,
        ProjectWorktree, RemoteInfo, RemoteProvider, WorkingTreeStatus,
    };

    fn row(
        day: &str,
        provider: &str,
        model: &str,
        input: u64,
        read: u64,
        cost: Option<u64>,
    ) -> AiUsageDailyRow {
        AiUsageDailyRow {
            day: day.to_owned(),
            source_kind: AiUsageSourceKind::AssistantMessage,
            provider: Some(provider.to_owned()),
            model: Some(model.to_owned()),
            workspace_path: Some("/tmp/project".to_owned()),
            session_key: Some("s".repeat(32)),
            workspace_match: AiUsageWorkspaceMatch::Project,
            project_name: Some("project".to_owned()),
            project_path: Some("/tmp/project".to_owned()),
            worktree_path: None,
            branch: Some("main".to_owned()),
            input_tokens: input,
            output_tokens: 10,
            cache_read_tokens: read,
            cache_write_tokens: 5,
            reasoning_tokens: Some(2),
            total_tokens: input + 10 + read + 5,
            request_count: 1,
            cost_nano_usd: cost,
            cost_status: if cost.is_some() {
                AiUsageCostStatus::Available
            } else {
                AiUsageCostStatus::Unavailable
            },
            cost_basis: if cost.is_some() {
                AiUsageCostBasis::CatalogEstimate
            } else {
                AiUsageCostBasis::Unavailable
            },
        }
    }

    #[test]
    fn token_and_cache_accounting_do_not_double_count_subsets() {
        assert_eq!(cache_hit_ratio(100, 50, 50), Some(0.25));
        assert_eq!(cache_hit_ratio(0, 0, 0), None);
        let (amount, basis) = cost_to_nano_usd(0.015, false);
        assert_eq!(amount, Some(15_000_000));
        assert_eq!(basis, AiUsageCostBasis::CatalogEstimate);
        let (amount, basis) = cost_to_nano_usd(0.015, true);
        assert_eq!(amount, Some(15_000_000));
        assert_eq!(basis, AiUsageCostBasis::ProviderReported);
        assert_eq!(
            cost_to_nano_usd(-1.0, false),
            (None, AiUsageCostBasis::Unavailable)
        );
        assert_eq!(
            cost_to_nano_usd(f64::NAN, false),
            (None, AiUsageCostBasis::Unavailable)
        );
    }

    #[test]
    fn day_week_month_buckets_are_utc_and_monday_based() {
        assert_eq!(day_for_unix_ms(0), "1970-01-01");
        assert_eq!(format_day(0), "1970-01-01");
        assert_eq!(parse_day("2024-02-29"), Some(19782));
        assert_eq!(parse_day("2023-02-29"), None);
        let (key, label) = bucket_for_day("2024-01-01", "weekly");
        assert_eq!(key, "2024-W01");
        assert!(label.starts_with("Week of "));
        let (key, _) = bucket_for_day("2024-01-31", "monthly");
        assert_eq!(key, "2024-01");
        let (key, _) = bucket_for_day("2024-01-31", "daily");
        assert_eq!(key, "2024-01-31");
    }

    #[test]
    fn aggregation_sums_tokens_requests_and_cost_status() {
        let rows = vec![
            row("2024-01-01", "anthropic", "m", 100, 50, Some(10)),
            row("2024-01-01", "anthropic", "m", 100, 50, None),
            row("2024-01-02", "openai", "gpt", 20, 0, Some(5)),
        ];
        let summary = summarize_rows(&rows, None, None);
        assert_eq!(summary.metrics.input_tokens, 220);
        assert_eq!(summary.metrics.cache_read_tokens, 100);
        assert_eq!(summary.metrics.request_count, 3);
        assert_eq!(summary.metrics.cost.status, AiUsageCostStatus::Partial);
        assert_eq!(summary.metrics.cost.total_nano_usd, Some(15));
        let buckets = aggregate_buckets(&rows, "daily");
        assert_eq!(buckets.len(), 2);
        let models = aggregate_breakdown(&rows, "model");
        assert_eq!(models.len(), 2);
        let filtered = filter_rows(&rows, Some("openai"), None, None, None, None);
        assert_eq!(filtered.len(), 1);
        let filters = available_filters(&rows);
        assert_eq!(filters.providers, vec!["anthropic", "openai"]);
    }

    #[test]
    fn exact_project_and_worktree_association_is_reused() {
        let snapshot = ProjectDiscoverySnapshot {
            collected_at_unix_ms: 1,
            environment: CollectionEnvironment::Host,
            projects: vec![DiscoveredProject {
                name: "demo".to_owned(),
                path: "/tmp/demo".to_owned(),
                branch: Some("main".to_owned()),
                detached_head: false,
                head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                working_tree: WorkingTreeStatus {
                    clean: true,
                    staged: 0,
                    unstaged: 0,
                    untracked: 0,
                    conflicted: 0,
                    has_conflicts: false,
                },
                remote: RemoteInfo {
                    provider: RemoteProvider::Github,
                    sanitized_url: None,
                },
                worktrees: vec![ProjectWorktree {
                    path: "/tmp/demo-wt".to_owned(),
                    branch: Some("feature".to_owned()),
                    detached_head: false,
                    head_commit: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
                    working_tree: WorkingTreeStatus {
                        clean: true,
                        staged: 0,
                        unstaged: 0,
                        untracked: 0,
                        conflicted: 0,
                        has_conflicts: false,
                    },
                    lifecycle: None,
                }],
            }],
            truncated: false,
        };
        let map = build_workspace_association_map(&snapshot);
        assert_eq!(
            map.get("/tmp/demo").map(|value| value.match_kind),
            Some(AiUsageWorkspaceMatch::Project)
        );
        assert_eq!(
            map.get("/tmp/demo-wt")
                .map(|value| value.worktree_path.clone()),
            Some(Some("/tmp/demo-wt".to_owned()))
        );
        assert!(!map.contains_key("/tmp/other"));
    }

    #[test]
    fn validation_helpers_accept_clean_event_and_checked_totals() {
        let event = AiUsageEventRecord {
            schema_version: 1,
            event_id: "b".repeat(64),
            agent_type: "pi".to_owned(),
            source_kind: AiUsageSourceKind::AssistantMessage,
            workspace_path: "/tmp/work".to_owned(),
            session_key: "s".repeat(32),
            occurred_at_unix_ms: 1000,
            observed_at_unix_ms: 1100,
            provider: Some("p".to_owned()),
            model: Some("m".to_owned()),
            input_tokens: 1,
            output_tokens: 2,
            cache_read_tokens: 3,
            cache_write_tokens: 4,
            reasoning_tokens: None,
            cost_nano_usd: None,
            cost_basis: AiUsageCostBasis::Unavailable,
            request_count: 1,
        };
        assert!(validate_event(&event).is_ok());
        assert_eq!(schema_version(), 1);
        assert_eq!(row_totals_checked(1, 2, 3, 4), Some(10));
    }
}

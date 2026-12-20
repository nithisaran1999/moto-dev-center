//! API-side cache, query validation, and scope-separated hybrid AI usage responses.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::http::StatusCode;
use moto_dev_center_core::{
    AI_USAGE_COVERAGE, AiUsageAccountUsageSection, AiUsageAvailability, AiUsageBreakdown,
    AiUsageBridgeFile, AiUsageCostBasis, AiUsageCostStatus, AiUsageCostSummary,
    AiUsageMetadataStatus, AiUsageMetrics, AiUsagePeriod, AiUsageProjectUsageResponse,
    AiUsageQueryEcho, AiUsageStatusResponse, AiUsageSubscriptionCharges,
    AiUsageSubscriptionsSection, AiUsageSummary, CollectorConnectivity, SnapshotFreshness,
};
use moto_dev_center_workspace::ai_usage::{
    aggregate_breakdown, aggregate_buckets, available_filters, day_for_unix_ms, filter_rows,
    format_day, parse_day, summarize_rows,
};
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::collector::CollectorClient;

#[derive(Debug, Default)]
struct AiUsageCacheState {
    connected: bool,
    last_attempt_at: Option<SystemTime>,
    last_success_at: Option<SystemTime>,
    last_error: Option<String>,
    snapshot: Option<AiUsageBridgeFile>,
    metadata: Option<AiUsageMetadataStatus>,
}

/// Shared in-memory cache of the latest collector hybrid AI usage snapshot.
#[derive(Debug, Clone)]
pub struct AiUsageCache {
    inner: Arc<RwLock<AiUsageCacheState>>,
    stale_after: Duration,
}

impl AiUsageCache {
    #[must_use]
    pub fn new(stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(RwLock::new(AiUsageCacheState::default())),
            stale_after,
        }
    }

    #[must_use]
    pub fn stale_after(&self) -> Duration {
        self.stale_after
    }

    pub async fn record_success_with_metadata_at(
        &self,
        snapshot: Option<AiUsageBridgeFile>,
        metadata: Option<AiUsageMetadataStatus>,
        now: SystemTime,
    ) {
        let mut state = self.inner.write().await;
        state.connected = true;
        state.last_attempt_at = Some(now);
        state.last_success_at = Some(now);
        state.last_error = None;
        state.snapshot = snapshot;
        state.metadata = metadata;
    }

    pub async fn record_failure_at(&self, error: impl Into<String>, now: SystemTime) {
        let mut state = self.inner.write().await;
        state.connected = false;
        state.last_attempt_at = Some(now);
        state.last_error = Some(error.into());
    }

    pub async fn status_for_query(
        &self,
        query: AiUsageQuery,
        now: SystemTime,
    ) -> AiUsageStatusResponse {
        let state = self.inner.read().await;
        let (freshness, snapshot_age_seconds) = match (&state.snapshot, state.last_success_at) {
            (Some(_), Some(last_success)) => {
                let age = now.duration_since(last_success).unwrap_or(Duration::ZERO);
                let freshness = if age <= self.stale_after {
                    SnapshotFreshness::Fresh
                } else {
                    SnapshotFreshness::Stale
                };
                (freshness, Some(age.as_secs()))
            }
            _ => (SnapshotFreshness::Unavailable, None),
        };
        let metadata = state
            .metadata
            .clone()
            .unwrap_or_else(AiUsageMetadataStatus::disabled);
        let now_unix_ms = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_millis() as u64);
        build_response(
            CollectorConnectivity {
                connected: state.connected,
                last_attempt_unix_ms: state.last_attempt_at.and_then(unix_ms),
                last_success_unix_ms: state.last_success_at.and_then(unix_ms),
                last_error: state.last_error.clone(),
            },
            freshness,
            snapshot_age_seconds,
            metadata,
            state.snapshot.as_ref(),
            &query,
            now_unix_ms,
        )
    }
}

/// Validated query for `GET /api/ai-usage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiUsageQuery {
    pub period: AiUsagePeriod,
    pub from: Option<String>,
    pub to: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub project: Option<String>,
    pub worktree: Option<String>,
    pub session: Option<String>,
}

impl Default for AiUsageQuery {
    fn default() -> Self {
        Self {
            period: AiUsagePeriod::Daily,
            from: None,
            to: None,
            provider: None,
            model: None,
            project: None,
            worktree: None,
            session: None,
        }
    }
}

impl AiUsageQuery {
    pub fn from_params(params: &HashMap<String, String>) -> Result<Self, String> {
        for key in params.keys() {
            if !matches!(
                key.as_str(),
                "period"
                    | "from"
                    | "to"
                    | "provider"
                    | "model"
                    | "project"
                    | "worktree"
                    | "session"
            ) {
                return Err(format!("unsupported query parameter {key:?}"));
            }
        }
        let period = match params.get("period").map(String::as_str).unwrap_or("daily") {
            "daily" => AiUsagePeriod::Daily,
            "weekly" => AiUsagePeriod::Weekly,
            "monthly" => AiUsagePeriod::Monthly,
            other => return Err(format!("invalid period {other:?}")),
        };
        let from = parse_optional_day(params.get("from"), "from")?;
        let to = parse_optional_day(params.get("to"), "to")?;
        if let (Some(from), Some(to)) = (&from, &to) {
            let from_days = parse_day(from).ok_or_else(|| "invalid from date".to_owned())?;
            let to_days = parse_day(to).ok_or_else(|| "invalid to date".to_owned())?;
            if from_days > to_days {
                return Err("from date must not be after to date".to_owned());
            }
            if to_days - from_days > 3660 {
                return Err("requested date range exceeds 3660 days".to_owned());
            }
        }
        Ok(Self {
            period,
            from,
            to,
            provider: validate_filter(params.get("provider"), "provider")?,
            model: validate_filter(params.get("model"), "model")?,
            project: validate_filter(params.get("project"), "project")?,
            worktree: validate_filter(params.get("worktree"), "worktree")?,
            session: validate_filter(params.get("session"), "session")?,
        })
    }

    fn echo(&self) -> AiUsageQueryEcho {
        AiUsageQueryEcho {
            period: self.period,
            from: self.from.clone(),
            to: self.to.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            project: self.project.clone(),
            worktree: self.worktree.clone(),
            session: self.session.clone(),
        }
    }

    fn period_str(&self) -> &'static str {
        match self.period {
            AiUsagePeriod::Daily => "daily",
            AiUsagePeriod::Weekly => "weekly",
            AiUsagePeriod::Monthly => "monthly",
        }
    }
}

pub fn parse_query(
    params: HashMap<String, String>,
) -> Result<AiUsageQuery, (StatusCode, Json<serde_json::Value>)> {
    AiUsageQuery::from_params(&params).map_err(|message| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "invalid_query", "message": message})),
        )
    })
}

fn parse_optional_day(value: Option<&String>, name: &str) -> Result<Option<String>, String> {
    match value {
        None => Ok(None),
        Some(raw) => {
            if raw.len() > 32 || raw.chars().any(char::is_control) || parse_day(raw).is_none() {
                return Err(format!("invalid {name} date"));
            }
            Ok(Some(raw.clone()))
        }
    }
}

fn validate_filter(value: Option<&String>, name: &str) -> Result<Option<String>, String> {
    match value {
        None => Ok(None),
        Some(raw) => {
            if raw.is_empty()
                || raw.len() > 512
                || raw.chars().any(|character| character.is_control())
            {
                return Err(format!("invalid {name} filter"));
            }
            Ok(Some(raw.clone()))
        }
    }
}

fn build_response(
    collector: CollectorConnectivity,
    freshness: SnapshotFreshness,
    snapshot_age_seconds: Option<u64>,
    metadata: AiUsageMetadataStatus,
    snapshot: Option<&AiUsageBridgeFile>,
    query: &AiUsageQuery,
    now_unix_ms: u64,
) -> AiUsageStatusResponse {
    let mut warnings = Vec::new();
    if metadata.availability == AiUsageAvailability::Disabled {
        warnings.push("AI usage monitoring is disabled by opt-in configuration".to_owned());
    } else if metadata.availability == AiUsageAvailability::Unavailable {
        warnings.push("AI usage monitoring is unavailable; values are not zero usage".to_owned());
    }
    if let Some(error) = &metadata.error {
        warnings.push(error.clone());
    }
    if metadata.history_truncated {
        warnings.push("AI usage history is truncated to fit publication bounds".to_owned());
    }
    let Some(file) = snapshot else {
        let project_availability = metadata.availability;
        return AiUsageStatusResponse {
            collector,
            freshness,
            snapshot_age_seconds,
            metadata,
            query: query.echo(),
            subscriptions: AiUsageSubscriptionsSection {
                providers: Vec::new(),
            },
            account_usage: AiUsageAccountUsageSection {
                providers: Vec::new(),
            },
            project_usage: empty_project_usage(project_availability),
            integrations: Vec::new(),
            subscription_charges: AiUsageSubscriptionCharges::unavailable(),
            warnings,
        };
    };
    let subscriptions = file.subscriptions.clone();
    let mut account_usage = file.account_usage.clone();
    for provider in &mut account_usage.providers {
        let supports_dimensions = provider
            .daily
            .iter()
            .any(|row| row.provider_name.is_some() || row.model.is_some());
        if !supports_dimensions && (query.provider.is_some() || query.model.is_some()) {
            warnings.push(format!(
                "provider/model filters do not apply to {} account-wide usage",
                provider.provider
            ));
        }
        provider.daily.retain(|row| {
            let day_ok = query
                .from
                .as_deref()
                .is_none_or(|start| row.day.as_str() >= start)
                && query
                    .to
                    .as_deref()
                    .is_none_or(|end| row.day.as_str() <= end);
            if !day_ok {
                return false;
            }
            if supports_dimensions {
                query
                    .provider
                    .as_deref()
                    .is_none_or(|value| row.provider_name.as_deref() == Some(value))
                    && query
                        .model
                        .as_deref()
                        .is_none_or(|value| row.model.as_deref() == Some(value))
            } else {
                true
            }
        });
    }
    let project_usage = build_project_usage(
        &file.project_usage,
        metadata.availability,
        metadata.history_truncated,
        query,
        now_unix_ms,
        &mut warnings,
    );
    let mut warnings_final = warnings;
    if file
        .project_usage
        .history_start_date
        .as_deref()
        .is_some_and(|start| query.from.as_deref().is_some_and(|from| from < start))
        || file
            .project_usage
            .history_end_date
            .as_deref()
            .is_some_and(|end| query.to.as_deref().is_some_and(|to| to > end))
    {
        warnings_final.push(
            "selected range extends beyond published project usage history; results are partial"
                .to_owned(),
        );
    }
    AiUsageStatusResponse {
        collector,
        freshness,
        snapshot_age_seconds,
        metadata,
        query: query.echo(),
        subscriptions,
        account_usage,
        project_usage,
        integrations: file.integrations.clone(),
        subscription_charges: AiUsageSubscriptionCharges::unavailable(),
        warnings: warnings_final,
    }
}

fn empty_project_usage(availability: AiUsageAvailability) -> AiUsageProjectUsageResponse {
    AiUsageProjectUsageResponse {
        availability,
        coverage: AI_USAGE_COVERAGE.to_owned(),
        summary: None,
        buckets: Vec::new(),
        models: Vec::new(),
        projects: Vec::new(),
        worktrees: Vec::new(),
        sessions: Vec::new(),
        available_filters: moto_dev_center_core::AiUsageAvailableFilters {
            providers: Vec::new(),
            models: Vec::new(),
            projects: Vec::new(),
            worktrees: Vec::new(),
            sessions: Vec::new(),
        },
    }
}

fn build_project_usage(
    local: &moto_dev_center_core::AiUsageProjectUsageSection,
    metadata_availability: AiUsageAvailability,
    metadata_history_truncated: bool,
    query: &AiUsageQuery,
    now_unix_ms: u64,
    warnings: &mut Vec<String>,
) -> AiUsageProjectUsageResponse {
    let mut availability = local.availability;
    if availability == AiUsageAvailability::Available
        && metadata_availability == AiUsageAvailability::Partial
    {
        availability = AiUsageAvailability::Partial;
    }
    if matches!(
        availability,
        AiUsageAvailability::Disabled | AiUsageAvailability::Unavailable
    ) {
        return empty_project_usage(availability);
    }
    let filters = available_filters(&local.daily);
    let default_to = local
        .history_end_date
        .clone()
        .unwrap_or_else(|| day_for_unix_ms(now_unix_ms));
    let default_to_days = parse_day(&default_to).unwrap_or(0);
    let default_from = format_day(default_to_days - 29);
    let from = query.from.clone().unwrap_or(default_from);
    let to = query.to.clone().unwrap_or_else(|| {
        let today = day_for_unix_ms(now_unix_ms);
        let today_days = parse_day(&today).unwrap_or(default_to_days);
        if today_days < default_to_days {
            default_to.clone()
        } else {
            today
        }
    });
    let filtered: Vec<_> = filter_rows(
        &local.daily,
        query.provider.as_deref(),
        query.model.as_deref(),
        query.project.as_deref(),
        query.worktree.as_deref(),
        query.session.as_deref(),
    )
    .into_iter()
    .filter(|row| row.day.as_str() >= from.as_str() && row.day.as_str() <= to.as_str())
    .cloned()
    .collect();
    let mut summary = if filtered.is_empty() {
        zero_summary()
    } else {
        summarize_rows(&filtered, None, None)
    };
    if local.availability == AiUsageAvailability::Partial
        || local.truncated
        || local.history_truncated
        || metadata_history_truncated
    {
        summary.status = "partial".to_owned();
    }
    if local.error.is_some() {
        warnings.push(format!(
            "local project usage is partial/unmatched: {}",
            local.error.clone().unwrap_or_default()
        ));
    }
    AiUsageProjectUsageResponse {
        availability,
        coverage: local.coverage.clone(),
        summary: Some(summary),
        buckets: aggregate_buckets(&filtered, query.period_str()),
        models: aggregate_breakdown(&filtered, "model"),
        projects: aggregate_breakdown(&filtered, "project"),
        worktrees: aggregate_breakdown(&filtered, "worktree"),
        sessions: aggregate_breakdown(&filtered, "session"),
        available_filters: filters,
    }
}

fn zero_summary() -> AiUsageSummary {
    AiUsageSummary {
        status: "available".to_owned(),
        metrics: AiUsageMetrics {
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            total_tokens: 0,
            request_count: 0,
            cache_hit_ratio: None,
            cost: AiUsageCostSummary {
                status: AiUsageCostStatus::Available,
                basis: AiUsageCostBasis::Unavailable,
                total_nano_usd: Some(0),
            },
        },
    }
}

pub async fn refresh_ai_usage_once(client: &CollectorClient, cache: &AiUsageCache) {
    let result = client.fetch_ai_usage_with_status().await;
    let now = SystemTime::now();
    match result {
        Ok(domain) => {
            if domain.snapshot.is_none() && domain.ai_usage_metadata.is_none() {
                cache
                    .record_failure_at("AI usage metadata unavailable", now)
                    .await;
                return;
            }
            cache
                .record_success_with_metadata_at(domain.snapshot, domain.ai_usage_metadata, now)
                .await;
        }
        Err(error) => {
            tracing::warn!(error = %error, "collector AI usage refresh failed");
            cache.record_failure_at(error.to_string(), now).await;
        }
    }
}

pub fn spawn_ai_usage_refresh_task(
    client: CollectorClient,
    cache: AiUsageCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_ai_usage_once(&client, &cache).await;
            tokio::time::sleep(interval).await;
        }
    })
}

fn unix_ms(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

#[allow(dead_code)]
fn _breakdown_type(_value: Option<AiUsageBreakdown>) {}

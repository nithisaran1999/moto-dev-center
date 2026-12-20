//! Snapshot assembly, scope separation, bounded trimming, and atomic publication.

use moto_dev_center_core::{
    AI_USAGE_BRIDGE_SCHEMA_VERSION, AI_USAGE_BUCKET_TIMEZONE, AI_USAGE_COVERAGE,
    AI_USAGE_INTEGRATION_LOCAL, AI_USAGE_PROVIDER_CODEX, AI_USAGE_PROVIDER_OPENCODE,
    AiUsageAccountProvider, AiUsageAccountUsageSection, AiUsageAvailability, AiUsageBridgeFile,
    AiUsageIntegration, AiUsageMetadataStatus, AiUsageProjectUsageSection,
    AiUsageSubscriptionProvider, AiUsageSubscriptionsSection, SnapshotFreshness,
};
use moto_dev_center_workspace::bridge::effective_uid;
use moto_dev_center_workspace::detect_current_environment;
use rusqlite::Connection;

use crate::config::Config;
use crate::local::{build_local_daily, load_workspace_projects};
use crate::store::{
    IntegrationRecord, get_meta, load_account_daily, load_account_summary, load_meters, load_state,
};

const OPENCODE_SUPPORTED: &[&str] = &[
    "limits",
    "daily_tokens",
    "requests",
    "cache_tokens",
    "provider_model",
    "cost",
];
const CODEX_SUPPORTED: &[&str] = &["limits", "daily_tokens", "lifetime_summary"];
const CODEX_UNSUPPORTED: &[&str] = &[
    "provider_model_breakdown",
    "requests",
    "cache_tokens",
    "reported_cost",
];
const LOCAL_SUPPORTED: &[&str] = &[
    "project_attribution",
    "worktree_attribution",
    "session_attribution",
    "daily_tokens",
    "requests",
    "cache_tokens",
    "cost_estimate",
    "model_breakdown",
];

/// Build one complete bounded bridge snapshot from persistent state.
pub fn build_snapshot(
    config: &Config,
    connection: &Connection,
    sequence: u64,
    now_unix_ms: u64,
) -> Result<AiUsageBridgeFile, String> {
    let meters = load_meters(connection)?;
    let account_daily = load_account_daily(connection)?;
    let opencode_state = load_state(connection, AI_USAGE_PROVIDER_OPENCODE)?;
    let codex_state = load_state(connection, AI_USAGE_PROVIDER_CODEX)?;
    let local_state = load_state(connection, AI_USAGE_INTEGRATION_LOCAL)?;

    let opencode_integration = integration(
        AI_USAGE_PROVIDER_OPENCODE,
        config.opencode.enabled,
        opencode_state.clone(),
        OPENCODE_SUPPORTED,
        &[],
        config.opencode.meter_interval,
        now_unix_ms,
    );
    let codex_integration = integration(
        AI_USAGE_PROVIDER_CODEX,
        config.codex.enabled,
        codex_state.clone(),
        CODEX_SUPPORTED,
        CODEX_UNSUPPORTED,
        config.codex.poll_interval,
        now_unix_ms,
    );
    let local_integration = integration(
        AI_USAGE_INTEGRATION_LOCAL,
        config.local.enabled,
        local_state.clone(),
        LOCAL_SUPPORTED,
        &[],
        config.local.interval,
        now_unix_ms,
    );

    let mut subscription_providers = Vec::new();
    for (provider, enabled, state, interval, unsupported) in [
        (
            AI_USAGE_PROVIDER_OPENCODE,
            config.opencode.enabled,
            opencode_state.as_ref(),
            config.opencode.meter_interval,
            Vec::<String>::new(),
        ),
        (
            AI_USAGE_PROVIDER_CODEX,
            config.codex.enabled,
            codex_state.as_ref(),
            config.codex.poll_interval,
            CODEX_UNSUPPORTED.iter().map(|v| (*v).to_owned()).collect(),
        ),
    ] {
        let mut windows = Vec::new();
        let mut plan = None;
        if enabled {
            if let Some((_, meter_plan, meter_windows)) =
                meters.iter().find(|(id, _, _)| id == provider)
            {
                plan = meter_plan.clone();
                windows = meter_windows
                    .iter()
                    .map(|(_, _, _, window)| window.clone())
                    .collect();
            }
        }
        let mut availability = state_availability(enabled, state, interval, now_unix_ms);
        if availability == AiUsageAvailability::Available && windows.is_empty() && enabled {
            availability = AiUsageAvailability::Unavailable;
        }
        let freshness = freshness_for(
            enabled,
            availability,
            state.and_then(|value| value.last_success_unix_ms),
            now_unix_ms,
            interval,
        );
        subscription_providers.push(AiUsageSubscriptionProvider {
            provider: provider.to_owned(),
            enabled,
            availability,
            freshness,
            last_sync_unix_ms: state.and_then(|value| value.last_success_unix_ms),
            plan,
            windows,
            unsupported_fields: unsupported,
            error: if enabled {
                state
                    .and_then(|value| value.last_error.clone())
                    .or_else(|| {
                        (availability == AiUsageAvailability::Unavailable)
                            .then(|| "subscription limits are not available yet".to_owned())
                    })
            } else {
                None
            },
        });
    }

    let mut account_providers = Vec::new();
    for (provider, enabled, state, interval, default_supported, default_unsupported) in [
        (
            AI_USAGE_PROVIDER_OPENCODE,
            config.opencode.enabled,
            opencode_state.as_ref(),
            config.opencode.export_interval,
            OPENCODE_SUPPORTED.to_vec(),
            Vec::<String>::new(),
        ),
        (
            AI_USAGE_PROVIDER_CODEX,
            config.codex.enabled,
            codex_state.as_ref(),
            config.codex.poll_interval,
            CODEX_SUPPORTED.to_vec(),
            CODEX_UNSUPPORTED.iter().map(|v| (*v).to_owned()).collect(),
        ),
    ] {
        let supported = state
            .map(|value| value.supported_fields.clone())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                default_supported
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect()
            });
        let mut unsupported = state
            .map(|value| value.unsupported_fields.clone())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                default_unsupported
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect()
            });
        if !enabled {
            unsupported.clear();
        }
        let mut availability = state_availability(enabled, state, interval, now_unix_ms);
        if enabled && unsupported.iter().any(|field| field == "account_usage") {
            availability = AiUsageAvailability::Unsupported;
        }
        let daily = if enabled {
            account_daily
                .iter()
                .find(|(id, _)| id == provider)
                .map(|(_, rows)| rows.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let summary = if enabled && provider == AI_USAGE_PROVIDER_CODEX {
            load_account_summary(connection, provider)?
        } else {
            None
        };
        let freshness = freshness_for(
            enabled,
            availability,
            state.and_then(|value| value.last_success_unix_ms),
            now_unix_ms,
            interval,
        );
        account_providers.push(AiUsageAccountProvider {
            provider: provider.to_owned(),
            enabled,
            availability,
            freshness,
            last_sync_unix_ms: state.and_then(|value| value.last_success_unix_ms),
            daily,
            summary,
            supported_fields: supported,
            unsupported_fields: unsupported,
            error: if enabled {
                state.and_then(|value| value.last_error.clone())
            } else {
                None
            },
        });
    }

    let project_usage = build_project_usage(
        config,
        connection,
        local_state.as_ref(),
        local_integration.status,
        local_integration.freshness,
        now_unix_ms,
    )?;
    let mut file = AiUsageBridgeFile {
        schema_version: AI_USAGE_BRIDGE_SCHEMA_VERSION,
        publisher_version: env!("CARGO_PKG_VERSION").to_owned(),
        sequence,
        published_at_unix_ms: now_unix_ms,
        collected_at_unix_ms: now_unix_ms,
        environment: detect_current_environment(),
        retention_days: config.retention_days,
        bucket_timezone: AI_USAGE_BUCKET_TIMEZONE.to_owned(),
        coverage: AI_USAGE_COVERAGE.to_owned(),
        subscriptions: AiUsageSubscriptionsSection {
            providers: subscription_providers,
        },
        account_usage: AiUsageAccountUsageSection {
            providers: account_providers,
        },
        project_usage,
        integrations: vec![opencode_integration, codex_integration, local_integration],
        truncated: false,
        error: None,
    };
    trim_to_max(&mut file, config.max_snapshot_bytes)?;
    file.validate()?;
    Ok(file)
}

fn build_project_usage(
    config: &Config,
    connection: &Connection,
    state: Option<&IntegrationRecord>,
    integration_availability: AiUsageAvailability,
    integration_freshness: SnapshotFreshness,
    now_unix_ms: u64,
) -> Result<AiUsageProjectUsageSection, String> {
    if !config.local.enabled {
        return Ok(AiUsageProjectUsageSection {
            availability: AiUsageAvailability::Disabled,
            freshness: SnapshotFreshness::Unavailable,
            coverage: AI_USAGE_COVERAGE.to_owned(),
            monitoring_since_unix_ms: None,
            history_start_date: None,
            history_end_date: None,
            history_truncated: false,
            daily: Vec::new(),
            truncated: false,
            error: None,
        });
    }
    let workspace_projects = load_workspace_projects(&config.workspace_bridge).unwrap_or_default();
    let association_warning =
        if config.workspace_bridge.dir.is_some() && workspace_projects.is_none() {
            Some(
                "workspace metadata snapshot unavailable; local usage is reported as unmatched"
                    .to_owned(),
            )
        } else {
            None
        };
    let daily = build_local_daily(
        connection,
        workspace_projects.as_ref(),
        now_unix_ms,
        config.retention_days,
    )?;
    let local_partial = get_meta(connection, "local_partial").is_some_and(|value| value == "true");
    let mut availability = integration_availability;
    if availability == AiUsageAvailability::Available
        && (local_partial || association_warning.is_some())
    {
        availability = AiUsageAvailability::Partial;
    }
    let error = state
        .and_then(|value| value.last_error.clone())
        .or(association_warning);
    Ok(AiUsageProjectUsageSection {
        availability,
        freshness: if availability == AiUsageAvailability::Unavailable {
            SnapshotFreshness::Unavailable
        } else {
            integration_freshness
        },
        coverage: AI_USAGE_COVERAGE.to_owned(),
        monitoring_since_unix_ms: get_meta(connection, "local_monitoring_since_unix_ms")
            .and_then(|value| value.parse::<u64>().ok()),
        history_start_date: daily.first().map(|row| row.day.clone()),
        history_end_date: daily.last().map(|row| row.day.clone()),
        history_truncated: false,
        daily,
        truncated: local_partial,
        error,
    })
}

fn integration(
    id: &str,
    enabled: bool,
    state: Option<IntegrationRecord>,
    default_supported: &[&str],
    default_unsupported: &[&str],
    interval: std::time::Duration,
    now_unix_ms: u64,
) -> AiUsageIntegration {
    if !enabled {
        return AiUsageIntegration {
            id: id.to_owned(),
            enabled: false,
            status: AiUsageAvailability::Disabled,
            freshness: SnapshotFreshness::Unavailable,
            last_attempt_unix_ms: state.as_ref().and_then(|value| value.last_attempt_unix_ms),
            last_success_unix_ms: state.as_ref().and_then(|value| value.last_success_unix_ms),
            backoff_until_unix_ms: None,
            supported_fields: default_supported.iter().map(|v| (*v).to_owned()).collect(),
            unsupported_fields: default_unsupported
                .iter()
                .map(|v| (*v).to_owned())
                .collect(),
            error: None,
        };
    }
    let status = state_availability(true, state.as_ref(), interval, now_unix_ms);
    let supported = state
        .as_ref()
        .map(|value| value.supported_fields.clone())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_supported.iter().map(|v| (*v).to_owned()).collect());
    let unsupported = state
        .as_ref()
        .map(|value| value.unsupported_fields.clone())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            default_unsupported
                .iter()
                .map(|v| (*v).to_owned())
                .collect()
        });
    let freshness = freshness_for(
        true,
        status,
        state.as_ref().and_then(|value| value.last_success_unix_ms),
        now_unix_ms,
        interval,
    );
    AiUsageIntegration {
        id: id.to_owned(),
        enabled: true,
        status,
        freshness,
        last_attempt_unix_ms: state.as_ref().and_then(|value| value.last_attempt_unix_ms),
        last_success_unix_ms: state.as_ref().and_then(|value| value.last_success_unix_ms),
        backoff_until_unix_ms: state.as_ref().and_then(|value| value.backoff_until_unix_ms),
        supported_fields: supported,
        unsupported_fields: unsupported,
        error: state.and_then(|value| value.last_error),
    }
}

fn state_availability(
    enabled: bool,
    state: Option<&IntegrationRecord>,
    interval: std::time::Duration,
    now_unix_ms: u64,
) -> AiUsageAvailability {
    if !enabled {
        return AiUsageAvailability::Disabled;
    }
    let Some(state) = state else {
        return AiUsageAvailability::Unavailable;
    };
    if state.last_error.is_some() {
        if state.last_success_unix_ms.is_some() {
            return AiUsageAvailability::Partial;
        }
        return AiUsageAvailability::Unavailable;
    }
    if state.last_success_unix_ms.is_none() {
        return AiUsageAvailability::Unavailable;
    }
    let max_age_ms = u64::try_from(interval.as_millis())
        .unwrap_or(u64::MAX)
        .saturating_mul(3)
        .max(300_000);
    let age = now_unix_ms.saturating_sub(state.last_success_unix_ms.unwrap_or(0));
    if age > max_age_ms {
        AiUsageAvailability::Partial
    } else {
        AiUsageAvailability::Available
    }
}

fn freshness_for(
    enabled: bool,
    availability: AiUsageAvailability,
    last_success: Option<u64>,
    now_unix_ms: u64,
    interval: std::time::Duration,
) -> SnapshotFreshness {
    if !enabled
        || matches!(
            availability,
            AiUsageAvailability::Disabled | AiUsageAvailability::Unavailable
        )
    {
        return SnapshotFreshness::Unavailable;
    }
    let Some(last_success) = last_success else {
        return SnapshotFreshness::Unavailable;
    };
    let max_age_ms = u64::try_from(interval.as_millis())
        .unwrap_or(u64::MAX)
        .saturating_mul(3)
        .max(300_000);
    if now_unix_ms.saturating_sub(last_success) > max_age_ms {
        SnapshotFreshness::Stale
    } else {
        SnapshotFreshness::Fresh
    }
}

fn serialized_len(file: &AiUsageBridgeFile) -> usize {
    serde_json::to_vec(file).map_or(usize::MAX, |bytes| bytes.len())
}

fn trim_to_max(file: &mut AiUsageBridgeFile, max_bytes: usize) -> Result<(), String> {
    while serialized_len(file) > max_bytes {
        let mut trimmed = false;
        if let Some(oldest) = file.project_usage.daily.first().map(|row| row.day.clone()) {
            file.project_usage.daily.retain(|row| row.day != oldest);
            file.project_usage.history_truncated = true;
            file.project_usage.truncated = true;
            file.project_usage.history_start_date =
                file.project_usage.daily.first().map(|row| row.day.clone());
            file.truncated = true;
            trimmed = true;
        }
        if !trimmed {
            for provider in &mut file.account_usage.providers {
                if let Some(oldest_day) = provider.daily.first().map(|row| row.day.clone()) {
                    provider.daily.retain(|row| row.day != oldest_day);
                    file.truncated = true;
                    trimmed = true;
                    break;
                }
            }
        }
        if !trimmed {
            return Err("AI usage snapshot exceeds configured size bound".to_owned());
        }
    }
    Ok(())
}

/// Build and atomically publish one snapshot.
pub fn publish_once(
    config: &Config,
    connection: &Connection,
    sequence: u64,
    now_unix_ms: u64,
) -> Result<AiUsageBridgeFile, String> {
    let file = build_snapshot(config, connection, sequence, now_unix_ms)?;
    moto_dev_center_workspace::ai_usage_bridge::write_ai_usage_snapshot_atomic(
        &config.metadata_dir,
        &file,
        config.metadata_group_gid,
        effective_uid(),
    )
    .map_err(|error| error.to_string())?;
    Ok(file)
}

/// Build metadata status for tests/diagnostics.
#[must_use]
pub fn metadata_status(
    file: &AiUsageBridgeFile,
    now_unix_ms: u64,
    stale_after: std::time::Duration,
) -> AiUsageMetadataStatus {
    moto_dev_center_workspace::ai_usage_bridge::build_ai_usage_metadata(
        file,
        now_unix_ms,
        stale_after,
    )
}

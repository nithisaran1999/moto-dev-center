use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use moto_dev_center_ai_usage_publisher::config::{Config, effective_uid};
use moto_dev_center_ai_usage_publisher::providers::codex::{
    StdioCodexRpc, record_codex_spawn_failure, sync_codex,
};
use moto_dev_center_ai_usage_publisher::providers::opencode::{
    UreqOpenCodeTransport, sync_opencode_export, sync_opencode_meter,
};
use moto_dev_center_ai_usage_publisher::publish::publish_once;
use moto_dev_center_ai_usage_publisher::store::{
    open_store, prune_expired, record_integration_disabled, record_integration_failure,
    record_integration_success, set_meta,
};
use moto_dev_center_ai_usage_publisher::{local::sync_local, logging};
use moto_dev_center_core::{
    AI_USAGE_INTEGRATION_LOCAL, AI_USAGE_PROVIDER_CODEX, AI_USAGE_PROVIDER_OPENCODE, SERVICE_NAME,
    SERVICE_VERSION,
};

fn version_requested(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn version_line() -> String {
    format!("{} {} (ai-usage-publisher)", SERVICE_NAME, SERVICE_VERSION)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn backoff_delay(
    config: &Config,
    attempt: u32,
    error: &moto_dev_center_ai_usage_publisher::providers::ProviderError,
) -> Duration {
    if let Some(retry_after) = error.retry_after {
        return retry_after
            .min(config.backoff_max)
            .max(Duration::from_secs(1));
    }
    let multiplier = 1_u32.checked_shl(attempt.min(10)).unwrap_or(u32::MAX);
    config
        .backoff_base
        .saturating_mul(multiplier)
        .min(config.backoff_max)
}

#[derive(Debug)]
struct Schedule {
    next: Instant,
    attempt: u32,
}

impl Schedule {
    fn new(next: Instant) -> Self {
        Self { next, attempt: 0 }
    }
    fn due(&self, now: Instant) -> bool {
        now >= self.next
    }
    fn success(&mut self, interval: Duration) {
        self.attempt = 0;
        self.next = Instant::now() + interval;
    }
    fn failure(&mut self, delay: Duration) {
        self.attempt = self.attempt.saturating_add(1);
        self.next = Instant::now() + delay;
    }
    fn skip(&mut self) {
        self.next = Instant::now() + Duration::from_secs(3600);
    }
}

fn publish_cycle(config: &Config, connection: &rusqlite::Connection, sequence: u64) -> bool {
    let now = now_unix_ms();
    match publish_once(config, connection, sequence, now) {
        Ok(file) => {
            tracing::info!(
                sequence,
                environment = ?file.environment,
                subscription_providers = file.subscriptions.providers.len(),
                account_providers = file.account_usage.providers.len(),
                local_daily_rows = file.project_usage.daily.len(),
                truncated = file.truncated,
                "AI usage metadata published"
            );
            true
        }
        Err(_) => {
            tracing::error!(sequence, "AI usage metadata publish failed");
            false
        }
    }
}

fn record_provider_failure(
    connection: &rusqlite::Connection,
    provider: &str,
    error: &moto_dev_center_ai_usage_publisher::providers::ProviderError,
    backoff: Duration,
    supported: &[&str],
    unsupported: &[&str],
) {
    let until =
        now_unix_ms().saturating_add(u64::try_from(backoff.as_millis()).unwrap_or(u64::MAX));
    if let Err(error) = record_integration_failure(
        connection,
        provider,
        now_unix_ms(),
        Some(until),
        &error.message,
        supported,
        unsupported,
    ) {
        tracing::warn!(provider, error = %error, "failed to persist provider failure state");
    }
}

fn tick_sync(
    config: &Config,
    connection: &mut rusqlite::Connection,
    schedules: &mut Schedules,
    now_instant: Instant,
    now_ms: u64,
) -> bool {
    let mut changed = false;
    if config.opencode.enabled && schedules.opencode_meter.due(now_instant) {
        let transport =
            UreqOpenCodeTransport::new(config.opencode.timeout, config.max_response_bytes);
        match sync_opencode_meter(
            connection,
            &config.opencode,
            &transport,
            config.owner_uid,
            now_ms,
        ) {
            Ok(()) => schedules
                .opencode_meter
                .success(config.opencode.meter_interval),
            Err(error) => {
                let delay = backoff_delay(config, schedules.opencode_meter.attempt, &error);
                schedules.opencode_meter.failure(delay);
                record_provider_failure(
                    connection,
                    AI_USAGE_PROVIDER_OPENCODE,
                    &error,
                    delay,
                    &[
                        "limits",
                        "daily_tokens",
                        "requests",
                        "cache_tokens",
                        "provider_model",
                        "cost",
                    ],
                    &[],
                );
                tracing::warn!(
                    provider = AI_USAGE_PROVIDER_OPENCODE,
                    category = error.category,
                    "OpenCode meter sync failed"
                );
            }
        }
        changed = true;
    }
    if config.opencode.enabled && schedules.opencode_export.due(now_instant) {
        let transport =
            UreqOpenCodeTransport::new(config.opencode.timeout, config.max_response_bytes);
        match sync_opencode_export(
            connection,
            &config.opencode,
            &transport,
            config.owner_uid,
            now_ms,
        ) {
            Ok(()) => schedules
                .opencode_export
                .success(config.opencode.export_interval),
            Err(error) => {
                let delay = backoff_delay(config, schedules.opencode_export.attempt, &error);
                schedules.opencode_export.failure(delay);
                record_provider_failure(
                    connection,
                    AI_USAGE_PROVIDER_OPENCODE,
                    &error,
                    delay,
                    &[
                        "limits",
                        "daily_tokens",
                        "requests",
                        "cache_tokens",
                        "provider_model",
                        "cost",
                    ],
                    &[],
                );
                tracing::warn!(
                    provider = AI_USAGE_PROVIDER_OPENCODE,
                    category = error.category,
                    "OpenCode export sync failed"
                );
            }
        }
        changed = true;
    }
    if config.codex.enabled && schedules.codex.due(now_instant) {
        let result = match StdioCodexRpc::spawn(
            &config.codex.binary,
            config.codex.codex_home.as_deref(),
            config.codex.timeout,
        ) {
            Ok(rpc) => sync_codex(connection, rpc, now_ms),
            Err(error) => {
                record_codex_spawn_failure(connection, now_ms, &error);
                Err(error)
            }
        };
        match result {
            Ok(()) => schedules.codex.success(config.codex.poll_interval),
            Err(error) => {
                let delay = backoff_delay(config, schedules.codex.attempt, &error);
                schedules.codex.failure(delay);
                record_provider_failure(
                    connection,
                    AI_USAGE_PROVIDER_CODEX,
                    &error,
                    delay,
                    &["limits", "daily_tokens", "lifetime_summary"],
                    &[
                        "provider_model_breakdown",
                        "requests",
                        "cache_tokens",
                        "reported_cost",
                    ],
                );
                tracing::warn!(
                    provider = AI_USAGE_PROVIDER_CODEX,
                    category = error.category,
                    "ChatGPT/Codex sync failed"
                );
            }
        }
        changed = true;
    }
    if config.local.enabled && schedules.local.due(now_instant) {
        match sync_local(connection, &config.local, &config.workspace_bridge, now_ms) {
            Ok(outcome) => {
                let _ = set_meta(
                    connection,
                    "local_partial",
                    if outcome.partial() { "true" } else { "false" },
                );
                if let Err(error) = record_integration_success(
                    connection,
                    AI_USAGE_INTEGRATION_LOCAL,
                    now_ms,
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
                ) {
                    tracing::warn!(error = %error, "failed to persist local integration success");
                }
                schedules.local.success(config.local.interval);
                tracing::info!(
                    scanned = outcome.scanned,
                    inserted = outcome.inserted,
                    invalid = outcome.invalid,
                    truncated = outcome.truncated,
                    "local Pi usage sync complete"
                );
            }
            Err(error) => {
                let delay = config.backoff_base.min(config.backoff_max);
                schedules.local.failure(delay);
                let provider_error =
                    moto_dev_center_ai_usage_publisher::providers::ProviderError::new(
                        "local_input",
                        error.clone(),
                        false,
                    );
                record_provider_failure(
                    connection,
                    AI_USAGE_INTEGRATION_LOCAL,
                    &provider_error,
                    delay,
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
                tracing::warn!(category = "local_input", "local Pi usage sync failed");
            }
        }
        changed = true;
    }
    changed
}

struct Schedules {
    opencode_meter: Schedule,
    opencode_export: Schedule,
    codex: Schedule,
    local: Schedule,
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, shutting down"),
        () = terminate => tracing::info!("received SIGTERM, shutting down"),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if version_requested(&args) {
        println!("{}", version_line());
        return;
    }
    logging::init_tracing();
    if effective_uid() == 0 {
        tracing::error!("AI usage publisher must not run as root");
        std::process::exit(3);
    }
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(%error, "AI usage publisher configuration error");
            std::process::exit(2);
        }
    };
    let mut connection = match open_store(&config.state_dir, config.owner_uid) {
        Ok(connection) => connection,
        Err(_) => {
            tracing::error!("AI usage state directory validation or database open failed");
            std::process::exit(3);
        }
    };
    let now = now_unix_ms();
    if let Err(error) = prune_expired(&connection, now, config.retention_days) {
        tracing::warn!(%error, "initial AI usage retention prune failed");
    }
    for (id, enabled) in [
        (AI_USAGE_PROVIDER_OPENCODE, config.opencode.enabled),
        (AI_USAGE_PROVIDER_CODEX, config.codex.enabled),
        (AI_USAGE_INTEGRATION_LOCAL, config.local.enabled),
    ] {
        if !enabled {
            let _ = record_integration_disabled(&connection, id, now, &[], &[]);
        }
    }
    let now_instant = Instant::now();
    let mut schedules = Schedules {
        opencode_meter: Schedule::new(now_instant),
        opencode_export: Schedule::new(now_instant),
        codex: Schedule::new(now_instant),
        local: Schedule::new(now_instant),
    };
    if !config.opencode.enabled {
        schedules.opencode_meter.skip();
        schedules.opencode_export.skip();
    }
    if !config.codex.enabled {
        schedules.codex.skip();
    }
    if !config.local.enabled {
        schedules.local.skip();
    }
    let mut sequence = 1_u64;
    tick_sync(
        &config,
        &mut connection,
        &mut schedules,
        Instant::now(),
        now_unix_ms(),
    );
    publish_cycle(&config, &connection, sequence);
    let mut next_publish = Instant::now() + config.publish_interval;
    let mut shutdown = std::pin::pin!(shutdown_signal());
    tracing::info!(
        service = "moto-ai-usage-publisher",
        version = SERVICE_VERSION,
        opencode_enabled = config.opencode.enabled,
        codex_enabled = config.codex.enabled,
        local_enabled = config.local.enabled,
        "starting AI usage publisher"
    );
    loop {
        let sleep = tokio::time::sleep(Duration::from_secs(1));
        tokio::select! {
            () = &mut shutdown => {
                tracing::info!("AI usage publisher stopped");
                return;
            }
            () = sleep => {
                let now_instant = Instant::now();
                let changed = tick_sync(&config, &mut connection, &mut schedules, now_instant, now_unix_ms());
                if changed || now_instant >= next_publish {
                    sequence = sequence.saturating_add(1);
                    publish_cycle(&config, &connection, sequence);
                    next_publish = now_instant + config.publish_interval;
                }
            }
        }
    }
}

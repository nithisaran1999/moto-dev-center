//! API-side collector client, snapshot cache, refresh loop, and configuration.

pub mod cache;
pub mod client;
pub mod config;

use std::time::{Duration, SystemTime};

use tokio::task::JoinHandle;

pub use cache::CollectorCache;
pub use client::{CollectorClient, CollectorClientError};
pub use config::CollectorConfig;

/// Perform one refresh attempt and update the cache and logs.
pub async fn refresh_once(client: &CollectorClient, cache: &CollectorCache) {
    let result = client.fetch_snapshot().await;
    let now = SystemTime::now();
    match result {
        Ok(snapshot) => {
            tracing::info!(
                environment = ?snapshot.environment,
                hostname = %snapshot.hostname,
                os_name = %snapshot.os_name,
                uptime_seconds = snapshot.uptime_seconds,
                "collector snapshot refreshed"
            );
            cache.record_success_at(snapshot, now).await;
        }
        Err(error) => {
            let message = error.to_string();
            tracing::warn!(error = %message, "collector refresh failed");
            cache.record_failure_at(message, now).await;
        }
    }
}

/// Spawn a background refresh loop that refreshes immediately and then sleeps.
pub fn spawn_refresh_task(
    client: CollectorClient,
    cache: CollectorCache,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            refresh_once(&client, &cache).await;
            tokio::time::sleep(interval).await;
        }
    })
}

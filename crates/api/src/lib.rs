//! HTTP API for Moto Dev Center.
//!
//! The router is constructed in this library so integration tests can exercise
//! it in-process without binding a network socket.

pub mod collector;
pub mod config;
pub mod logging;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use moto_dev_center_core::{CollectorStatusResponse, HealthResponse, VersionResponse};
use tokio::net::TcpListener;
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

pub use collector::{CollectorCache, CollectorClient, CollectorConfig};
pub use config::{Config, ConfigError};
pub use logging::init_tracing;

/// Build the API router with an offline collector cache.
pub fn app() -> Router {
    app_with_collector(CollectorCache::new(CollectorConfig::default().stale_after))
}

/// Build the API router with a specific collector cache.
pub fn app_with_collector(cache: CollectorCache) -> Router {
    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
        .on_response(DefaultOnResponse::new().level(Level::INFO));

    Router::new()
        .route("/api/health", get(health))
        .route("/api/version", get(version))
        .route("/api/collector/status", get(collector_status))
        .layer(trace_layer)
        .with_state(cache)
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse::ok())
}

async fn version() -> Json<VersionResponse> {
    Json(VersionResponse::current())
}

async fn collector_status(State(cache): State<CollectorCache>) -> Json<CollectorStatusResponse> {
    Json(cache.status().await)
}

/// Resolve when the process receives SIGINT or SIGTERM.
pub async fn shutdown_signal() {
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

/// Run the API server until a shutdown signal is received.
pub async fn run(config: Config) -> Result<(), String> {
    let bind_addr = config.bind_addr();
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|error| format!("failed to bind {bind_addr}: {error}"))?;
    let local_addr = listener
        .local_addr()
        .map_err(|error| format!("failed to read local address: {error}"))?;

    let collector_config = config.collector.clone();
    let cache = CollectorCache::new(collector_config.stale_after);
    let client = CollectorClient::new(
        collector_config.socket_path.clone(),
        collector_config.request_timeout,
    );

    tracing::info!(
        address = %local_addr,
        host = %config.host,
        port = config.port,
        service = moto_dev_center_core::SERVICE_NAME,
        version = moto_dev_center_core::SERVICE_VERSION,
        collector_socket = %collector_config.socket_path.display(),
        collector_refresh_interval_secs = collector_config.refresh_interval.as_secs(),
        collector_request_timeout_ms = collector_config.request_timeout.as_millis() as u64,
        collector_stale_after_secs = collector_config.stale_after.as_secs(),
        "starting Moto Dev Center API"
    );

    let refresh_handle =
        collector::spawn_refresh_task(client, cache.clone(), collector_config.refresh_interval);

    let serve_result = axum::serve(listener, app_with_collector(cache))
        .with_graceful_shutdown(shutdown_signal())
        .await;

    refresh_handle.abort();
    let _ = refresh_handle.await;
    tracing::info!("collector refresh task stopped");

    serve_result.map_err(|error| format!("server error: {error}"))?;

    tracing::info!("Moto Dev Center API stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use moto_dev_center_core::{CollectionEnvironment, HostSnapshot, SnapshotFreshness};
    use serde_json::Value;
    use tower::ServiceExt;

    use super::{CollectorCache, app, app_with_collector};

    async fn get_json_from(router: axum::Router, uri: &str) -> (StatusCode, Value) {
        let response = router
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("request is valid"),
            )
            .await
            .expect("router responds");
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body is readable");
        let json: Value = serde_json::from_slice(&body).expect("body is JSON");
        (status, json)
    }

    async fn get_json(uri: &str) -> (StatusCode, Value) {
        get_json_from(app(), uri).await
    }

    fn sample_snapshot() -> HostSnapshot {
        HostSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            hostname: "dev-container".to_owned(),
            os_name: "Test Linux".to_owned(),
            os_version: Some("1".to_owned()),
            uptime_seconds: 321,
        }
    }

    #[tokio::test]
    async fn health_returns_ok() {
        let (status, body) = get_json("/api/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["service"], "moto-dev-center");
    }

    #[tokio::test]
    async fn version_returns_name_and_version() {
        let (status, body) = get_json("/api/version").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["name"], "moto-dev-center");
        assert!(
            body["version"]
                .as_str()
                .is_some_and(|version| !version.is_empty()),
            "version should be a non-empty string"
        );
    }

    #[tokio::test]
    async fn collector_status_unavailable_without_snapshot() {
        let (status, body) = get_json("/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["freshness"], "unavailable");
        assert!(body["snapshot"].is_null());
        assert!(body["snapshot_age_seconds"].is_null());
    }

    #[tokio::test]
    async fn collector_status_reports_connected_fresh_snapshot() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        cache
            .record_success_at(sample_snapshot(), SystemTime::now())
            .await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], true);
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
        assert_eq!(body["snapshot"]["environment"], "container");
        assert_eq!(body["snapshot"]["uptime_seconds"], 321);
        assert!(body["snapshot_age_seconds"].is_u64());
    }

    #[tokio::test]
    async fn collector_status_reports_disconnected_with_last_error() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        cache.record_success_at(sample_snapshot(), now).await;
        cache.record_failure_at("connection refused", now).await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["collector"]["connected"], false);
        assert_eq!(body["collector"]["last_error"], "connection refused");
        assert_eq!(body["freshness"], "fresh");
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
    }

    #[tokio::test]
    async fn collector_status_reports_stale_snapshot() {
        let cache = CollectorCache::new(Duration::from_secs(1));
        let old = SystemTime::now() - Duration::from_secs(10);
        cache.record_success_at(sample_snapshot(), old).await;

        let (status, body) =
            get_json_from(app_with_collector(cache), "/api/collector/status").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["freshness"], "stale");
        assert!(
            body["snapshot_age_seconds"]
                .as_u64()
                .is_some_and(|age| age >= 10)
        );
        assert_eq!(body["snapshot"]["hostname"], "dev-container");
    }

    #[tokio::test]
    async fn collector_status_freshness_enum_matches_contract() {
        let cache = CollectorCache::new(Duration::from_secs(30));
        let now = SystemTime::now();
        cache.record_success_at(sample_snapshot(), now).await;
        let status = cache.status_at(now).await;
        assert_eq!(status.freshness, SnapshotFreshness::Fresh);
    }
}

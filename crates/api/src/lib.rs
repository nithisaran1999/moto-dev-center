//! HTTP API for Moto Dev Center.
//!
//! The router is constructed in this library so integration tests can exercise
//! it in-process without binding a network socket.

pub mod config;
pub mod logging;

use axum::Json;
use axum::Router;
use axum::routing::get;
use moto_dev_center_core::{HealthResponse, VersionResponse};
use tokio::net::TcpListener;
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

pub use config::{Config, ConfigError};
pub use logging::init_tracing;

/// Build the API router.
pub fn app() -> Router {
    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
        .on_response(DefaultOnResponse::new().level(Level::INFO));

    Router::new()
        .route("/api/health", get(health))
        .route("/api/version", get(version))
        .layer(trace_layer)
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse::ok())
}

async fn version() -> Json<VersionResponse> {
    Json(VersionResponse::current())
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

    tracing::info!(
        address = %local_addr,
        host = %config.host,
        port = config.port,
        service = moto_dev_center_core::SERVICE_NAME,
        version = moto_dev_center_core::SERVICE_VERSION,
        "starting Moto Dev Center API"
    );

    axum::serve(listener, app())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|error| format!("server error: {error}"))?;

    tracing::info!("Moto Dev Center API stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use serde_json::Value;
    use tower::ServiceExt;

    use super::app;

    async fn get_json(uri: &str) -> (StatusCode, Value) {
        let response = app()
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
}

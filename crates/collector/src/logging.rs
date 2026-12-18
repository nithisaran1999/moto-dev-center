//! Tracing initialization for the collector process.

use tracing_subscriber::EnvFilter;

/// Default log filter used when `RUST_LOG` is not set.
pub const DEFAULT_FILTER: &str = "moto_dev_center_collector=info,moto_collector=info";

/// Initialize structured logging using `RUST_LOG` when present.
pub fn init_tracing() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .init();
}

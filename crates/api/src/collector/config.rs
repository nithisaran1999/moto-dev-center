//! Environment-driven collector client and cache configuration.

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::ConfigError;

/// Environment variable controlling the collector Unix domain socket path.
pub const SOCKET_ENV: &str = "MOTO_COLLECTOR_SOCKET";
/// Environment variable controlling the snapshot refresh interval in seconds.
pub const REFRESH_INTERVAL_ENV: &str = "MOTO_COLLECTOR_REFRESH_INTERVAL_SECS";
/// Environment variable controlling snapshot staleness in seconds.
pub const STALE_AFTER_ENV: &str = "MOTO_COLLECTOR_STALE_AFTER_SECS";
/// Environment variable controlling the collector request timeout in milliseconds.
pub const REQUEST_TIMEOUT_ENV: &str = "MOTO_COLLECTOR_REQUEST_TIMEOUT_MS";

/// Default collector Unix domain socket path.
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moto-dev-center-collector.sock";
/// Default snapshot refresh interval in seconds.
pub const DEFAULT_REFRESH_INTERVAL_SECS: u64 = 5;
/// Default snapshot stale threshold in seconds.
pub const DEFAULT_STALE_AFTER_SECS: u64 = 30;
/// Default collector request timeout in milliseconds.
pub const DEFAULT_REQUEST_TIMEOUT_MS: u64 = 1000;

/// Collector client and cache configuration used by the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectorConfig {
    /// Unix domain socket path for the collector.
    pub socket_path: PathBuf,
    /// Interval between snapshot refresh attempts.
    pub refresh_interval: Duration,
    /// Age after which a cached snapshot is reported stale.
    pub stale_after: Duration,
    /// Timeout for a single collector request.
    pub request_timeout: Duration,
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            socket_path: PathBuf::from(DEFAULT_SOCKET_PATH),
            refresh_interval: Duration::from_secs(DEFAULT_REFRESH_INTERVAL_SECS),
            stale_after: Duration::from_secs(DEFAULT_STALE_AFTER_SECS),
            request_timeout: Duration::from_millis(DEFAULT_REQUEST_TIMEOUT_MS),
        }
    }
}

impl CollectorConfig {
    /// Load collector configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        let socket = env::var(SOCKET_ENV).ok();
        let refresh = env::var(REFRESH_INTERVAL_ENV).ok();
        let stale = env::var(STALE_AFTER_ENV).ok();
        let timeout = env::var(REQUEST_TIMEOUT_ENV).ok();
        Self::from_values(
            socket.as_deref(),
            refresh.as_deref(),
            stale.as_deref(),
            timeout.as_deref(),
        )
    }

    /// Build configuration from optional raw environment values.
    pub fn from_values(
        socket_path: Option<&str>,
        refresh_interval_secs: Option<&str>,
        stale_after_secs: Option<&str>,
        request_timeout_ms: Option<&str>,
    ) -> Result<Self, ConfigError> {
        let socket_path = match socket_path {
            Some(value) if value.trim().is_empty() => {
                return Err(ConfigError::new(format!("{SOCKET_ENV} must not be empty")));
            }
            Some(value) if value.contains('\0') => {
                return Err(ConfigError::new(format!(
                    "{SOCKET_ENV} must not contain NUL characters"
                )));
            }
            Some(value) => PathBuf::from(value.trim()),
            None => PathBuf::from(DEFAULT_SOCKET_PATH),
        };

        let refresh_interval_secs = parse_positive(
            refresh_interval_secs,
            REFRESH_INTERVAL_ENV,
            DEFAULT_REFRESH_INTERVAL_SECS,
        )?;
        let stale_after_secs =
            parse_positive(stale_after_secs, STALE_AFTER_ENV, DEFAULT_STALE_AFTER_SECS)?;
        let request_timeout_ms = parse_positive(
            request_timeout_ms,
            REQUEST_TIMEOUT_ENV,
            DEFAULT_REQUEST_TIMEOUT_MS,
        )?;

        Ok(Self {
            socket_path,
            refresh_interval: Duration::from_secs(refresh_interval_secs),
            stale_after: Duration::from_secs(stale_after_secs),
            request_timeout: Duration::from_millis(request_timeout_ms),
        })
    }
}

fn parse_positive(value: Option<&str>, env_name: &str, default: u64) -> Result<u64, ConfigError> {
    match value {
        Some(raw) => {
            let parsed = raw.trim().parse::<u64>().map_err(|_| {
                ConfigError::new(format!(
                    "{env_name} must be a positive integer, got {raw:?}"
                ))
            })?;
            if parsed == 0 {
                return Err(ConfigError::new(format!(
                    "{env_name} must be greater than zero"
                )));
            }
            Ok(parsed)
        }
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn defaults_match_documented_values() {
        let config = CollectorConfig::default();
        assert_eq!(config.socket_path, Path::new(DEFAULT_SOCKET_PATH));
        assert_eq!(
            config.socket_path,
            Path::new("/tmp/moto-dev-center-collector.sock")
        );
        assert_eq!(
            config.refresh_interval,
            Duration::from_secs(DEFAULT_REFRESH_INTERVAL_SECS)
        );
        assert_eq!(
            config.stale_after,
            Duration::from_secs(DEFAULT_STALE_AFTER_SECS)
        );
        assert_eq!(
            config.request_timeout,
            Duration::from_millis(DEFAULT_REQUEST_TIMEOUT_MS)
        );
    }

    #[test]
    fn accepts_overrides() {
        let config = CollectorConfig::from_values(
            Some(" /tmp/custom.sock "),
            Some("10"),
            Some("60"),
            Some("250"),
        )
        .expect("valid overrides");
        assert_eq!(config.socket_path, Path::new("/tmp/custom.sock"));
        assert_eq!(config.refresh_interval, Duration::from_secs(10));
        assert_eq!(config.stale_after, Duration::from_secs(60));
        assert_eq!(config.request_timeout, Duration::from_millis(250));
    }

    #[test]
    fn rejects_empty_socket_path() {
        let error = CollectorConfig::from_values(Some("  "), None, None, None)
            .expect_err("empty socket path is invalid");
        assert!(error.to_string().contains(SOCKET_ENV));
    }

    #[test]
    fn rejects_invalid_positive_values() {
        let refresh_error = CollectorConfig::from_values(None, Some("0"), None, None)
            .expect_err("zero refresh interval is invalid");
        assert!(refresh_error.to_string().contains(REFRESH_INTERVAL_ENV));

        let stale_error = CollectorConfig::from_values(None, None, Some("-1"), None)
            .expect_err("negative stale threshold is invalid");
        assert!(stale_error.to_string().contains(STALE_AFTER_ENV));

        let timeout_error = CollectorConfig::from_values(None, None, None, Some("immediate"))
            .expect_err("non-numeric timeout is invalid");
        assert!(timeout_error.to_string().contains(REQUEST_TIMEOUT_ENV));
    }
}

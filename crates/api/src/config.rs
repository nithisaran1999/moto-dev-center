//! Environment-driven API server configuration.

use std::env;
use std::fmt;

use crate::collector::CollectorConfig;

/// Environment variable controlling the bind host.
pub const HOST_ENV: &str = "MOTO_DEV_CENTER_HOST";
/// Environment variable controlling the bind port.
pub const PORT_ENV: &str = "MOTO_DEV_CENTER_PORT";
/// Default bind host for local development.
pub const DEFAULT_HOST: &str = "127.0.0.1";
/// Default bind port for local development.
pub const DEFAULT_PORT: u16 = 3000;

/// Server bind configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Host interface or hostname to bind.
    pub host: String,
    /// TCP port to bind.
    pub port: u16,
    /// Collector client and cache configuration.
    pub collector: CollectorConfig,
}

/// Error returned when server configuration is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    message: String,
}

impl ConfigError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Load configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        let host = env::var(HOST_ENV).ok();
        let port = env::var(PORT_ENV).ok();
        let mut config = Self::from_values(host.as_deref(), port.as_deref())?;
        config.collector = CollectorConfig::from_env()?;
        Ok(config)
    }

    /// Build configuration from optional raw host and port values.
    pub fn from_values(host: Option<&str>, port: Option<&str>) -> Result<Self, ConfigError> {
        let host = match host {
            Some(value) if value.trim().is_empty() => {
                return Err(ConfigError::new(format!("{HOST_ENV} must not be empty")));
            }
            Some(value) => value.trim().to_owned(),
            None => DEFAULT_HOST.to_owned(),
        };

        let port = match port {
            Some(value) => value.trim().parse::<u16>().map_err(|_| {
                ConfigError::new(format!(
                    "{PORT_ENV} must be an integer between 0 and 65535, got {value:?}"
                ))
            })?,
            None => DEFAULT_PORT,
        };

        Ok(Self {
            host,
            port,
            collector: CollectorConfig::default(),
        })
    }

    /// Format the host and port as a bind address.
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_defaults_when_unset() {
        let config = Config::from_values(None, None).expect("defaults are valid");
        assert_eq!(config.host, DEFAULT_HOST);
        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.collector, CollectorConfig::default());
    }

    #[test]
    fn accepts_overrides() {
        let config = Config::from_values(Some("0.0.0.0"), Some("8080")).expect("valid overrides");
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 8080);
        assert_eq!(config.bind_addr(), "0.0.0.0:8080");
    }

    #[test]
    fn rejects_invalid_port() {
        let error = Config::from_values(None, Some("not-a-port")).expect_err("port is invalid");
        assert!(error.to_string().contains(PORT_ENV));
    }

    #[test]
    fn rejects_out_of_range_port() {
        let error = Config::from_values(None, Some("70000")).expect_err("port is out of range");
        assert!(error.to_string().contains(PORT_ENV));
    }

    #[test]
    fn rejects_empty_host() {
        let error = Config::from_values(Some("  "), None).expect_err("host is empty");
        assert!(error.to_string().contains(HOST_ENV));
    }
}

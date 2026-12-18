//! Environment-driven collector configuration.

use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

/// Environment variable controlling the Unix domain socket path.
pub const SOCKET_ENV: &str = "MOTO_COLLECTOR_SOCKET";
/// Default Unix domain socket path shared by the collector and API.
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moto-dev-center-collector.sock";

/// Collector process configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Unix domain socket path to listen on.
    pub socket_path: PathBuf,
}

/// Error returned when collector configuration is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    message: String,
}

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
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
        let socket = env::var(SOCKET_ENV).ok();
        Self::from_values(socket.as_deref())
    }

    /// Build configuration from an optional raw socket path value.
    pub fn from_values(socket_path: Option<&str>) -> Result<Self, ConfigError> {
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

        Ok(Self { socket_path })
    }

    /// Return the configured socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_default_socket_when_unset() {
        let config = Config::from_values(None).expect("default is valid");
        assert_eq!(config.socket_path(), Path::new(DEFAULT_SOCKET_PATH));
    }

    #[test]
    fn accepts_socket_override() {
        let config =
            Config::from_values(Some(" /tmp/custom-moto.sock ")).expect("override is valid");
        assert_eq!(config.socket_path(), Path::new("/tmp/custom-moto.sock"));
    }

    #[test]
    fn rejects_empty_socket() {
        let error = Config::from_values(Some("   ")).expect_err("empty path is invalid");
        assert!(error.to_string().contains(SOCKET_ENV));
    }

    #[test]
    fn rejects_nul_socket() {
        let error = Config::from_values(Some("/tmp/bad\0path.sock")).expect_err("NUL is invalid");
        assert!(error.to_string().contains(SOCKET_ENV));
    }
}

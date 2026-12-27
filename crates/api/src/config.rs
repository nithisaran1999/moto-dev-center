//! Environment-driven API server configuration.

use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::collector::CollectorConfig;
use crate::jobs::JobsConfig;
use crate::tasks::TasksConfig;

/// Environment variable controlling the bind host.
pub const HOST_ENV: &str = "MOTO_DEV_CENTER_HOST";
/// Environment variable controlling the bind port.
pub const PORT_ENV: &str = "MOTO_DEV_CENTER_PORT";
/// Default bind host for local development.
pub const DEFAULT_HOST: &str = "127.0.0.1";
/// Environment variable configuring an optional static SPA asset directory.
pub const STATIC_DIR_ENV: &str = "MOTO_DEV_CENTER_STATIC_DIR";
/// Environment variable requiring the API to bind only loopback addresses.
pub const REQUIRE_LOOPBACK_ENV: &str = "MOTO_DEV_CENTER_REQUIRE_LOOPBACK";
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
    /// Optional absolute directory containing the built static SPA.
    pub static_dir: Option<PathBuf>,
    /// Whether startup must reject non-loopback bind hosts (production).
    pub require_loopback: bool,
    /// Raw task-management feature configuration (disabled by default).
    pub tasks: TasksConfig,
    /// Raw authenticated job feature configuration (disabled by default).
    pub jobs: JobsConfig,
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
        let static_dir = env::var(STATIC_DIR_ENV).ok();
        let mut config = Self::from_values_with_static_dir(
            host.as_deref(),
            port.as_deref(),
            static_dir.as_deref(),
        )?;
        config.collector = CollectorConfig::from_env()?;
        config.tasks = TasksConfig::from_env();
        config.jobs = JobsConfig::from_env();
        Ok(config)
    }

    /// Build configuration from optional raw host and port values.
    pub fn from_values(host: Option<&str>, port: Option<&str>) -> Result<Self, ConfigError> {
        Self::from_values_with_static_dir(host, port, None)
    }

    /// Build configuration from optional raw host, port, and static directory values.
    pub fn from_values_with_static_dir(
        host: Option<&str>,
        port: Option<&str>,
        static_dir: Option<&str>,
    ) -> Result<Self, ConfigError> {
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

        let static_dir = match static_dir.map(str::trim) {
            None | Some("") => None,
            Some(value) if value.contains('\0') => {
                return Err(ConfigError::new(format!(
                    "{STATIC_DIR_ENV} must not contain NUL characters"
                )));
            }
            Some(value) => {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err(ConfigError::new(format!(
                        "{STATIC_DIR_ENV} must be an absolute path, got {value:?}"
                    )));
                }
                Some(path)
            }
        };

        Ok(Self {
            host,
            port,
            collector: CollectorConfig::default(),
            static_dir,
            require_loopback: false,
            tasks: TasksConfig::default(),
            jobs: JobsConfig::default(),
        })
    }

    /// Set whether loopback-only binding is required.
    #[must_use]
    pub fn with_require_loopback(mut self, require_loopback: bool) -> Self {
        self.require_loopback = require_loopback;
        self
    }

    /// Validate production bind policy when loopback-only mode is enabled.
    pub fn validate_bind_policy(&self) -> Result<(), ConfigError> {
        if self.require_loopback && !is_loopback_host(&self.host) {
            return Err(ConfigError::new(format!(
                "{REQUIRE_LOOPBACK_ENV}=true requires a loopback {HOST_ENV}, got {:?}",
                self.host
            )));
        }
        Ok(())
    }

    /// Validate an optional configured static asset directory and return its canonical path.
    pub fn validated_static_dir(&self) -> Result<Option<PathBuf>, ConfigError> {
        let Some(dir) = self.static_dir.as_deref() else {
            return Ok(None);
        };
        let metadata = std::fs::symlink_metadata(dir).map_err(|error| {
            ConfigError::new(format!(
                "{STATIC_DIR_ENV} directory {} is not accessible: {error}",
                dir.display()
            ))
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(ConfigError::new(format!(
                "{STATIC_DIR_ENV} must be a real directory, got {}",
                dir.display()
            )));
        }
        let canonical = std::fs::canonicalize(dir).map_err(|error| {
            ConfigError::new(format!(
                "{STATIC_DIR_ENV} could not be resolved ({}): {error}",
                dir.display()
            ))
        })?;
        let index = canonical.join("index.html");
        if !Path::new(&index).is_file() {
            return Err(ConfigError::new(format!(
                "{STATIC_DIR_ENV} directory {} is missing index.html",
                canonical.display()
            )));
        }
        validate_static_tree(&canonical)?;
        Ok(Some(canonical))
    }

    /// Format the host and port as a bind address.
    pub fn bind_addr(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "[::1]")
}

fn validate_static_tree(dir: &Path) -> Result<(), ConfigError> {
    let entries = std::fs::read_dir(dir).map_err(|error| {
        ConfigError::new(format!(
            "{STATIC_DIR_ENV} directory {} is not readable: {error}",
            dir.display()
        ))
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            ConfigError::new(format!(
                "{STATIC_DIR_ENV} entry in {} is not readable: {error}",
                dir.display()
            ))
        })?;
        let path = entry.path();
        let metadata = std::fs::symlink_metadata(&path).map_err(|error| {
            ConfigError::new(format!(
                "{STATIC_DIR_ENV} entry {} is not inspectable: {error}",
                path.display()
            ))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(ConfigError::new(format!(
                "{STATIC_DIR_ENV} must not contain symlinks: {}",
                path.display()
            )));
        }
        if metadata.is_dir() {
            validate_static_tree(&path)?;
        } else if !metadata.is_file() {
            return Err(ConfigError::new(format!(
                "{STATIC_DIR_ENV} contains unsupported file type: {}",
                path.display()
            )));
        }
    }
    Ok(())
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
        assert_eq!(config.static_dir, None);
        assert!(!config.require_loopback);
    }

    #[test]
    fn accepts_overrides() {
        let config = Config::from_values(Some("0.0.0.0"), Some("8080")).expect("valid overrides");
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 8080);
        assert_eq!(config.bind_addr(), "0.0.0.0:8080");
    }

    #[test]
    fn static_dir_is_optional_and_absolute() {
        let config =
            Config::from_values_with_static_dir(None, None, Some("/opt/moto-dev-center/web"))
                .expect("absolute static dir is valid");
        assert_eq!(
            config.static_dir,
            Some(PathBuf::from("/opt/moto-dev-center/web"))
        );
        let blank =
            Config::from_values_with_static_dir(None, None, Some("  ")).expect("blank is unset");
        assert_eq!(blank.static_dir, None);
        let error = Config::from_values_with_static_dir(None, None, Some("relative/web"))
            .expect_err("relative static dir is rejected");
        assert!(error.to_string().contains(STATIC_DIR_ENV));
    }

    #[test]
    fn loopback_policy_rejects_non_loopback_hosts_when_enabled() {
        let loopback = Config::from_values(Some("127.0.0.1"), Some("3000"))
            .unwrap()
            .with_require_loopback(true);
        loopback.validate_bind_policy().expect("loopback allowed");
        let ipv6 = Config::from_values(Some("::1"), Some("3000"))
            .unwrap()
            .with_require_loopback(true);
        ipv6.validate_bind_policy().expect("ipv6 loopback allowed");
        assert_eq!(ipv6.bind_addr(), "[::1]:3000");

        for host in ["0.0.0.0", "192.168.1.2", "::", "localhost"] {
            let config = Config::from_values(Some(host), Some("3000"))
                .unwrap()
                .with_require_loopback(true);
            let error = config
                .validate_bind_policy()
                .expect_err("non-loopback must fail");
            assert!(error.to_string().contains(REQUIRE_LOOPBACK_ENV));
        }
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

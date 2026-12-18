//! Environment-driven collector configuration.

use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Environment variable controlling the Unix domain socket path.
pub const SOCKET_ENV: &str = "MOTO_COLLECTOR_SOCKET";
/// Default Unix domain socket path shared by the collector and API.
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moto-dev-center-collector.sock";
/// Environment variable listing explicitly configured project discovery roots.
pub const PROJECT_ROOTS_ENV: &str = "MOTO_PROJECT_ROOTS";
/// Environment variable listing additional self-hosted GitLab hosts.
pub const GITLAB_HOSTS_ENV: &str = "MOTO_GITLAB_HOSTS";
/// Environment variable overriding maximum discovery directory depth.
pub const DISCOVERY_MAX_DEPTH_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_DEPTH";
/// Environment variable overriding maximum visited discovery entries.
pub const DISCOVERY_MAX_ENTRIES_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_ENTRIES";
/// Environment variable overriding maximum discovered projects.
pub const DISCOVERY_MAX_PROJECTS_ENV: &str = "MOTO_PROJECT_DISCOVERY_MAX_PROJECTS";
/// Environment variable overriding the total discovery time budget in milliseconds.
pub const DISCOVERY_TIMEOUT_MS_ENV: &str = "MOTO_PROJECT_DISCOVERY_TIMEOUT_MS";

/// Default maximum directory traversal depth below each configured root.
pub const DEFAULT_DISCOVERY_MAX_DEPTH: usize = 4;
/// Default maximum number of visited filesystem entries per discovery run.
pub const DEFAULT_DISCOVERY_MAX_ENTRIES: usize = 2000;
/// Default maximum number of reported projects.
pub const DEFAULT_DISCOVERY_MAX_PROJECTS: usize = 100;
/// Default discovery time budget, kept below the default API request timeout.
pub const DEFAULT_DISCOVERY_TIMEOUT_MS: u64 = 750;

/// Bounded discovery limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryLimits {
    /// Maximum directory depth below each configured root.
    pub max_depth: usize,
    /// Maximum number of filesystem entries visited.
    pub max_entries: usize,
    /// Maximum number of projects reported.
    pub max_projects: usize,
    /// Total discovery time budget.
    pub timeout: Duration,
}

impl Default for DiscoveryLimits {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_DISCOVERY_MAX_DEPTH,
            max_entries: DEFAULT_DISCOVERY_MAX_ENTRIES,
            max_projects: DEFAULT_DISCOVERY_MAX_PROJECTS,
            timeout: Duration::from_millis(DEFAULT_DISCOVERY_TIMEOUT_MS),
        }
    }
}

/// Collector process configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Unix domain socket path to listen on.
    pub socket_path: PathBuf,
    /// Explicitly configured project discovery roots.
    pub project_roots: Vec<PathBuf>,
    /// Additional self-hosted GitLab host identifiers, normalized lowercase.
    pub gitlab_hosts: Vec<String>,
    /// Bounds applied to project discovery.
    pub discovery_limits: DiscoveryLimits,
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
        let roots = env::var(PROJECT_ROOTS_ENV).ok();
        let gitlab_hosts = env::var(GITLAB_HOSTS_ENV).ok();
        let max_depth = env::var(DISCOVERY_MAX_DEPTH_ENV).ok();
        let max_entries = env::var(DISCOVERY_MAX_ENTRIES_ENV).ok();
        let max_projects = env::var(DISCOVERY_MAX_PROJECTS_ENV).ok();
        let timeout_ms = env::var(DISCOVERY_TIMEOUT_MS_ENV).ok();
        Self::from_all_values(
            socket.as_deref(),
            roots.as_deref(),
            gitlab_hosts.as_deref(),
            max_depth.as_deref(),
            max_entries.as_deref(),
            max_projects.as_deref(),
            timeout_ms.as_deref(),
        )
    }

    /// Build configuration from an optional raw socket path value with default discovery settings.
    pub fn from_values(socket_path: Option<&str>) -> Result<Self, ConfigError> {
        Self::from_all_values(socket_path, None, None, None, None, None, None)
    }

    /// Build configuration from optional raw environment values.
    #[allow(clippy::too_many_arguments)]
    pub fn from_all_values(
        socket_path: Option<&str>,
        project_roots: Option<&str>,
        gitlab_hosts: Option<&str>,
        max_depth: Option<&str>,
        max_entries: Option<&str>,
        max_projects: Option<&str>,
        timeout_ms: Option<&str>,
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

        let project_roots = parse_project_roots(project_roots)?;
        let gitlab_hosts = parse_gitlab_hosts(gitlab_hosts)?;
        let limits = DiscoveryLimits {
            max_depth: parse_positive_usize(
                max_depth,
                DISCOVERY_MAX_DEPTH_ENV,
                DEFAULT_DISCOVERY_MAX_DEPTH,
            )?,
            max_entries: parse_positive_usize(
                max_entries,
                DISCOVERY_MAX_ENTRIES_ENV,
                DEFAULT_DISCOVERY_MAX_ENTRIES,
            )?,
            max_projects: parse_positive_usize(
                max_projects,
                DISCOVERY_MAX_PROJECTS_ENV,
                DEFAULT_DISCOVERY_MAX_PROJECTS,
            )?,
            timeout: Duration::from_millis(parse_positive_u64(
                timeout_ms,
                DISCOVERY_TIMEOUT_MS_ENV,
                DEFAULT_DISCOVERY_TIMEOUT_MS,
            )?),
        };

        Ok(Self {
            socket_path,
            project_roots,
            gitlab_hosts,
            discovery_limits: limits,
        })
    }

    /// Return the configured socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

fn parse_project_roots(value: Option<&str>) -> Result<Vec<PathBuf>, ConfigError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{PROJECT_ROOTS_ENV} must not contain NUL characters"
        )));
    }

    let mut roots = Vec::new();
    for raw in value.split(':') {
        let entry = raw.trim();
        if entry.is_empty() {
            return Err(ConfigError::new(format!(
                "{PROJECT_ROOTS_ENV} must not contain empty entries"
            )));
        }
        let path = PathBuf::from(entry);
        if !path.is_absolute() {
            return Err(ConfigError::new(format!(
                "{PROJECT_ROOTS_ENV} entries must be absolute paths, got {entry:?}"
            )));
        }
        if !roots.contains(&path) {
            roots.push(path);
        }
    }
    Ok(roots)
}

fn parse_gitlab_hosts(value: Option<&str>) -> Result<Vec<String>, ConfigError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    if value.contains('\0') {
        return Err(ConfigError::new(format!(
            "{GITLAB_HOSTS_ENV} must not contain NUL characters"
        )));
    }

    let mut hosts = Vec::new();
    for raw in value.split(',') {
        let entry = raw.trim().to_ascii_lowercase();
        if entry.is_empty() {
            return Err(ConfigError::new(format!(
                "{GITLAB_HOSTS_ENV} must not contain empty entries"
            )));
        }
        let invalid_character = !entry
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | ':' | '[' | ']'));
        if entry.contains("://")
            || invalid_character
            || entry.starts_with(['.', '-', ':'])
            || entry.ends_with(['.', '-', ':'])
        {
            return Err(ConfigError::new(format!(
                "{GITLAB_HOSTS_ENV} entries must be host or host:port without scheme or path, got {raw:?}"
            )));
        }
        if !hosts.contains(&entry) {
            hosts.push(entry);
        }
    }
    Ok(hosts)
}

fn parse_positive_usize(
    value: Option<&str>,
    env_name: &str,
    default: usize,
) -> Result<usize, ConfigError> {
    match value {
        Some(raw) => {
            let parsed = raw.trim().parse::<usize>().map_err(|_| {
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

fn parse_positive_u64(
    value: Option<&str>,
    env_name: &str,
    default: u64,
) -> Result<u64, ConfigError> {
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

    #[test]
    fn uses_default_socket_when_unset() {
        let config = Config::from_values(None).expect("default is valid");
        assert_eq!(config.socket_path(), Path::new(DEFAULT_SOCKET_PATH));
        assert!(config.project_roots.is_empty());
        assert!(config.gitlab_hosts.is_empty());
        assert_eq!(config.discovery_limits, DiscoveryLimits::default());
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

    #[test]
    fn parses_multiple_project_roots_and_deduplicates() {
        let config = Config::from_all_values(
            None,
            Some("/home/moto/projects:/srv/work:/home/moto/projects"),
            None,
            None,
            None,
            None,
            None,
        )
        .expect("roots are valid");
        assert_eq!(
            config.project_roots,
            vec![
                PathBuf::from("/home/moto/projects"),
                PathBuf::from("/srv/work")
            ]
        );
    }

    #[test]
    fn unset_or_blank_project_roots_disable_discovery() {
        for raw in [None, Some(""), Some("   ")] {
            let config = Config::from_all_values(None, raw, None, None, None, None, None)
                .expect("empty config is valid");
            assert!(config.project_roots.is_empty());
        }
    }

    #[test]
    fn rejects_invalid_project_roots() {
        for raw in ["relative/path", "/valid::/other", "/bad\0path"] {
            let error = Config::from_all_values(None, Some(raw), None, None, None, None, None)
                .expect_err("invalid roots are rejected");
            assert!(error.to_string().contains(PROJECT_ROOTS_ENV));
        }
    }

    #[test]
    fn normalizes_and_validates_gitlab_hosts() {
        let config = Config::from_all_values(
            None,
            None,
            Some(" GitLab.Example.com , git.internal:8443 , gitlab.example.com "),
            None,
            None,
            None,
            None,
        )
        .expect("hosts are valid");
        assert_eq!(
            config.gitlab_hosts,
            vec!["gitlab.example.com", "git.internal:8443"]
        );

        for raw in [
            "https://gitlab.example.com",
            "gitlab.example.com/path",
            "gitlab.example.com,,other",
            "bad host",
        ] {
            let error = Config::from_all_values(None, None, Some(raw), None, None, None, None)
                .expect_err("invalid host is rejected");
            assert!(error.to_string().contains(GITLAB_HOSTS_ENV));
        }
    }

    #[test]
    fn accepts_discovery_limit_overrides() {
        let config = Config::from_all_values(
            None,
            None,
            None,
            Some("2"),
            Some("50"),
            Some("10"),
            Some("250"),
        )
        .expect("limits are valid");
        assert_eq!(config.discovery_limits.max_depth, 2);
        assert_eq!(config.discovery_limits.max_entries, 50);
        assert_eq!(config.discovery_limits.max_projects, 10);
        assert_eq!(config.discovery_limits.timeout, Duration::from_millis(250));
    }

    #[test]
    fn rejects_invalid_discovery_limit_overrides() {
        let cases = [
            (Some("0"), None, None, None, DISCOVERY_MAX_DEPTH_ENV),
            (None, Some("-1"), None, None, DISCOVERY_MAX_ENTRIES_ENV),
            (None, None, Some("many"), None, DISCOVERY_MAX_PROJECTS_ENV),
            (None, None, None, Some("0"), DISCOVERY_TIMEOUT_MS_ENV),
        ];
        for (depth, entries, projects, timeout, env_name) in cases {
            let error =
                Config::from_all_values(None, None, None, depth, entries, projects, timeout)
                    .expect_err("invalid limit is rejected");
            assert!(error.to_string().contains(env_name));
        }
    }
}

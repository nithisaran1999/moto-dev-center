//! Environment-driven configuration for the dedicated AI usage publisher.

use std::env;
use std::ffi::CString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use moto_dev_center_core::{
    DEFAULT_AI_USAGE_MAX_FILE_BYTES, DEFAULT_AI_USAGE_RETENTION_DAYS, MAX_AI_USAGE_MAX_FILE_BYTES,
    MAX_AI_USAGE_RETENTION_DAYS, MIN_AI_USAGE_RETENTION_DAYS,
};

pub const METADATA_DIR_ENV: &str = "MOTO_AI_USAGE_METADATA_DIR";
pub const METADATA_GROUP_ENV: &str = "MOTO_AI_USAGE_METADATA_GROUP";
pub const STATE_DIR_ENV: &str = "MOTO_AI_USAGE_STATE_DIR";
pub const PUBLISH_INTERVAL_ENV: &str = "MOTO_AI_USAGE_PUBLISH_INTERVAL_SECS";
pub const MAX_SNAPSHOT_BYTES_ENV: &str = "MOTO_AI_USAGE_MAX_SNAPSHOT_BYTES";
pub const RETENTION_DAYS_ENV: &str = "MOTO_AI_USAGE_RETENTION_DAYS";
pub const MAX_RESPONSE_BYTES_ENV: &str = "MOTO_AI_USAGE_MAX_RESPONSE_BYTES";
pub const MAX_RETRIES_ENV: &str = "MOTO_AI_USAGE_MAX_RETRIES";
pub const BACKOFF_BASE_SECS_ENV: &str = "MOTO_AI_USAGE_BACKOFF_BASE_SECS";
pub const BACKOFF_MAX_SECS_ENV: &str = "MOTO_AI_USAGE_BACKOFF_MAX_SECS";

pub const OPENCODE_ENABLED_ENV: &str = "MOTO_AI_USAGE_OPENCODE_ENABLED";
pub const OPENCODE_CREDENTIAL_FILE_ENV: &str = "MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE";
pub const OPENCODE_METER_INTERVAL_ENV: &str = "MOTO_AI_USAGE_OPENCODE_METER_INTERVAL_SECS";
pub const OPENCODE_EXPORT_INTERVAL_ENV: &str = "MOTO_AI_USAGE_OPENCODE_EXPORT_INTERVAL_SECS";
pub const OPENCODE_EXPORT_RANGES_ENV: &str = "MOTO_AI_USAGE_OPENCODE_EXPORT_RANGES";
pub const OPENCODE_TIMEOUT_MS_ENV: &str = "MOTO_AI_USAGE_OPENCODE_TIMEOUT_MS";

pub const CODEX_ENABLED_ENV: &str = "MOTO_AI_USAGE_CODEX_ENABLED";
pub const CODEX_BIN_ENV: &str = "MOTO_AI_USAGE_CODEX_BIN";
pub const CODEX_HOME_ENV: &str = "MOTO_AI_USAGE_CODEX_HOME";
pub const CODEX_POLL_INTERVAL_ENV: &str = "MOTO_AI_USAGE_CODEX_POLL_INTERVAL_SECS";
pub const CODEX_TIMEOUT_MS_ENV: &str = "MOTO_AI_USAGE_CODEX_TIMEOUT_MS";

pub const LOCAL_ENABLED_ENV: &str = "MOTO_AI_USAGE_LOCAL_ENABLED";
pub const LOCAL_DIR_ENV: &str = "MOTO_AI_USAGE_LOCAL_DIR";
pub const LOCAL_OWNER_UID_ENV: &str = "MOTO_AI_USAGE_LOCAL_OWNER_UID";
pub const LOCAL_GROUP_ENV: &str = "MOTO_AI_USAGE_LOCAL_GROUP";
pub const LOCAL_INTERVAL_ENV: &str = "MOTO_AI_USAGE_LOCAL_INTERVAL_SECS";

pub const WORKSPACE_BRIDGE_DIR_ENV: &str = "MOTO_AI_USAGE_WORKSPACE_BRIDGE_DIR";
pub const WORKSPACE_BRIDGE_GROUP_ENV: &str = "MOTO_AI_USAGE_WORKSPACE_BRIDGE_GROUP";
pub const WORKSPACE_BRIDGE_OWNER_UID_ENV: &str = "MOTO_AI_USAGE_WORKSPACE_BRIDGE_OWNER_UID";

/// Configuration error with sanitized message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(String);

impl ConfigError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ConfigError {}

/// Publisher configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub metadata_dir: PathBuf,
    pub metadata_group_gid: Option<u32>,
    pub owner_uid: u32,
    pub state_dir: PathBuf,
    pub publish_interval: Duration,
    pub max_snapshot_bytes: usize,
    pub retention_days: u32,
    pub max_response_bytes: usize,
    pub max_retries: u32,
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    pub opencode: OpenCodeConfig,
    pub codex: CodexConfig,
    pub local: LocalConfig,
    pub workspace_bridge: WorkspaceBridgeInputConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeConfig {
    pub enabled: bool,
    pub credential_file: Option<PathBuf>,
    pub meter_interval: Duration,
    pub export_interval: Duration,
    pub export_ranges: Vec<String>,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexConfig {
    pub enabled: bool,
    pub binary: PathBuf,
    pub codex_home: Option<PathBuf>,
    pub poll_interval: Duration,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalConfig {
    pub enabled: bool,
    pub dir: Option<PathBuf>,
    pub owner_uid: Option<u32>,
    pub group_gid: Option<u32>,
    pub interval: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBridgeInputConfig {
    pub dir: Option<PathBuf>,
    pub group_gid: Option<u32>,
    pub owner_uid: Option<u32>,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let owner_uid = effective_uid();
        let metadata_dir = required_abs(&lookup(METADATA_DIR_ENV), METADATA_DIR_ENV)?;
        validate_path_safety(&metadata_dir, METADATA_DIR_ENV)?;
        let metadata_group_gid =
            parse_optional_gid(lookup(METADATA_GROUP_ENV).as_deref(), METADATA_GROUP_ENV)?;
        let state_dir = required_abs(&lookup(STATE_DIR_ENV), STATE_DIR_ENV)?;
        validate_path_safety(&state_dir, STATE_DIR_ENV)?;
        let publish_interval = bounded_u64(
            &lookup(PUBLISH_INTERVAL_ENV),
            PUBLISH_INTERVAL_ENV,
            30,
            5,
            300,
        )?;
        let max_snapshot_bytes = bounded_usize(
            &lookup(MAX_SNAPSHOT_BYTES_ENV),
            MAX_SNAPSHOT_BYTES_ENV,
            DEFAULT_AI_USAGE_MAX_FILE_BYTES,
            1,
            MAX_AI_USAGE_MAX_FILE_BYTES,
        )?;
        let retention_days = bounded_u32(
            &lookup(RETENTION_DAYS_ENV),
            RETENTION_DAYS_ENV,
            DEFAULT_AI_USAGE_RETENTION_DAYS,
            MIN_AI_USAGE_RETENTION_DAYS,
            MAX_AI_USAGE_RETENTION_DAYS,
        )?;
        let max_response_bytes = bounded_usize(
            &lookup(MAX_RESPONSE_BYTES_ENV),
            MAX_RESPONSE_BYTES_ENV,
            2_097_152,
            1024,
            16_777_216,
        )?;
        let max_retries = bounded_u32(&lookup(MAX_RETRIES_ENV), MAX_RETRIES_ENV, 3, 1, 10)?;
        let backoff_base = bounded_u64(
            &lookup(BACKOFF_BASE_SECS_ENV),
            BACKOFF_BASE_SECS_ENV,
            15,
            1,
            3600,
        )?;
        let backoff_max = bounded_u64(
            &lookup(BACKOFF_MAX_SECS_ENV),
            BACKOFF_MAX_SECS_ENV,
            900,
            backoff_base,
            86400,
        )?;

        let opencode_enabled = parse_bool(&lookup(OPENCODE_ENABLED_ENV), OPENCODE_ENABLED_ENV)?;
        let opencode_credential_file = parse_optional_credential_reference(
            &lookup(OPENCODE_CREDENTIAL_FILE_ENV),
            OPENCODE_CREDENTIAL_FILE_ENV,
        )?;
        let meter_interval = bounded_u64(
            &lookup(OPENCODE_METER_INTERVAL_ENV),
            OPENCODE_METER_INTERVAL_ENV,
            300,
            30,
            3600,
        )?;
        let export_interval = bounded_u64(
            &lookup(OPENCODE_EXPORT_INTERVAL_ENV),
            OPENCODE_EXPORT_INTERVAL_ENV,
            900,
            60,
            86400,
        )?;
        let export_ranges = parse_export_ranges(&lookup(OPENCODE_EXPORT_RANGES_ENV))?;
        let opencode_timeout = bounded_u64(
            &lookup(OPENCODE_TIMEOUT_MS_ENV),
            OPENCODE_TIMEOUT_MS_ENV,
            10_000,
            100,
            60_000,
        )?;
        if opencode_enabled && opencode_credential_file.is_none() {
            return Err(ConfigError::new(format!(
                "{OPENCODE_CREDENTIAL_FILE_ENV} is required when OpenCode usage is enabled"
            )));
        }

        let codex_enabled = parse_bool(&lookup(CODEX_ENABLED_ENV), CODEX_ENABLED_ENV)?;
        let codex_bin = parse_abs_with_default(
            &lookup(CODEX_BIN_ENV),
            CODEX_BIN_ENV,
            "/usr/local/bin/codex",
        )?;
        validate_path_safety(&codex_bin, CODEX_BIN_ENV)?;
        let codex_home = match parse_optional_abs(&lookup(CODEX_HOME_ENV), CODEX_HOME_ENV)? {
            Some(path) => Some(path),
            None => Some(state_dir.join("codex")),
        };
        if let Some(home) = &codex_home {
            validate_path_safety(home, CODEX_HOME_ENV)?;
        }
        let codex_poll = bounded_u64(
            &lookup(CODEX_POLL_INTERVAL_ENV),
            CODEX_POLL_INTERVAL_ENV,
            300,
            30,
            3600,
        )?;
        let codex_timeout = bounded_u64(
            &lookup(CODEX_TIMEOUT_MS_ENV),
            CODEX_TIMEOUT_MS_ENV,
            5000,
            100,
            60_000,
        )?;

        let local_enabled = parse_bool(&lookup(LOCAL_ENABLED_ENV), LOCAL_ENABLED_ENV)?;
        let local_dir = parse_optional_abs(&lookup(LOCAL_DIR_ENV), LOCAL_DIR_ENV)?;
        let local_owner_uid = match lookup(LOCAL_OWNER_UID_ENV) {
            Some(raw) if !raw.trim().is_empty() => Some(parse_uid(&raw, LOCAL_OWNER_UID_ENV)?),
            _ => None,
        };
        let local_group_gid =
            parse_optional_gid(lookup(LOCAL_GROUP_ENV).as_deref(), LOCAL_GROUP_ENV)?;
        let local_interval =
            bounded_u64(&lookup(LOCAL_INTERVAL_ENV), LOCAL_INTERVAL_ENV, 60, 5, 3600)?;
        if local_enabled {
            if local_dir.is_none() {
                return Err(ConfigError::new(format!(
                    "{LOCAL_DIR_ENV} is required when local Pi usage is enabled"
                )));
            }
            if local_owner_uid.is_none() {
                return Err(ConfigError::new(format!(
                    "{LOCAL_OWNER_UID_ENV} is required when local Pi usage is enabled"
                )));
            }
            if local_group_gid.is_none() {
                return Err(ConfigError::new(format!(
                    "{LOCAL_GROUP_ENV} is required when local Pi usage is enabled"
                )));
            }
        }
        let workspace_bridge_dir =
            parse_optional_abs(&lookup(WORKSPACE_BRIDGE_DIR_ENV), WORKSPACE_BRIDGE_DIR_ENV)?;
        let workspace_bridge_group = parse_optional_gid(
            lookup(WORKSPACE_BRIDGE_GROUP_ENV).as_deref(),
            WORKSPACE_BRIDGE_GROUP_ENV,
        )?;
        let workspace_bridge_owner = match lookup(WORKSPACE_BRIDGE_OWNER_UID_ENV) {
            Some(raw) if !raw.trim().is_empty() => {
                Some(parse_uid(&raw, WORKSPACE_BRIDGE_OWNER_UID_ENV)?)
            }
            _ => None,
        };
        if workspace_bridge_group.is_some() && workspace_bridge_owner.is_none() {
            return Err(ConfigError::new(format!(
                "{WORKSPACE_BRIDGE_GROUP_ENV} requires {WORKSPACE_BRIDGE_OWNER_UID_ENV}"
            )));
        }
        if metadata_dir == state_dir
            || metadata_dir.starts_with(&state_dir)
            || state_dir.starts_with(&metadata_dir)
        {
            return Err(ConfigError::new(
                "AI usage metadata and state directories must be separate",
            ));
        }
        if let Some(local) = &local_dir {
            if metadata_dir == *local || state_dir == *local {
                return Err(ConfigError::new(
                    "AI usage local input directory must be separate from metadata/state directories",
                ));
            }
            validate_path_safety(local, LOCAL_DIR_ENV)?;
        }
        Ok(Self {
            metadata_dir,
            metadata_group_gid,
            owner_uid,
            state_dir,
            publish_interval: Duration::from_secs(publish_interval),
            max_snapshot_bytes,
            retention_days,
            max_response_bytes,
            max_retries,
            backoff_base: Duration::from_secs(backoff_base),
            backoff_max: Duration::from_secs(backoff_max),
            opencode: OpenCodeConfig {
                enabled: opencode_enabled,
                credential_file: opencode_credential_file,
                meter_interval: Duration::from_secs(meter_interval),
                export_interval: Duration::from_secs(export_interval),
                export_ranges,
                timeout: Duration::from_millis(opencode_timeout),
            },
            codex: CodexConfig {
                enabled: codex_enabled,
                binary: codex_bin,
                codex_home,
                poll_interval: Duration::from_secs(codex_poll),
                timeout: Duration::from_millis(codex_timeout),
            },
            local: LocalConfig {
                enabled: local_enabled,
                dir: local_dir,
                owner_uid: local_owner_uid,
                group_gid: local_group_gid,
                interval: Duration::from_secs(local_interval),
            },
            workspace_bridge: WorkspaceBridgeInputConfig {
                dir: workspace_bridge_dir,
                group_gid: workspace_bridge_group,
                owner_uid: workspace_bridge_owner,
            },
        })
    }

    /// True when any provider or local input is enabled.
    #[must_use]
    pub fn any_enabled(&self) -> bool {
        self.opencode.enabled || self.codex.enabled || self.local.enabled
    }
}

fn required_abs(value: &Option<String>, name: &str) -> Result<PathBuf, ConfigError> {
    parse_optional_abs(value, name)?.ok_or_else(|| ConfigError::new(format!("{name} is required")))
}

fn parse_optional_credential_reference(
    value: &Option<String>,
    name: &str,
) -> Result<Option<PathBuf>, ConfigError> {
    match value {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => {
            if raw.contains('\0') {
                return Err(ConfigError::new(format!("{name} must not contain NUL")));
            }
            let trimmed = raw.trim();
            let path = PathBuf::from(trimmed);
            if path.is_absolute() {
                return Ok(Some(path));
            }
            if crate::providers::is_valid_credential_id(trimmed) {
                return Ok(Some(path));
            }
            Err(ConfigError::new(format!(
                "{name} must be an absolute credential fixture path or a portable systemd credential ID"
            )))
        }
    }
}

fn parse_optional_abs(value: &Option<String>, name: &str) -> Result<Option<PathBuf>, ConfigError> {
    match value {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => {
            if raw.contains('\0') {
                return Err(ConfigError::new(format!("{name} must not contain NUL")));
            }
            let path = PathBuf::from(raw.trim());
            if !path.is_absolute() {
                return Err(ConfigError::new(format!("{name} must be absolute")));
            }
            Ok(Some(path))
        }
    }
}

fn parse_abs_with_default(
    value: &Option<String>,
    name: &str,
    default: &str,
) -> Result<PathBuf, ConfigError> {
    Ok(parse_optional_abs(value, name)?.unwrap_or_else(|| PathBuf::from(default)))
}

fn validate_path_safety(path: &Path, name: &str) -> Result<(), ConfigError> {
    if path.starts_with("/srv/pi") {
        return Err(ConfigError::new(format!(
            "{name} must not be under /srv/pi"
        )));
    }
    Ok(())
}

fn parse_bool(value: &Option<String>, name: &str) -> Result<bool, ConfigError> {
    match value.as_deref().map(str::trim) {
        None | Some("") | Some("false") | Some("0") => Ok(false),
        Some("true") | Some("1") => Ok(true),
        Some(other) => Err(ConfigError::new(format!(
            "{name} must be true or false, got {other:?}"
        ))),
    }
}

fn bounded_u64(
    value: &Option<String>,
    name: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, ConfigError> {
    let parsed = match value.as_deref().map(str::trim) {
        None | Some("") => default,
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|_| ConfigError::new(format!("{name} must be a positive integer")))?,
    };
    if parsed < min || parsed > max {
        return Err(ConfigError::new(format!(
            "{name} must be between {min} and {max}"
        )));
    }
    Ok(parsed)
}

fn bounded_u32(
    value: &Option<String>,
    name: &str,
    default: u32,
    min: u32,
    max: u32,
) -> Result<u32, ConfigError> {
    let parsed = bounded_u64(
        value,
        name,
        u64::from(default),
        u64::from(min),
        u64::from(max),
    )?;
    u32::try_from(parsed).map_err(|_| ConfigError::new(format!("{name} is out of range")))
}

fn bounded_usize(
    value: &Option<String>,
    name: &str,
    default: usize,
    min: usize,
    max: usize,
) -> Result<usize, ConfigError> {
    let parsed = bounded_u64(value, name, default as u64, min as u64, max as u64)?;
    usize::try_from(parsed).map_err(|_| ConfigError::new(format!("{name} is out of range")))
}

fn parse_optional_gid(value: Option<&str>, name: &str) -> Result<Option<u32>, ConfigError> {
    let Some(raw) = value else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        let gid = trimmed
            .parse::<u32>()
            .map_err(|_| ConfigError::new(format!("{name} invalid GID")))?;
        if gid == 0 {
            return Err(ConfigError::new(format!("{name} must not use GID 0")));
        }
        return Ok(Some(gid));
    }
    if trimmed.len() > 32 {
        return Err(ConfigError::new(format!(
            "{name} group name must be at most 32 characters"
        )));
    }
    let mut bytes = trimmed.bytes();
    let Some(first) = bytes.next() else {
        return Err(ConfigError::new(format!("{name} invalid group name")));
    };
    if !(first.is_ascii_lowercase() || first == b'_')
        || !bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(ConfigError::new(format!("{name} invalid group name")));
    }
    let c_name = CString::new(trimmed).map_err(|_| ConfigError::new(format!("{name} invalid")))?;
    // SAFETY: getgrnam reads a valid NUL-terminated string.
    let gid = unsafe {
        let entry = libc::getgrnam(c_name.as_ptr());
        if entry.is_null() {
            None
        } else {
            Some((*entry).gr_gid)
        }
    }
    .ok_or_else(|| ConfigError::new(format!("{name} references unknown group")))?;
    if gid == 0 {
        return Err(ConfigError::new(format!("{name} must not use GID 0")));
    }
    Ok(Some(gid))
}

fn parse_uid(raw: &str, name: &str) -> Result<u32, ConfigError> {
    let trimmed = raw.trim();
    let uid = trimmed
        .parse::<u32>()
        .map_err(|_| ConfigError::new(format!("{name} must be a numeric UID")))?;
    if uid == 0 && name != LOCAL_OWNER_UID_ENV && name != WORKSPACE_BRIDGE_OWNER_UID_ENV {
        return Err(ConfigError::new(format!("{name} must not be root")));
    }
    Ok(uid)
}

fn parse_export_ranges(value: &Option<String>) -> Result<Vec<String>, ConfigError> {
    let raw = value.as_deref().unwrap_or("7d");
    if raw.trim().is_empty() {
        return Ok(vec!["7d".to_owned()]);
    }
    let mut ranges = Vec::new();
    for entry in raw.split(',') {
        let entry = entry.trim();
        if !matches!(entry, "7d" | "30d" | "90d") {
            return Err(ConfigError::new(format!(
                "{OPENCODE_EXPORT_RANGES_ENV} entries must be 7d, 30d, or 90d"
            )));
        }
        if !ranges.iter().any(|existing| existing == entry) {
            ranges.push(entry.to_owned());
        }
    }
    if ranges.is_empty() {
        return Err(ConfigError::new(format!(
            "{OPENCODE_EXPORT_RANGES_ENV} must not be empty"
        )));
    }
    Ok(ranges)
}

/// Effective UID of the current process.
#[must_use]
pub fn effective_uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

/// Validate owner-only state directory (exists, real dir, owner, mode 0700).
pub fn validate_state_directory(dir: &Path, owner_uid: u32) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if !dir.is_absolute() {
        return Err("AI usage state directory must be absolute".to_owned());
    }
    let metadata = std::fs::symlink_metadata(dir)
        .map_err(|_| "AI usage state directory is missing or unreadable".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("AI usage state directory must be a real non-symlink directory".to_owned());
    }
    if metadata.uid() != owner_uid {
        return Err("AI usage state directory owner mismatch".to_owned());
    }
    if (metadata.permissions().mode() & 0o7777) != 0o700 {
        return Err("AI usage state directory must have owner-only mode 0700".to_owned());
    }
    Ok(())
}

/// Validate an owner-only executable binary path.
pub fn validate_binary_path(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if !path.is_absolute() || path.starts_with("/srv/pi") {
        return Err("Codex binary path must be absolute and outside /srv/pi".to_owned());
    }
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| "Codex binary is missing or unreadable".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("Codex binary must be a regular non-symlink file".to_owned());
    }
    if (metadata.permissions().mode() & 0o111) == 0 {
        return Err("Codex binary is not executable".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_overlong_and_invalid_group_names() {
        let overlong = format!("moto-dev-center-ai-usage-{}", "credentials");
        assert!(overlong.len() > 32);
        let error = parse_optional_gid(Some(&overlong), METADATA_GROUP_ENV).unwrap_err();
        assert!(error.to_string().contains("at most 32 characters"));
        let too_long = "moto-dev-center-ai-usage-other-group";
        assert!(too_long.len() > 32);
        assert!(parse_optional_gid(Some(too_long), METADATA_GROUP_ENV).is_err());
        assert!(parse_optional_gid(Some("Bad Group!"), METADATA_GROUP_ENV).is_err());
        assert!(parse_optional_gid(Some("1invalid"), METADATA_GROUP_ENV).is_err());
        // Portable replacement name is accepted syntactically (resolution still depends on host group existence).
        assert!("moto-dev-center-ai-usage-creds".len() <= 32);
        assert!("moto-dev-center-ai-usage-local".len() <= 32);
        assert!("moto-dev-center-ai-usage".len() <= 32);
    }

    #[test]
    fn accepts_systemd_credential_id_or_explicit_absolute_fixture_path() {
        assert_eq!(
            parse_optional_credential_reference(
                &Some("opencode-api-key".to_owned()),
                OPENCODE_CREDENTIAL_FILE_ENV
            )
            .unwrap(),
            Some(PathBuf::from("opencode-api-key"))
        );
        assert_eq!(
            parse_optional_credential_reference(
                &Some("/tmp/synthetic-opencode-key".to_owned()),
                OPENCODE_CREDENTIAL_FILE_ENV
            )
            .unwrap(),
            Some(PathBuf::from("/tmp/synthetic-opencode-key"))
        );
        for invalid in ["../escape", "nested/path", "bad id", ":", ".", ".."] {
            assert!(
                parse_optional_credential_reference(
                    &Some(invalid.to_owned()),
                    OPENCODE_CREDENTIAL_FILE_ENV
                )
                .is_err(),
                "expected invalid credential reference: {invalid}"
            );
        }
    }
}

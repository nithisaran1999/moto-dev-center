//! Read-only collection of basic host information from fixed local files.

use std::fmt;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{CollectionEnvironment, HostSnapshot};

/// Fixed path for reading the kernel hostname.
pub const HOSTNAME_PATH: &str = "/proc/sys/kernel/hostname";
/// Fixed path for reading OS release metadata.
pub const OS_RELEASE_PATH: &str = "/etc/os-release";
/// Fixed path for reading system uptime.
pub const UPTIME_PATH: &str = "/proc/uptime";

const DOCKERENV_PATH: &str = "/.dockerenv";
const CONTAINERENV_PATH: &str = "/run/.containerenv";
const CGROUP_PATH: &str = "/proc/1/cgroup";

/// Error returned when host information cannot be collected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionError {
    message: String,
}

impl CollectionError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CollectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CollectionError {}

/// Collect a snapshot using the fixed local system sources.
pub fn collect_snapshot() -> Result<HostSnapshot, CollectionError> {
    let environment = detect_current_environment();
    collect_snapshot_from_paths(
        Path::new(HOSTNAME_PATH),
        Path::new(OS_RELEASE_PATH),
        Path::new(UPTIME_PATH),
        environment,
    )
}

/// Collect a snapshot from explicit file paths, used for deterministic tests.
pub fn collect_snapshot_from_paths(
    hostname_path: &Path,
    os_release_path: &Path,
    uptime_path: &Path,
    environment: CollectionEnvironment,
) -> Result<HostSnapshot, CollectionError> {
    let collected_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    collect_snapshot_from_paths_at(
        hostname_path,
        os_release_path,
        uptime_path,
        environment,
        collected_at_unix_ms,
    )
}

/// Collect basic host information with an explicit collection timestamp.
pub fn collect_snapshot_from_paths_at(
    hostname_path: &Path,
    os_release_path: &Path,
    uptime_path: &Path,
    environment: CollectionEnvironment,
    collected_at_unix_ms: u64,
) -> Result<HostSnapshot, CollectionError> {
    let hostname = read_required_trimmed(hostname_path, "hostname")?;
    let os_release = read_required_text(os_release_path, "OS release")?;
    let (os_name, os_version) = parse_os_release(&os_release)?;
    let uptime_text = read_required_text(uptime_path, "uptime")?;
    let uptime_seconds = parse_uptime(&uptime_text)?;

    Ok(HostSnapshot {
        collected_at_unix_ms,
        environment,
        hostname,
        os_name,
        os_version,
        uptime_seconds,
    })
}

fn read_required_text(path: &Path, label: &str) -> Result<String, CollectionError> {
    fs::read_to_string(path).map_err(|error| {
        CollectionError::new(format!(
            "failed to read {label} from {}: {error}",
            path.display()
        ))
    })
}

fn read_required_trimmed(path: &Path, label: &str) -> Result<String, CollectionError> {
    let value = read_required_text(path, label)?.trim().to_owned();
    if value.is_empty() {
        return Err(CollectionError::new(format!(
            "{label} from {} is empty",
            path.display()
        )));
    }
    Ok(value)
}

/// Parse `/etc/os-release` contents into an OS name and optional version.
pub fn parse_os_release(contents: &str) -> Result<(String, Option<String>), CollectionError> {
    let mut name = None;
    let mut pretty_name = None;
    let mut version_id = None;

    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = unquote(value.trim());
        match key.trim() {
            "NAME" if !value.is_empty() => name = Some(value.to_owned()),
            "PRETTY_NAME" if !value.is_empty() => pretty_name = Some(value.to_owned()),
            "VERSION_ID" if !value.is_empty() => version_id = Some(value.to_owned()),
            _ => {}
        }
    }

    let os_name = name
        .or(pretty_name)
        .ok_or_else(|| CollectionError::new("OS release is missing NAME or PRETTY_NAME"))?;
    if os_name.trim().is_empty() {
        return Err(CollectionError::new("OS release name is empty"));
    }
    Ok((os_name, version_id))
}

fn unquote(value: &str) -> &str {
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let quotes = (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'');
        if quotes {
            return &value[1..value.len() - 1];
        }
    }
    value
}

/// Parse the first value of `/proc/uptime` into whole seconds.
pub fn parse_uptime(contents: &str) -> Result<u64, CollectionError> {
    let first = contents
        .split_whitespace()
        .next()
        .ok_or_else(|| CollectionError::new("uptime file is empty"))?;
    let seconds = first
        .parse::<f64>()
        .map_err(|_| CollectionError::new(format!("invalid uptime value {first:?}")))?;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(CollectionError::new(format!(
            "invalid uptime value {first:?}"
        )));
    }
    Ok(seconds.trunc() as u64)
}

/// Detect whether the current process runs inside a container.
pub fn detect_current_environment() -> CollectionEnvironment {
    let marker_present =
        Path::new(DOCKERENV_PATH).exists() || Path::new(CONTAINERENV_PATH).exists();
    let cgroup = fs::read_to_string(CGROUP_PATH).ok();
    detect_environment(marker_present, cgroup.as_deref())
}

/// Deterministic provenance detection from marker and cgroup inputs.
pub fn detect_environment(
    container_marker_present: bool,
    cgroup_contents: Option<&str>,
) -> CollectionEnvironment {
    if container_marker_present {
        return CollectionEnvironment::Container;
    }

    if let Some(cgroup) = cgroup_contents {
        let cgroup = cgroup.to_ascii_lowercase();
        for marker in ["docker", "containerd", "kubepods", "lxc"] {
            if cgroup.contains(marker) {
                return CollectionEnvironment::Container;
            }
        }
    }

    CollectionEnvironment::Host
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_os_release() {
        let (name, version) = parse_os_release(
            "# comment\nNAME=\"Arch Linux\"\nVERSION_ID=\"rolling\"\nPRETTY_NAME=\"Arch Linux\"\n",
        )
        .expect("os-release parses");
        assert_eq!(name, "Arch Linux");
        assert_eq!(version.as_deref(), Some("rolling"));
    }

    #[test]
    fn falls_back_to_pretty_name_and_missing_version() {
        let (name, version) =
            parse_os_release("PRETTY_NAME='Debian GNU/Linux 12 (bookworm)'\n").expect("parses");
        assert_eq!(name, "Debian GNU/Linux 12 (bookworm)");
        assert_eq!(version, None);
    }

    #[test]
    fn rejects_os_release_without_name() {
        let error = parse_os_release("VERSION_ID=\"1\"\n").expect_err("name is required");
        assert!(error.to_string().contains("NAME"));
    }

    #[test]
    fn parses_uptime_seconds() {
        assert_eq!(parse_uptime("12345.67 999.00\n").expect("parses"), 12_345);
        assert_eq!(parse_uptime("0.99 0.00\n").expect("parses"), 0);
    }

    #[test]
    fn rejects_invalid_uptime() {
        assert!(parse_uptime("").is_err());
        assert!(parse_uptime("not-a-number").is_err());
        assert!(parse_uptime("-1.0").is_err());
        assert!(parse_uptime("NaN").is_err());
    }

    #[test]
    fn detects_container_and_host_provenance() {
        assert_eq!(
            detect_environment(true, None),
            CollectionEnvironment::Container
        );
        assert_eq!(
            detect_environment(false, Some("0::/system.slice/docker-abc.scope\n")),
            CollectionEnvironment::Container
        );
        assert_eq!(
            detect_environment(false, Some("0::/init.scope\n")),
            CollectionEnvironment::Host
        );
        assert_eq!(detect_environment(false, None), CollectionEnvironment::Host);
    }

    #[test]
    fn missing_system_source_returns_error() {
        let missing = Path::new("/tmp/moto-dev-center-missing-host-file");
        let error = collect_snapshot_from_paths(
            missing,
            Path::new(OS_RELEASE_PATH),
            Path::new(UPTIME_PATH),
            CollectionEnvironment::Container,
        )
        .expect_err("missing hostname file fails safely");
        assert!(error.to_string().contains("hostname"));
    }

    #[test]
    fn collects_basic_information_in_current_environment() {
        let snapshot = collect_snapshot().expect("host snapshot is available");
        assert!(!snapshot.hostname.is_empty());
        assert!(!snapshot.os_name.is_empty());
        assert!(snapshot.collected_at_unix_ms > 0);
        assert_eq!(snapshot.environment, detect_current_environment());
        if Path::new(DOCKERENV_PATH).exists() {
            assert_eq!(snapshot.environment, CollectionEnvironment::Container);
        }
    }
}

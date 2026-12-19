//! Restricted Docker metadata bridge validation and atomic publication.

use std::ffi::CString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES, DockerMetadataFile, DockerMetadataSource,
    DockerMetadataStatus, SnapshotFreshness,
};

/// Fixed snapshot filename inside the Docker bridge directory.
pub const SNAPSHOT_FILE_NAME: &str = "snapshot.json";
const GROUP_DIR_MODE: u32 = 0o750;
const GROUP_FILE_MODE: u32 = 0o640;
const OWNER_DIR_MODE: u32 = 0o700;
const OWNER_FILE_MODE: u32 = 0o600;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Sanitized bridge error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeError {
    message: String,
}

impl BridgeError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BridgeError {}

/// Access policy for a Docker metadata bridge directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeAccess {
    /// Optional restricted group GID; None means owner-only development mode.
    pub group_gid: Option<u32>,
    /// Expected owner UID: publisher UID in group mode or explicit/self owner.
    pub owner_uid: Option<u32>,
    /// Maximum accepted snapshot file size in bytes.
    pub max_file_bytes: usize,
}

impl Default for BridgeAccess {
    fn default() -> Self {
        Self {
            group_gid: None,
            owner_uid: None,
            max_file_bytes: DEFAULT_DOCKER_METADATA_MAX_FILE_BYTES,
        }
    }
}

/// Validate an existing publisher output directory before writing.
pub fn validate_publisher_directory(
    dir: &Path,
    group_gid: Option<u32>,
    owner_uid: u32,
) -> Result<(), BridgeError> {
    if !dir.is_absolute() {
        return Err(BridgeError::new("Docker bridge directory must be absolute"));
    }
    if dir.starts_with("/home") {
        return Err(BridgeError::new(
            "Docker bridge directory must be outside the user home directory",
        ));
    }
    if dir.starts_with("/srv/pi") {
        return Err(BridgeError::new(
            "Docker bridge directory must not be under /srv/pi",
        ));
    }
    let metadata = fs::symlink_metadata(dir)
        .map_err(|_| BridgeError::new("Docker bridge directory is missing or unreadable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(BridgeError::new(
            "Docker bridge path must be a real non-symlink directory",
        ));
    }
    if metadata.uid() != owner_uid {
        return Err(BridgeError::new(
            "Docker bridge directory owner does not match publisher user",
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    match group_gid {
        Some(gid) => {
            if mode != GROUP_DIR_MODE || metadata.gid() != gid {
                return Err(BridgeError::new(
                    "Docker bridge directory must have mode 0750 and configured bridge group",
                ));
            }
        }
        None => {
            if mode != OWNER_DIR_MODE {
                return Err(BridgeError::new(
                    "Docker bridge directory must have owner-only mode 0700",
                ));
            }
        }
    }
    Ok(())
}

/// Validate directory permissions for reading as collector.
pub fn validate_reader_directory(dir: &Path, access: &BridgeAccess) -> Result<(), BridgeError> {
    if !dir.is_absolute() {
        return Err(BridgeError::new("Docker bridge directory must be absolute"));
    }
    if dir.starts_with("/home") || dir.starts_with("/srv/pi") {
        return Err(BridgeError::new(
            "Docker bridge directory must be outside home and /srv/pi",
        ));
    }
    let metadata = fs::symlink_metadata(dir)
        .map_err(|_| BridgeError::new("Docker bridge directory is missing or unreadable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(BridgeError::new(
            "Docker bridge path must be a real non-symlink directory",
        ));
    }
    if metadata.uid() == 0 {
        return Err(BridgeError::new(
            "Docker bridge directory must not be root-owned",
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    match access.group_gid {
        Some(gid) => {
            if mode != GROUP_DIR_MODE || metadata.gid() != gid {
                return Err(BridgeError::new(
                    "Docker bridge directory must have mode 0750 and configured bridge group",
                ));
            }
            if let Some(owner) = access.owner_uid {
                if metadata.uid() != owner {
                    return Err(BridgeError::new(
                        "Docker bridge directory owner does not match configured publisher UID",
                    ));
                }
            } else {
                return Err(BridgeError::new(
                    "Docker bridge group mode requires configured publisher owner UID",
                ));
            }
        }
        None => {
            if mode != OWNER_DIR_MODE {
                return Err(BridgeError::new(
                    "Docker bridge directory must have owner-only mode 0700",
                ));
            }
            if let Some(owner) = access.owner_uid {
                if metadata.uid() != owner {
                    return Err(BridgeError::new(
                        "Docker bridge directory owner does not match configured owner UID",
                    ));
                }
            } else if metadata.uid() != effective_uid() {
                return Err(BridgeError::new(
                    "owner-only Docker bridge directory must belong to the reader user",
                ));
            }
        }
    }
    Ok(())
}

fn validate_snapshot_file(
    dir: &Path,
    path: &Path,
    access: &BridgeAccess,
) -> Result<(), BridgeError> {
    let dir_metadata = fs::symlink_metadata(dir)
        .map_err(|_| BridgeError::new("Docker bridge directory is missing or unreadable"))?;
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| BridgeError::new("Docker metadata snapshot is missing or unreadable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(BridgeError::new(
            "Docker metadata snapshot must be a regular non-symlink file",
        ));
    }
    if metadata.nlink() != 1 {
        return Err(BridgeError::new(
            "Docker metadata snapshot must not be hard-linked",
        ));
    }
    if metadata.len() > access.max_file_bytes as u64 {
        return Err(BridgeError::new(
            "Docker metadata snapshot exceeds maximum size",
        ));
    }
    if metadata.uid() == 0 || metadata.uid() != dir_metadata.uid() {
        return Err(BridgeError::new(
            "Docker metadata snapshot owner does not match bridge owner",
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    match access.group_gid {
        Some(gid) => {
            if mode != GROUP_FILE_MODE || metadata.gid() != gid {
                return Err(BridgeError::new(
                    "Docker metadata snapshot must have mode 0640 and configured bridge group",
                ));
            }
        }
        None => {
            if mode != OWNER_FILE_MODE {
                return Err(BridgeError::new(
                    "Docker metadata snapshot must have owner-only mode 0600",
                ));
            }
        }
    }
    Ok(())
}

/// Read and strictly validate the published Docker metadata snapshot.
pub fn read_validated_snapshot(
    dir: &Path,
    access: &BridgeAccess,
) -> Result<DockerMetadataFile, BridgeError> {
    validate_reader_directory(dir, access)?;
    let path = dir.join(SNAPSHOT_FILE_NAME);
    validate_snapshot_file(dir, &path, access)?;
    let mut options = OpenOptions::new();
    options.read(true).custom_flags(libc::O_NOFOLLOW);
    let file = options
        .open(&path)
        .map_err(|_| BridgeError::new("Docker metadata snapshot could not be opened safely"))?;
    let metadata = file
        .metadata()
        .map_err(|_| BridgeError::new("Docker metadata snapshot metadata unavailable"))?;
    if !metadata.is_file() || metadata.len() > access.max_file_bytes as u64 {
        return Err(BridgeError::new(
            "Docker metadata snapshot is invalid or oversized",
        ));
    }
    validate_snapshot_file(dir, &path, access)?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(access.max_file_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BridgeError::new("Docker metadata snapshot could not be read"))?;
    if bytes.len() > access.max_file_bytes {
        return Err(BridgeError::new(
            "Docker metadata snapshot exceeds maximum size",
        ));
    }
    let parsed: DockerMetadataFile = serde_json::from_slice(&bytes).map_err(|_| {
        BridgeError::new("Docker metadata snapshot is malformed or contains unknown fields")
    })?;
    parsed
        .validate()
        .map_err(|_| BridgeError::new("Docker metadata snapshot failed validation"))?;
    Ok(parsed)
}

/// Atomically publish a snapshot file into an already validated directory.
pub fn write_snapshot_atomic(
    dir: &Path,
    snapshot: &DockerMetadataFile,
    group_gid: Option<u32>,
    owner_uid: u32,
) -> Result<(), BridgeError> {
    validate_publisher_directory(dir, group_gid, owner_uid)?;
    snapshot
        .validate()
        .map_err(|_| BridgeError::new("Docker metadata snapshot failed validation"))?;
    let bytes = serde_json::to_vec(snapshot)
        .map_err(|_| BridgeError::new("failed to encode Docker metadata snapshot"))?;
    let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp_path = dir.join(format!(
        ".snapshot.{}.{}.{}.tmp",
        std::process::id(),
        nonce,
        seq
    ));
    let mode = if group_gid.is_some() {
        GROUP_FILE_MODE
    } else {
        OWNER_FILE_MODE
    };

    let result = (|| -> Result<(), BridgeError> {
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create_new(true)
            .mode(mode)
            .custom_flags(libc::O_NOFOLLOW);
        let mut file = options
            .open(&temp_path)
            .map_err(|_| BridgeError::new("failed to create temporary snapshot"))?;
        if let Some(gid) = group_gid {
            set_fd_owner(&file, owner_uid, gid)?;
        }
        file.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|_| BridgeError::new("failed to set snapshot permissions"))?;
        file.write_all(&bytes)
            .map_err(|_| BridgeError::new("failed to write snapshot"))?;
        file.sync_all()
            .map_err(|_| BridgeError::new("failed to fsync snapshot"))?;
        drop(file);
        let final_path = dir.join(SNAPSHOT_FILE_NAME);
        fs::rename(&temp_path, &final_path)
            .map_err(|_| BridgeError::new("failed to atomically replace snapshot"))?;
        if let Ok(dir_file) = File::open(dir) {
            let _ = dir_file.sync_all();
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

fn set_fd_owner(file: &File, uid: u32, gid: u32) -> Result<(), BridgeError> {
    use std::os::unix::io::AsRawFd;
    if let Ok(metadata) = file.metadata() {
        if metadata.uid() == uid && metadata.gid() == gid {
            return Ok(());
        }
    }
    let path = CString::new(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .map_err(|_| BridgeError::new("invalid descriptor path"))?;
    // SAFETY: valid descriptor is open for this scope and path has no NUL.
    let result = unsafe { libc::fchownat(libc::AT_FDCWD, path.as_ptr(), uid, gid, 0) };
    if result != 0 {
        return Err(BridgeError::new(
            "failed to set snapshot owner/group permissions",
        ));
    }
    Ok(())
}

/// Build additive status from a validated Docker snapshot and current time.
#[must_use]
pub fn build_docker_status(
    snapshot: &DockerMetadataFile,
    now_unix_ms: u64,
    stale_after: Duration,
) -> DockerMetadataStatus {
    let age_ms = now_unix_ms.saturating_sub(snapshot.published_at_unix_ms);
    let stale_after_ms = u64::try_from(stale_after.as_millis()).unwrap_or(u64::MAX);
    let freshness = if age_ms <= stale_after_ms {
        SnapshotFreshness::Fresh
    } else {
        SnapshotFreshness::Stale
    };
    DockerMetadataStatus {
        source: DockerMetadataSource::Bridge,
        freshness,
        published_at_unix_ms: Some(snapshot.published_at_unix_ms),
        snapshot_age_seconds: Some(age_ms / 1000),
        sequence: Some(snapshot.sequence),
        publisher_version: Some(snapshot.publisher_version.clone()),
        partial: snapshot.partial,
        truncated: snapshot.truncated,
        error: snapshot.docker.reason.clone(),
    }
}

/// Effective UID of the current process.
#[must_use]
pub fn effective_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions.
    unsafe { libc::geteuid() }
}

/// Effective GID of the current process.
#[must_use]
pub fn effective_gid() -> u32 {
    // SAFETY: `getegid` has no preconditions.
    unsafe { libc::getegid() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::{
        CollectionEnvironment, ContainerHealth, ContainerRecord, ContainerState,
        ContainerStatistics, DockerAvailability, DockerStatus, MetricStatus, MetricValue,
    };
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempBridge(PathBuf);

    impl TempBridge {
        fn new(label: &str, mode: u32) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "moto-docker-bridge-test-{}-{}-{label}",
                std::process::id(),
                id
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempBridge {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn statistics() -> ContainerStatistics {
        ContainerStatistics {
            sampled_at_unix_ms: Some(1_000),
            cpu_percent: MetricValue::available(1.0),
            memory_used_bytes: MetricValue::available(0),
            memory_limit_bytes: MetricValue::available(0),
            memory_usage_percent: MetricValue::unavailable(
                MetricStatus::Unavailable,
                "fixture unavailable",
            ),
        }
    }

    fn snapshot(published_at: u64) -> DockerMetadataFile {
        DockerMetadataFile {
            schema_version: 1,
            publisher_version: "0.1.0".to_owned(),
            sequence: 1,
            published_at_unix_ms: published_at,
            collected_at_unix_ms: published_at,
            environment: CollectionEnvironment::Host,
            docker: DockerAvailability {
                status: DockerStatus::Available,
                reason: None,
            },
            containers: vec![ContainerRecord {
                id: "0123456789abcdef".to_owned(),
                name: "fixture".to_owned(),
                image: "fixture:latest".to_owned(),
                state: ContainerState::Running,
                health: ContainerHealth::Healthy,
                created_at_unix_ms: Some(1),
                uptime_seconds: Some(10),
                devcontainer: false,
                shared_service: None,
                ports: Some(vec![]),
                statistics: statistics(),
            }],
            running_count: 1,
            stopped_count: 0,
            partial: false,
            truncated: false,
        }
    }

    #[test]
    fn round_trips_owner_only_snapshot_and_derives_stale() {
        let dir = TempBridge::new("owner", 0o700);
        let uid = effective_uid();
        let original = snapshot(1_000_000);
        write_snapshot_atomic(dir.path(), &original, None, uid).expect("writes");
        let path = dir.path().join(SNAPSHOT_FILE_NAME);
        assert_eq!(
            fs::symlink_metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let access = BridgeAccess {
            group_gid: None,
            owner_uid: Some(uid),
            max_file_bytes: 262_144,
        };
        let read = read_validated_snapshot(dir.path(), &access).expect("reads");
        assert_eq!(read, original);
        let fresh = build_docker_status(&read, 1_010_000, Duration::from_secs(30));
        assert_eq!(fresh.freshness, SnapshotFreshness::Fresh);
        assert_eq!(fresh.snapshot_age_seconds, Some(10));
        let stale = build_docker_status(&read, 1_031_000, Duration::from_secs(30));
        assert_eq!(stale.freshness, SnapshotFreshness::Stale);
        assert_eq!(stale.snapshot_age_seconds, Some(31));
    }

    #[test]
    fn rejects_missing_malformed_unknown_oversized_and_unsafe_snapshots() {
        let dir = TempBridge::new("reject", 0o700);
        let uid = effective_uid();
        let access = BridgeAccess {
            group_gid: None,
            owner_uid: Some(uid),
            max_file_bytes: 1024,
        };
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        let path = dir.path().join(SNAPSHOT_FILE_NAME);
        fs::write(&path, b"{not-json").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        let mut unknown = serde_json::to_value(snapshot(1_000)).unwrap();
        unknown["extra"] = serde_json::json!(true);
        fs::write(&path, serde_json::to_vec(&unknown).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        let mut oversized = snapshot(1_000);
        oversized.publisher_version = "x".repeat(2000);
        fs::write(&path, serde_json::to_vec(&oversized).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        let other = TempBridge::new("reject-target", 0o700);
        let target = other.path().join("target.json");
        fs::write(&target, serde_json::to_vec(&snapshot(1_000)).unwrap()).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        let _ = fs::remove_file(&path);
        symlink(&target, &path).unwrap();
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&target, &path).unwrap();
        assert!(read_validated_snapshot(dir.path(), &access).is_err());
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn publisher_directory_rejects_home_symlink_mode_and_wrong_owner() {
        let uid = effective_uid();
        assert!(validate_publisher_directory(Path::new("/home/moto/example"), None, uid).is_err());
        assert!(validate_publisher_directory(Path::new("/srv/pi/example"), None, uid).is_err());
        let dir = TempBridge::new("pubmode", 0o755);
        assert!(validate_publisher_directory(dir.path(), None, uid).is_err());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(validate_publisher_directory(dir.path(), None, uid).is_ok());
        assert!(validate_publisher_directory(dir.path(), None, uid + 1).is_err());
        let link = dir.path().with_extension("link");
        symlink(dir.path(), &link).unwrap();
        assert!(validate_publisher_directory(&link, None, uid).is_err());
        let _ = fs::remove_file(link);
    }

    #[test]
    fn rejects_invalid_counts_and_metric_consistency() {
        let mut bad_counts = snapshot(1_000);
        bad_counts.running_count = 2;
        assert!(bad_counts.validate().is_err());
        let mut bad_metric = snapshot(1_000);
        bad_metric.containers[0].statistics.cpu_percent =
            MetricValue::unavailable(MetricStatus::Unavailable, "unavailable");
        bad_metric.containers[0].statistics.memory_used_bytes = MetricValue::available(0);
        assert!(bad_metric.validate().is_ok());
        bad_metric.containers[0].statistics.cpu_percent.value = Some(1.0);
        assert!(bad_metric.validate().is_err());
    }
}

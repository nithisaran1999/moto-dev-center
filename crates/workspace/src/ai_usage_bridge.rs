//! Strict validation and atomic publication for the dedicated AI usage metadata bridge.

use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    AI_USAGE_BRIDGE_FILE_NAME, AiUsageAvailability, AiUsageBridgeFile, AiUsageMetadataStatus,
    AiUsageSource, DEFAULT_AI_USAGE_MAX_FILE_BYTES, SnapshotFreshness,
};

use crate::bridge::{
    BridgeAccess, BridgeError, validate_publisher_directory, validate_reader_directory,
};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
const GROUP_FILE_MODE: u32 = 0o640;
const OWNER_FILE_MODE: u32 = 0o600;

fn validate_snapshot_file(
    dir: &Path,
    path: &Path,
    access: &BridgeAccess,
) -> Result<(), BridgeError> {
    let dir_metadata = fs::symlink_metadata(dir)
        .map_err(|_| BridgeError::new("AI usage bridge directory is missing or unreadable"))?;
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| BridgeError::new("AI usage snapshot is missing or unreadable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(BridgeError::new(
            "AI usage snapshot must be a regular non-symlink file",
        ));
    }
    if metadata.nlink() != 1 {
        return Err(BridgeError::new(
            "AI usage snapshot must not be hard-linked",
        ));
    }
    if metadata.len() > access.max_file_bytes as u64 {
        return Err(BridgeError::new("AI usage snapshot exceeds maximum size"));
    }
    if metadata.uid() == 0 || metadata.uid() != dir_metadata.uid() {
        return Err(BridgeError::new(
            "AI usage snapshot owner does not match bridge owner",
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    match access.group_gid {
        Some(gid) => {
            if mode != GROUP_FILE_MODE || metadata.gid() != gid {
                return Err(BridgeError::new(
                    "AI usage snapshot must have mode 0640 and configured bridge group",
                ));
            }
        }
        None => {
            if mode != OWNER_FILE_MODE {
                return Err(BridgeError::new(
                    "AI usage snapshot must have owner-only mode 0600",
                ));
            }
        }
    }
    Ok(())
}

/// Read and strictly validate the published dedicated AI usage snapshot.
pub fn read_validated_ai_usage_snapshot(
    dir: &Path,
    access: &BridgeAccess,
) -> Result<AiUsageBridgeFile, BridgeError> {
    validate_reader_directory(dir, access)?;
    let path = dir.join(AI_USAGE_BRIDGE_FILE_NAME);
    validate_snapshot_file(dir, &path, access)?;
    let mut options = OpenOptions::new();
    options.read(true).custom_flags(libc::O_NOFOLLOW);
    let file = options
        .open(&path)
        .map_err(|_| BridgeError::new("AI usage snapshot could not be opened safely"))?;
    let metadata = file
        .metadata()
        .map_err(|_| BridgeError::new("AI usage snapshot metadata unavailable"))?;
    if !metadata.is_file() || metadata.len() > access.max_file_bytes as u64 {
        return Err(BridgeError::new(
            "AI usage snapshot is invalid or oversized",
        ));
    }
    validate_snapshot_file(dir, &path, access)?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(access.max_file_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BridgeError::new("AI usage snapshot could not be read"))?;
    if bytes.len() > access.max_file_bytes {
        return Err(BridgeError::new("AI usage snapshot exceeds maximum size"));
    }
    let parsed: AiUsageBridgeFile = serde_json::from_slice(&bytes).map_err(|_| {
        BridgeError::new("AI usage snapshot is malformed or contains unknown fields")
    })?;
    parsed
        .validate()
        .map_err(|_| BridgeError::new("AI usage snapshot failed validation"))?;
    Ok(parsed)
}

/// Atomically publish a dedicated AI usage snapshot into a validated bridge directory.
pub fn write_ai_usage_snapshot_atomic(
    dir: &Path,
    snapshot: &AiUsageBridgeFile,
    group_gid: Option<u32>,
    owner_uid: u32,
) -> Result<(), BridgeError> {
    validate_publisher_directory(dir, group_gid, owner_uid)?;
    snapshot
        .validate()
        .map_err(|_| BridgeError::new("AI usage snapshot failed validation"))?;
    let bytes = serde_json::to_vec(snapshot)
        .map_err(|_| BridgeError::new("failed to encode AI usage snapshot"))?;
    if bytes.len() > DEFAULT_AI_USAGE_MAX_FILE_BYTES && group_gid.is_none() {
        // Callers enforce configured bounds before writing; this guards accidental huge writes.
        return Err(BridgeError::new(
            "AI usage snapshot exceeds hard size bound",
        ));
    }
    let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp_path = dir.join(format!(
        ".ai-usage.{}.{}.{}.tmp",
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
            .map_err(|_| BridgeError::new("failed to create temporary AI usage snapshot"))?;
        if let Some(gid) = group_gid {
            set_fd_owner(&file, owner_uid, gid)?;
        }
        file.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|_| BridgeError::new("failed to set AI usage snapshot permissions"))?;
        file.write_all(&bytes)
            .map_err(|_| BridgeError::new("failed to write AI usage snapshot"))?;
        file.sync_all()
            .map_err(|_| BridgeError::new("failed to fsync AI usage snapshot"))?;
        drop(file);
        let final_path = dir.join(AI_USAGE_BRIDGE_FILE_NAME);
        fs::rename(&temp_path, &final_path)
            .map_err(|_| BridgeError::new("failed to atomically replace AI usage snapshot"))?;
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

/// Build additive metadata for a validated AI usage bridge snapshot.
#[must_use]
pub fn build_ai_usage_metadata(
    file: &AiUsageBridgeFile,
    now_unix_ms: u64,
    stale_after: Duration,
) -> AiUsageMetadataStatus {
    let enabled: Vec<&moto_dev_center_core::AiUsageIntegration> = file
        .integrations
        .iter()
        .filter(|item| item.enabled)
        .collect();
    let availability = if enabled.is_empty() {
        AiUsageAvailability::Disabled
    } else if enabled
        .iter()
        .all(|item| item.status == AiUsageAvailability::Unavailable)
    {
        AiUsageAvailability::Unavailable
    } else if file.truncated
        || file.error.is_some()
        || file.project_usage.truncated
        || file.project_usage.history_truncated
        || enabled.iter().any(|item| {
            matches!(
                item.status,
                AiUsageAvailability::Partial
                    | AiUsageAvailability::Unavailable
                    | AiUsageAvailability::Unsupported
            )
        })
    {
        AiUsageAvailability::Partial
    } else {
        AiUsageAvailability::Available
    };
    let age_ms = now_unix_ms.saturating_sub(file.published_at_unix_ms);
    let stale_ms = u64::try_from(stale_after.as_millis()).unwrap_or(u64::MAX);
    let freshness = match availability {
        AiUsageAvailability::Unavailable | AiUsageAvailability::Disabled => {
            SnapshotFreshness::Unavailable
        }
        _ if age_ms <= stale_ms => SnapshotFreshness::Fresh,
        _ => SnapshotFreshness::Stale,
    };
    AiUsageMetadataStatus {
        source: AiUsageSource::Bridge,
        availability,
        freshness,
        published_at_unix_ms: Some(file.published_at_unix_ms),
        snapshot_age_seconds: Some(age_ms / 1000),
        sequence: Some(file.sequence),
        publisher_version: Some(file.publisher_version.clone()),
        partial: matches!(
            availability,
            AiUsageAvailability::Partial | AiUsageAvailability::Unavailable
        ),
        truncated: file.truncated || file.project_usage.truncated,
        history_truncated: file.project_usage.history_truncated,
        error: file
            .error
            .clone()
            .or_else(|| file.project_usage.error.clone()),
        retention_days: Some(file.retention_days),
        bucket_timezone: Some(file.bucket_timezone.clone()),
        coverage: Some(file.coverage.clone()),
    }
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
            "failed to set AI usage snapshot owner/group permissions",
        ));
    }
    Ok(())
}

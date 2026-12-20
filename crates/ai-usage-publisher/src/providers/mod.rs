//! Provider-independent types, credential boundary, and error sanitization.

use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod codex;
pub mod opencode;

/// Sanitized provider error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    /// Stable sanitized category.
    pub category: &'static str,
    /// Sanitized message safe for logs/bridge/API.
    pub message: String,
    /// Whether a retry with backoff is appropriate.
    pub retryable: bool,
    /// Provider-requested retry delay when valid.
    pub retry_after: Option<Duration>,
    /// Whether the provider/capability is unsupported (e.g., auth mode/method).
    pub unsupported: bool,
}

impl ProviderError {
    #[must_use]
    pub fn new(category: &'static str, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            category,
            message: message.into(),
            retryable,
            retry_after: None,
            unsupported: false,
        }
    }

    #[must_use]
    pub fn with_retry_after(mut self, retry_after: Option<Duration>) -> Self {
        self.retry_after = retry_after;
        self
    }

    #[must_use]
    pub fn unsupported(category: &'static str, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            retryable: false,
            retry_after: None,
            unsupported: true,
        }
    }
}

#[cfg(test)]
const OPENCODE_CREDENTIAL_ID: &str = "opencode-api-key";
const MAX_CREDENTIAL_FILE_BYTES: u64 = 4096;

/// Validate a systemd credential ID or credential reference.
#[must_use]
pub fn is_valid_credential_id(value: &str) -> bool {
    if value.is_empty() || value.len() > 128 || value == "." || value == ".." {
        return false;
    }
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphanumeric() || first == b'_') {
        return false;
    }
    bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// Resolve and read a provider credential.
///
/// Production systemd units deliver a bare credential ID resolved exclusively from
/// `CREDENTIALS_DIRECTORY`. Absolute paths remain supported only as explicit
/// development/test fixtures when no systemd credential directory is present.
pub fn read_credential_file(reference: &Path, owner_uid: u32) -> Result<String, ProviderError> {
    let runtime_dir = env::var_os("CREDENTIALS_DIRECTORY")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    read_credential_file_with_runtime_dir(reference, owner_uid, runtime_dir.as_deref())
}

fn read_credential_file_with_runtime_dir(
    reference: &Path,
    owner_uid: u32,
    runtime_dir: Option<&Path>,
) -> Result<String, ProviderError> {
    if reference.is_absolute() {
        if runtime_dir.is_some() {
            return Err(ProviderError::new(
                "credential_isolation",
                "absolute credential fixture path is not allowed with systemd credentials",
                false,
            ));
        }
        return read_absolute_credential_file(reference, owner_uid);
    }
    let id = reference.to_str().ok_or_else(|| {
        ProviderError::new("credential_id", "provider credential ID is invalid", false)
    })?;
    if !is_valid_credential_id(id) {
        return Err(ProviderError::new(
            "credential_id",
            "provider credential ID is invalid",
            false,
        ));
    }
    let runtime_dir = runtime_dir.ok_or_else(missing_runtime_credential_error)?;
    read_systemd_runtime_credential(runtime_dir, id, owner_uid)
}

fn missing_runtime_credential_error() -> ProviderError {
    ProviderError::new(
        "credential_missing",
        "provider credential file is missing or unreadable",
        false,
    )
}

fn validate_credential_content(bytes: Vec<u8>) -> Result<String, ProviderError> {
    if bytes.is_empty() || bytes.len() > MAX_CREDENTIAL_FILE_BYTES as usize {
        return Err(ProviderError::new(
            "credential_size",
            "provider credential file has invalid size",
            false,
        ));
    }
    let content = String::from_utf8(bytes)
        .map_err(|_| ProviderError::new("credential_invalid", "credential is not UTF-8", false))?;
    let trimmed = content.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(ProviderError::new(
            "credential_invalid",
            "provider credential content is invalid",
            false,
        ));
    }
    Ok(trimmed.to_owned())
}

fn read_bounded_credential(path: &Path) -> Result<String, ProviderError> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).map_err(|_| {
        ProviderError::new(
            "credential_unreadable",
            "provider credential file could not be opened safely",
            false,
        )
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_CREDENTIAL_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ProviderError::new("credential_read", "credential read failed", false))?;
    if bytes.len() as u64 > MAX_CREDENTIAL_FILE_BYTES {
        return Err(ProviderError::new(
            "credential_size",
            "provider credential file exceeds size bound",
            false,
        ));
    }
    validate_credential_content(bytes)
}

fn read_absolute_credential_file(path: &Path, owner_uid: u32) -> Result<String, ProviderError> {
    if !path.is_absolute() || path.starts_with("/srv/pi") || path.starts_with("/home") {
        return Err(ProviderError::new(
            "credential_path",
            "credential file must be an absolute restricted path outside home and /srv/pi",
            false,
        ));
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| missing_runtime_credential_error())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(ProviderError::new(
            "credential_unsafe",
            "provider credential must be a regular non-symlink file",
            false,
        ));
    }
    if metadata.len() == 0 || metadata.len() > MAX_CREDENTIAL_FILE_BYTES {
        return Err(ProviderError::new(
            "credential_size",
            "provider credential file has invalid size",
            false,
        ));
    }
    if metadata.uid() != 0 && metadata.uid() != owner_uid {
        return Err(ProviderError::new(
            "credential_owner",
            "provider credential file has unexpected owner",
            false,
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    if mode & 0o007 != 0 || mode & 0o020 != 0 {
        return Err(ProviderError::new(
            "credential_permissions",
            "provider credential file must not be world accessible or group writable",
            false,
        ));
    }
    read_bounded_credential(path)
}

fn read_systemd_runtime_credential(
    runtime_dir: &Path,
    credential_id: &str,
    owner_uid: u32,
) -> Result<String, ProviderError> {
    if !runtime_dir.is_absolute()
        || runtime_dir.starts_with("/home")
        || runtime_dir.starts_with("/srv/pi")
    {
        return Err(ProviderError::new(
            "credential_runtime_path",
            "systemd credential directory must be an absolute restricted path",
            false,
        ));
    }
    let dir_metadata =
        fs::symlink_metadata(runtime_dir).map_err(|_| missing_runtime_credential_error())?;
    if dir_metadata.file_type().is_symlink() || !dir_metadata.is_dir() {
        return Err(ProviderError::new(
            "credential_runtime_unsafe",
            "systemd credential directory must be a real non-symlink directory",
            false,
        ));
    }
    if dir_metadata.uid() != 0 && dir_metadata.uid() != owner_uid {
        return Err(ProviderError::new(
            "credential_runtime_owner",
            "systemd credential directory has unexpected owner",
            false,
        ));
    }
    let dir_mode = dir_metadata.permissions().mode() & 0o7777;
    if dir_mode & 0o007 != 0 || dir_mode & 0o022 != 0 || dir_mode & 0o550 == 0 {
        return Err(ProviderError::new(
            "credential_runtime_permissions",
            "systemd credential directory permissions are unsafe",
            false,
        ));
    }

    let credential_path = runtime_dir.join(credential_id);
    let metadata =
        fs::symlink_metadata(&credential_path).map_err(|_| missing_runtime_credential_error())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(ProviderError::new(
            "credential_runtime_unsafe",
            "systemd credential must be a regular non-symlink file",
            false,
        ));
    }
    if metadata.len() == 0 || metadata.len() > MAX_CREDENTIAL_FILE_BYTES {
        return Err(ProviderError::new(
            "credential_size",
            "provider credential file has invalid size",
            false,
        ));
    }
    if metadata.uid() != 0 && metadata.uid() != owner_uid {
        return Err(ProviderError::new(
            "credential_owner",
            "provider credential file has unexpected owner",
            false,
        ));
    }
    let mode = metadata.permissions().mode() & 0o7777;
    if mode & 0o007 != 0 || mode & 0o022 != 0 || mode & 0o440 == 0 {
        return Err(ProviderError::new(
            "credential_permissions",
            "provider credential file must not be world accessible or group writable",
            false,
        ));
    }
    read_bounded_credential(&credential_path)
}

/// Parse a strict UTC RFC3339 timestamp into Unix seconds.
pub fn parse_rfc3339_utc_secs(value: &str) -> Option<u64> {
    // Accept `YYYY-MM-DDTHH:MM:SS(.fraction)?Z`.
    if value.len() < 20 || !value.ends_with('Z') {
        return None;
    }
    let bytes = value.as_bytes();
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let day = &value[0..10];
    let epoch_day = moto_dev_center_workspace::ai_usage::parse_day(day)?;
    let hour: i64 = value[11..13].parse().ok()?;
    let minute: i64 = value[14..16].parse().ok()?;
    let second: i64 = value[17..19].parse().ok()?;
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second) {
        return None;
    }
    let seconds = epoch_day
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + minute * 60 + second)?;
    u64::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(mode: u32) -> Self {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("moto-credential-unit-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_secret(path: &Path, mode: u32) {
        fs::write(path, b"synthetic-runtime-secret-not-real\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn accepts_legitimate_systemd_runtime_credential_layout() {
        let uid = crate::config::effective_uid();
        let dir = TempDir::new(0o700);
        let secret = dir.path().join(OPENCODE_CREDENTIAL_ID);
        write_secret(&secret, 0o400);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        assert_eq!(
            read_credential_file_with_runtime_dir(
                Path::new(OPENCODE_CREDENTIAL_ID),
                uid,
                Some(dir.path())
            )
            .unwrap(),
            "synthetic-runtime-secret-not-real"
        );
        // Also accept a read-only root/group credential layout in a traversable directory.
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o550)).unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o440)).unwrap();
        assert!(
            read_credential_file_with_runtime_dir(
                Path::new(OPENCODE_CREDENTIAL_ID),
                uid,
                Some(dir.path())
            )
            .is_ok()
        );
    }

    #[test]
    fn runtime_credential_missing_or_invalid_fails_closed_without_fallback() {
        let uid = crate::config::effective_uid();
        let dir = TempDir::new(0o700);
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(dir.path()),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_missing");
        assert_eq!(
            error.message,
            "provider credential file is missing or unreadable"
        );
        // No systemd credential directory: relative ID fails closed, absolute dev fixture remains explicit.
        let fixture_dir = TempDir::new(0o700);
        let fixture = fixture_dir.path().join("opencode-api-key");
        write_secret(&fixture, 0o400);
        let error =
            read_credential_file_with_runtime_dir(Path::new(OPENCODE_CREDENTIAL_ID), uid, None)
                .unwrap_err();
        assert_eq!(error.category, "credential_missing");
        assert!(read_credential_file_with_runtime_dir(&fixture, uid, None).is_ok());
        // Once CREDENTIALS_DIRECTORY is present, absolute dev fixture paths are rejected (no fallback).
        let error =
            read_credential_file_with_runtime_dir(&fixture, uid, Some(dir.path())).unwrap_err();
        assert_eq!(error.category, "credential_isolation");
        // Invalid credential IDs are rejected.
        assert!(
            read_credential_file_with_runtime_dir(Path::new("../escape"), uid, Some(dir.path()))
                .is_err()
        );
        assert!(!is_valid_credential_id(""));
        assert!(!is_valid_credential_id("../escape"));
        assert!(is_valid_credential_id(OPENCODE_CREDENTIAL_ID));
    }

    #[test]
    fn runtime_credential_rejects_unsafe_permissions_symlinks_and_wrong_size() {
        let uid = crate::config::effective_uid();
        // World-accessible runtime directory.
        let dir = TempDir::new(0o755);
        let secret = dir.path().join(OPENCODE_CREDENTIAL_ID);
        write_secret(&secret, 0o400);
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(dir.path()),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_runtime_permissions");

        // Group-writable directory.
        let dir = TempDir::new(0o720);
        let secret = dir.path().join(OPENCODE_CREDENTIAL_ID);
        write_secret(&secret, 0o400);
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(dir.path()),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_runtime_permissions");

        // Symlinked runtime directory.
        let target = TempDir::new(0o700);
        write_secret(&target.path().join(OPENCODE_CREDENTIAL_ID), 0o400);
        fs::set_permissions(target.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let link_parent = TempDir::new(0o700);
        let link = link_parent.path().join("credential-link");
        symlink(target.path(), &link).unwrap();
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(&link),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_runtime_unsafe");

        // Insecure file mode.
        let dir = TempDir::new(0o700);
        let secret = dir.path().join(OPENCODE_CREDENTIAL_ID);
        write_secret(&secret, 0o644);
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(dir.path()),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_permissions");

        // Symlinked credential file.
        fs::remove_file(&secret).unwrap();
        let target_file = dir.path().join("real-secret");
        write_secret(&target_file, 0o400);
        let secret_link = dir.path().join(OPENCODE_CREDENTIAL_ID);
        symlink(&target_file, &secret_link).unwrap();
        let error = read_credential_file_with_runtime_dir(
            Path::new(OPENCODE_CREDENTIAL_ID),
            uid,
            Some(dir.path()),
        )
        .unwrap_err();
        assert_eq!(error.category, "credential_runtime_unsafe");

        // Empty, oversized, multiline/whitespace content fail closed.
        fs::remove_file(&secret_link).unwrap();
        write_secret(&secret, 0o600);
        fs::write(&secret, b"").unwrap();
        assert_eq!(
            read_credential_file_with_runtime_dir(
                Path::new(OPENCODE_CREDENTIAL_ID),
                uid,
                Some(dir.path())
            )
            .unwrap_err()
            .category,
            "credential_size"
        );
        fs::write(&secret, vec![b'a'; 5000]).unwrap();
        assert_eq!(
            read_credential_file_with_runtime_dir(
                Path::new(OPENCODE_CREDENTIAL_ID),
                uid,
                Some(dir.path())
            )
            .unwrap_err()
            .category,
            "credential_size"
        );
        fs::write(&secret, b"two tokens\n").unwrap();
        assert_eq!(
            read_credential_file_with_runtime_dir(
                Path::new(OPENCODE_CREDENTIAL_ID),
                uid,
                Some(dir.path())
            )
            .unwrap_err()
            .category,
            "credential_invalid"
        );
    }

    #[test]
    fn explicit_dev_fixture_path_still_validates_restrictions() {
        let uid = crate::config::effective_uid();
        let dir = TempDir::new(0o700);
        let fixture = dir.path().join("opencode-api-key");
        write_secret(&fixture, 0o400);
        assert!(read_credential_file_with_runtime_dir(&fixture, uid, None).is_ok());
        fs::set_permissions(&fixture, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            read_credential_file_with_runtime_dir(&fixture, uid, None)
                .unwrap_err()
                .category,
            "credential_permissions"
        );
    }
}

//! Process-level least-privilege checks for the Docker metadata publisher.

use std::io;
use std::ptr;

use crate::PublisherConfig;

/// Environment flag set by the production unit to require isolation.
pub const REQUIRE_ISOLATION_ENV: &str = "MOTO_DOCKER_REQUIRE_ISOLATION";

const PR_CAPBSET_READ: libc::c_int = 23;
const PR_GET_NO_NEW_PRIVS: libc::c_int = 39;
const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;

#[repr(C)]
struct CapHeader {
    version: u32,
    pid: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

/// Enforce production runtime isolation before any Docker socket or bridge use.
pub fn enforce_process_isolation(config: &PublisherConfig) -> Result<(), String> {
    let euid = effective_uid();
    let egid = effective_gid();
    if euid == 0 || egid == 0 {
        return Err("Docker publisher must not run as root".to_owned());
    }
    if !config.require_isolation {
        return Ok(());
    }
    let Some(expected_gid) = config.bridge_group_gid else {
        return Err(format!(
            "{REQUIRE_ISOLATION_ENV}=true requires {0}",
            crate::DOCKER_METADATA_GROUP_ENV
        ));
    };
    if egid != expected_gid {
        return Err(format!(
            "Docker publisher primary GID {egid} does not match bridge group GID {expected_gid}"
        ));
    }
    let docker_gid = resolve_docker_group_gid()?;
    let groups = supplementary_groups()?;
    validate_supplementary_groups(&groups, docker_gid, expected_gid)?;
    let header = CapHeader {
        version: LINUX_CAPABILITY_VERSION_3,
        pid: 0,
    };
    let mut caps = [CapData::default(); 2];
    // SAFETY: header and output array are valid for the syscall.
    let result = unsafe {
        libc::syscall(
            libc::SYS_capget,
            &header as *const CapHeader,
            caps.as_mut_ptr(),
        )
    };
    if result != 0 {
        return Err(format!(
            "failed to verify Docker publisher capabilities: {}",
            io::Error::last_os_error()
        ));
    }
    if caps
        .iter()
        .any(|cap| cap.effective != 0 || cap.permitted != 0 || cap.inheritable != 0)
    {
        return Err("Docker publisher process capability sets are not empty".to_owned());
    }
    // Verify bounding set has no capabilities.
    for cap in 0..=64 {
        // SAFETY: querying capability number has no pointer arguments.
        let present = unsafe {
            libc::prctl(
                PR_CAPBSET_READ,
                cap as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            )
        };
        if present == 1 {
            return Err(format!(
                "Docker publisher bounding capability {cap} remains set"
            ));
        }
        if present < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINVAL) {
                continue;
            }
            return Err(format!(
                "failed to verify Docker publisher capability {cap}: {error}"
            ));
        }
    }
    // SAFETY: prctl with no pointer arguments.
    let no_new_privs = unsafe {
        libc::prctl(
            PR_GET_NO_NEW_PRIVS,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    };
    if no_new_privs != 1 {
        return Err("Docker publisher no-new-privileges is not set".to_owned());
    }
    // Verify expected primary GID one more time after checks.
    if effective_uid() == 0 || effective_gid() == 0 {
        return Err("Docker publisher resolved to root identity".to_owned());
    }
    Ok(())
}

fn validate_supplementary_groups(
    observed: &[u32],
    docker_gid: u32,
    expected_primary_gid: u32,
) -> Result<(), String> {
    let missing_expected = !observed.contains(&docker_gid);
    let unexpected: Vec<u32> = observed
        .iter()
        .copied()
        .filter(|gid| *gid != docker_gid && *gid != expected_primary_gid)
        .collect();
    if missing_expected || !unexpected.is_empty() {
        return Err(format!(
            "supplementary GID validation failed: expected={docker_gid}, allowed_primary={expected_primary_gid}, observed={observed:?}, missing_expected={missing_expected}, unexpected={unexpected:?}"
        ));
    }
    Ok(())
}

fn resolve_docker_group_gid() -> Result<u32, String> {
    let name =
        std::ffi::CString::new("docker").map_err(|_| "invalid docker group name".to_owned())?;
    // SAFETY: `getgrnam` reads a valid NUL-terminated string.
    let gid = unsafe {
        let entry = libc::getgrnam(name.as_ptr());
        if entry.is_null() {
            None
        } else {
            Some((*entry).gr_gid)
        }
    };
    match gid {
        Some(gid) if gid != 0 => Ok(gid),
        Some(_) => Err("docker group must not be root GID 0".to_owned()),
        None => Err("docker group does not exist for Docker publisher isolation".to_owned()),
    }
}

fn supplementary_groups() -> Result<Vec<u32>, String> {
    // SAFETY: querying group count with null buffer is valid.
    let count = unsafe { libc::getgroups(0, ptr::null_mut()) };
    if count < 0 {
        return Err(format!(
            "failed to query supplementary groups: {}",
            io::Error::last_os_error()
        ));
    }
    let mut groups = vec![0 as libc::gid_t; count as usize];
    if count > 0 {
        // SAFETY: buffer has capacity for count GIDs.
        let filled = unsafe { libc::getgroups(count, groups.as_mut_ptr()) };
        if filled < 0 {
            return Err(format!(
                "failed to read supplementary groups: {}",
                io::Error::last_os_error()
            ));
        }
        groups.truncate(filled as usize);
    }
    Ok(groups)
}

fn effective_uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

fn effective_gid() -> u32 {
    // SAFETY: getegid has no preconditions.
    unsafe { libc::getegid() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PublisherConfig;
    use std::path::PathBuf;
    use std::time::Duration;

    fn config(require: bool) -> PublisherConfig {
        PublisherConfig {
            bridge_dir: PathBuf::from("/tmp/docker-bridge"),
            bridge_group_gid: Some(effective_gid()),
            owner_uid: effective_uid(),
            publish_interval: Duration::from_secs(5),
            timeout: Duration::from_millis(750),
            max_file_bytes: 262_144,
            shared_services: Vec::new(),
            socket_path: PathBuf::from("/var/run/docker.sock"),
            require_isolation: require,
        }
    }

    #[test]
    fn optional_development_isolation_is_non_fatal_and_requires_non_root() {
        assert!(enforce_process_isolation(&config(false)).is_ok());
    }

    #[test]
    fn supplementary_group_validation_allows_docker_only_or_docker_plus_primary() {
        assert!(validate_supplementary_groups(&[969], 969, 963).is_ok());
        assert!(validate_supplementary_groups(&[969, 963], 969, 963).is_ok());
        assert!(validate_supplementary_groups(&[963, 969], 969, 963).is_ok());
    }

    #[test]
    fn supplementary_group_validation_requires_docker_and_rejects_unexpected_gids() {
        let missing = validate_supplementary_groups(&[963], 969, 963)
            .expect_err("missing docker GID must fail");
        assert!(missing.contains("expected=969"));
        assert!(missing.contains("allowed_primary=963"));
        assert!(missing.contains("observed=[963]"));
        assert!(missing.contains("missing_expected=true"));
        assert!(missing.contains("unexpected=[]"));

        let unexpected = validate_supplementary_groups(&[969, 963, 2000, 2001], 969, 963)
            .expect_err("unexpected GIDs must fail");
        assert!(unexpected.contains("expected=969"));
        assert!(unexpected.contains("allowed_primary=963"));
        assert!(unexpected.contains("observed=[969, 963, 2000, 2001]"));
        assert!(unexpected.contains("missing_expected=false"));
        assert!(unexpected.contains("unexpected=[2000, 2001]"));
        assert!(!unexpected.contains("docker"));
    }

    #[test]
    fn required_isolation_fails_closed_without_docker_group_capabilities() {
        let error = enforce_process_isolation(&config(true))
            .expect_err("unprivileged test process cannot satisfy production isolation");
        assert!(
            error.contains("docker group")
                || error.contains("capabilit")
                || error.contains("supplementary")
                || error.contains("GID")
        );
    }
}

//! Process-level least-privilege enforcement for production publisher runs.
//!
//! systemd's `SupplementaryGroups=` extends a user's existing supplementary
//! groups rather than removing memberships from the system group database.
//! Production therefore grants only CAP_SETGID/CAP_SETPCAP transiently and this
//! startup path clears all supplementary groups, drops capabilities from the
//! bounding/ambient/permitted/effective/inheritable sets, and enforces
//! close-on-exec no-new-privileges before any project root is read or bridge
//! snapshot is written.

use std::io;
use std::ptr;

use crate::PublisherConfig;

/// Environment flag set by the production systemd unit to require isolation.
pub const REQUIRE_ISOLATION_ENV: &str = "MOTO_WORKSPACE_REQUIRE_ISOLATION";

const PR_CAPBSET_READ: libc::c_int = 23;
const PR_CAPBSET_DROP: libc::c_int = 24;
const PR_SET_NO_NEW_PRIVS: libc::c_int = 38;
const PR_GET_NO_NEW_PRIVS: libc::c_int = 39;
const PR_CAP_AMBIENT: libc::c_int = 47;
const PR_CAP_AMBIENT_IS_SET: libc::c_ulong = 1;
const PR_CAP_AMBIENT_CLEAR_ALL: libc::c_ulong = 4;
const CAP_SETGID: libc::c_int = 6;
const CAP_SETPCAP: libc::c_int = 8;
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

/// Enforce production least privilege before configuration paths are used.
pub fn enforce_process_isolation(config: &PublisherConfig) -> Result<(), String> {
    let euid = effective_uid();
    if euid == 0 {
        return Err("workspace publisher must not run as root".to_owned());
    }
    if !config.require_isolation {
        return Ok(());
    }
    let Some(expected_gid) = config.bridge_group_gid else {
        return Err(format!(
            "{REQUIRE_ISOLATION_ENV}=true requires MOTO_WORKSPACE_METADATA_GROUP"
        ));
    };
    let egid = effective_gid();
    if egid != expected_gid {
        return Err(format!(
            "workspace publisher primary GID {egid} does not match bridge group GID {expected_gid}"
        ));
    }

    // Clear every supplementary group, including inherited user memberships
    // such as docker, tmux, or SSH-agent groups.
    // SAFETY: `setgroups(0, NULL)` has no buffer preconditions.
    let cleared = unsafe { libc::setgroups(0, ptr::null()) };
    if cleared != 0 {
        return Err(format!(
            "failed to clear supplementary groups: {}",
            io::Error::last_os_error()
        ));
    }
    // SAFETY: querying the count with a null list is valid.
    let group_count = unsafe { libc::getgroups(0, ptr::null_mut()) };
    if group_count != 0 {
        return Err(format!(
            "supplementary groups remain after clear (count={group_count})"
        ));
    }

    // Clear ambient capabilities before dropping the bounding-set capabilities
    // that were only needed for this startup transition.
    // SAFETY: `prctl` is invoked with defined integer arguments.
    let ambient_cleared = unsafe {
        libc::prctl(
            PR_CAP_AMBIENT,
            PR_CAP_AMBIENT_CLEAR_ALL,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    };
    if ambient_cleared != 0 {
        return Err(format!(
            "failed to clear ambient capabilities: {}",
            io::Error::last_os_error()
        ));
    }

    for cap in [CAP_SETGID, CAP_SETPCAP] {
        // SAFETY: dropping a capability from the bounding set requires no
        // pointer arguments.
        let dropped = unsafe {
            libc::prctl(
                PR_CAPBSET_DROP,
                cap as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            )
        };
        if dropped != 0 {
            return Err(format!(
                "failed to drop capability {cap} from bounding set: {}",
                io::Error::last_os_error()
            ));
        }
    }
    verify_no_bounding_capabilities()?;

    // Clear inheritable/permitted/effective capability sets.
    let header = CapHeader {
        version: LINUX_CAPABILITY_VERSION_3,
        pid: 0,
    };
    let zero_caps = [CapData::default(); 2];
    // SAFETY: header and array are valid for the duration of the syscall.
    let capset = unsafe {
        libc::syscall(
            libc::SYS_capset,
            &header as *const CapHeader,
            zero_caps.as_ptr(),
        )
    };
    if capset != 0 {
        return Err(format!(
            "failed to clear process capabilities: {}",
            io::Error::last_os_error()
        ));
    }
    verify_no_effective_capabilities()?;
    verify_no_ambient_capabilities()?;

    // Enforce and verify no-new-privileges so cleared capabilities cannot be
    // regained through execve or privilege-changing file metadata.
    // SAFETY: `prctl` integer arguments are valid.
    let set_no_new_privs = unsafe {
        libc::prctl(
            PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    };
    if set_no_new_privs != 0 {
        return Err(format!(
            "failed to set no-new-privileges: {}",
            io::Error::last_os_error()
        ));
    }
    // SAFETY: querying no-new-privileges has no pointer arguments.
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
        return Err("no-new-privileges enforcement could not be verified".to_owned());
    }
    verify_non_root()?;
    Ok(())
}

fn verify_no_bounding_capabilities() -> Result<(), String> {
    for cap in 0..=64 {
        // SAFETY: querying a capability number has no pointer arguments.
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
            return Err(format!("capability {cap} remains in bounding set"));
        }
        if present < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINVAL) {
                continue;
            }
            return Err(format!(
                "failed to verify capability {cap} in bounding set: {error}"
            ));
        }
    }
    Ok(())
}

fn verify_no_effective_capabilities() -> Result<(), String> {
    for cap in 0..=64 {
        // SAFETY: querying a capability number has no pointer arguments.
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
            return Err(format!("capability {cap} remains in bounding set"));
        }
    }
    let header = CapHeader {
        version: LINUX_CAPABILITY_VERSION_3,
        pid: 0,
    };
    let mut caps = [CapData::default(); 2];
    // SAFETY: header and array are valid for the duration of the syscall.
    let result = unsafe {
        libc::syscall(
            libc::SYS_capget,
            &header as *const CapHeader,
            caps.as_mut_ptr(),
        )
    };
    if result != 0 {
        return Err(format!(
            "failed to verify process capabilities: {}",
            io::Error::last_os_error()
        ));
    }
    if caps
        .iter()
        .any(|cap| cap.effective != 0 || cap.permitted != 0 || cap.inheritable != 0)
    {
        return Err("process capability sets are not empty".to_owned());
    }
    Ok(())
}

fn verify_no_ambient_capabilities() -> Result<(), String> {
    for cap in [CAP_SETGID, CAP_SETPCAP] {
        // SAFETY: querying ambient state has no pointer arguments.
        let present = unsafe {
            libc::prctl(
                PR_CAP_AMBIENT,
                PR_CAP_AMBIENT_IS_SET,
                cap as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            )
        };
        if present != 0 {
            return Err(format!("ambient capability {cap} is still set"));
        }
    }
    Ok(())
}

fn verify_non_root() -> Result<(), String> {
    if effective_uid() == 0 || effective_gid() == 0 {
        return Err("workspace publisher resolved to root identity".to_owned());
    }
    Ok(())
}

fn effective_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions.
    unsafe { libc::geteuid() }
}

fn effective_gid() -> u32 {
    // SAFETY: `getegid` has no preconditions.
    unsafe { libc::getegid() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn config(require: bool) -> PublisherConfig {
        PublisherConfig {
            project_roots: vec![PathBuf::from("/tmp/projects")],
            gitlab_hosts: Vec::new(),
            integration_branches: Vec::new(),
            discovery_limits: Default::default(),
            openspec: Default::default(),
            agents: Default::default(),
            bridge_dir: PathBuf::from("/tmp/bridge"),
            bridge_group_gid: Some(effective_gid()),
            owner_uid: effective_uid(),
            publish_interval: std::time::Duration::from_secs(5),
            max_file_bytes: 262_144,
            require_isolation: require,
        }
    }

    #[test]
    fn optional_development_isolation_is_non_fatal_and_requires_non_root() {
        assert!(enforce_process_isolation(&config(false)).is_ok());
    }

    #[test]
    fn required_isolation_fails_closed_without_required_capabilities() {
        // The test process is unprivileged (no CAP_SETGID), so the production
        // enforcement path must fail before any root/bridge access instead of
        // silently continuing with inherited supplementary groups.
        let error = enforce_process_isolation(&config(true))
            .expect_err("unprivileged test process cannot clear inherited groups");
        assert!(
            error.contains("supplementary")
                || error.contains("primary GID")
                || error.contains("capability")
        );
    }
}

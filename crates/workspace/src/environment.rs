//! Host versus container provenance detection.

use std::fs;
use std::path::Path;

use moto_dev_center_core::CollectionEnvironment;

const DOCKERENV_PATH: &str = "/.dockerenv";
const CONTAINERENV_PATH: &str = "/run/.containerenv";
const CGROUP_PATH: &str = "/proc/1/cgroup";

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

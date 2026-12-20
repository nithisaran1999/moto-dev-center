# Spec Delta

## ADDED Requirements

### Requirement: Conditional API task state-directory permissions
The API unit SHALL receive a task state-directory write directive only when tasks are explicitly enabled, and then only for the dedicated non-symlink API-owned `0700` directory outside releases, `/home`, `/srv/pi`, and shared bridges, with owner-only database/sidecars. Disabled deployments SHALL have no task write directive or path. Existing hardening and socket isolation SHALL remain, and collector/publishers MUST NOT receive task storage access.

#### Scenario: Default-disabled unit has no task write path
- **WHEN** the API unit is installed or rendered with default-disabled task configuration
- **THEN** it contains no task state-directory write directive, no writable task path, and task endpoints report disabled

#### Scenario: Enabled unit writes only to the dedicated task directory
- **WHEN** task management is explicitly enabled
- **THEN** the unit declares the dedicated task state directory with mode `0700` owned by the API user, database/sidecar files are `0600`, and the API can write only that state path beyond its existing socket/network needs while home, repositories, releases, other runtime bridges, Docker, and tmux remain inaccessible for writing

#### Scenario: No other service gains task storage access
- **WHEN** enabled and disabled units, runtime directories, and service accounts are inspected
- **THEN** collector and all publisher units have no task state-directory path, group membership, or readable/writable task storage access

#### Scenario: Unsafe or inconsistent task state configuration fails validation
- **WHEN** validation finds a symlinked, wrongly owned, group/world-accessible, inside-home, or inside-release task state path, a task write directive while disabled, an enabled unit without the exact dedicated directive, or unexpected writable/group access for another service
- **THEN** install, upgrade, activation, or verification fails closed before weakening permissions or changing the active release

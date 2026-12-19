# Spec Delta

## MODIFIED Requirements

### Requirement: Status and verification procedures
Deployment procedures SHALL report releases, units, sockets/runtime permissions, groups, Docker/Tailscale isolation, connectivity, publisher bridge state, and collector bridge configuration. Verification SHALL check security isolation, provenance, freshness, and API/UI responses; full native-host workspace verification remains a separate approved manual procedure.

#### Scenario: Verification covers security and lifecycle
- **WHEN** an operator runs production verification
- **THEN** it checks service lifecycle/reboot enablement, host system provenance, unauthorized local socket and non-loopback network rejection, publisher bridge permissions and isolation, disabled or isolated workspace configuration, degraded collector/publisher behavior, and dashboard/API responses

#### Scenario: Verification reports missing manual permissions
- **WHEN** optional manual Pi metadata directory or native-host workspace verification has not been configured or approved
- **THEN** verification reports those items as disabled or requiring separate manual verification rather than requiring repository ACLs, home permission changes, or claiming unverified live workspace data

## ADDED Requirements

### Requirement: Install and upgrade workspace publisher and bridge
Deployment install and upgrade SHALL create or validate deployment-owned publisher prerequisites, dedicated bridge group, out-of-home runtime bridge directory, root-owned publisher and collector env files, and publisher unit. Upgrade SHALL preserve operator env files, restrict publisher roots, keep collector direct source settings blank, and keep Docker disabled.

#### Scenario: Install provisions isolated bridge deployment artifacts
- **WHEN** an operator installs the production release
- **THEN** deployment creates or validates the dedicated bridge group, runtime directory with restrictive ownership/mode, publisher unit/environment, and collector bridge configuration, without modifying `/home` permissions, repository ACLs, or global Pi/Workmux configuration

#### Scenario: Upgrade preserves operator configuration and isolation
- **WHEN** an operator upgrades from an existing installation
- **THEN** existing environment files are preserved, validation requires publisher roots restricted to explicit configured roots such as `/home/moto/projects`, collector direct sources and raw Pi bridge blank, Docker disabled, and services restart with the validated configuration

#### Scenario: Invalid publisher or bridge configuration aborts before changes
- **WHEN** validation finds a missing/insecure bridge directory or group, unexpected publisher root, collector direct workspace source, enabled Docker policy, or unsafe unit/environment state
- **THEN** install or upgrade aborts with diagnostics before changing the active release or running services

### Requirement: No home permission or per-repository ACL changes
Deployment procedures SHALL NOT change `/home` ownership or permissions, create POSIX ACLs, bind-mount repositories into the collector, or grant the collector repository/Pi directory access. The publisher SHALL read repositories only as the workspace owner through its configured roots, and only the dedicated out-of-home bridge directory SHALL be shared with the collector.

#### Scenario: Collector remains without repository or home permissions
- **WHEN** deployment installs, upgrades, verifies, rolls back, or uninstalls the workspace bridge
- **THEN** `/home` permissions/ACLs remain unchanged and the collector cannot directly read repositories, worktrees, or Pi data

#### Scenario: Bridge group sharing is limited to the bridge
- **WHEN** the dedicated bridge group is provisioned
- **THEN** it grants the collector read access only to the dedicated bridge directory and snapshot files outside `/home`, not to repositories or user configuration

### Requirement: Rollback and uninstall workspace artifacts
Rollback and uninstall procedures SHALL handle publisher units, bridge environment, bridge group, and runtime bridge directory safely. Rollback to a retained legacy release without the publisher SHALL stop/disable the publisher service while preserving isolated system monitoring; uninstall SHALL remove deployment-owned publisher/bridge artifacts only through documented flags and preserve repositories, worktrees, `/srv/pi`, Pi configuration, DevContainers, and unrelated host data.

#### Scenario: Rollback to legacy system-only release remains safe
- **WHEN** an operator rolls back to a retained release without the publisher binary
- **THEN** deployment safely stops/disables the publisher unit, validates legacy-compatible collector configuration, and keeps system monitoring available while reporting workspace metadata unavailable or disabled

#### Scenario: Uninstall preserves repositories and user configuration
- **WHEN** an operator runs the documented uninstall procedure
- **THEN** deployment-owned units/runtime bridge artifacts are removed as selected while repositories, worktrees, `/home` permissions, `/srv/pi`, Pi configuration/sessions, DevContainers, and unrelated services remain intact

### Requirement: Separate manually approved native-host verification
Live native-host workspace metadata verification SHALL be an explicitly approved manual operator procedure separate from repository checks, tests, packaging, and automated deployment. Repository automation SHALL NOT execute native deployment, modify production, create host directories, or claim live production workspace integration until that manual verification is recorded.

#### Scenario: Repository workflow does not deploy or claim host verification
- **WHEN** repository quality gates, tests, or packaging run
- **THEN** they use temporary fixtures, do not modify production services or host permissions, and do not claim native-host production workspace metadata was verified

#### Scenario: Manual native verification confirms isolation and recovery
- **WHEN** an operator explicitly approves and performs native-host verification
- **THEN** verification confirms real multi-project/worktree/OpenSpec discovery, optional opted-in Pi metadata, bridge permissions and collector isolation with `ProtectHome=yes`, native host provenance, publisher restart/stale/recovery behavior, Docker disabled, and no `/home` permission or ACL changes

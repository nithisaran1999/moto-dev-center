# deployment-operations Specification

## Purpose

Defines reproducible, validated host deployment operations for installing, upgrading, inspecting, verifying, rolling back, and uninstalling the production service without modifying existing repositories or DevContainers or performing destructive cleanup.

## Requirements

### Requirement: Reproducible deployment procedures
The repository SHALL provide documented, scripted host procedures for install, upgrade, status, verification, rollback, and uninstall that are explicit operator-invoked root actions, list host prerequisites, are safe to re-run, and target only deployment-owned releases, units, service accounts, runtime paths, and configuration. Procedures SHALL NOT install host packages or modify global Workmux or Pi configuration.

#### Scenario: Install procedure is reproducible
- **WHEN** an operator runs the documented install procedure on a host with prerequisites satisfied
- **THEN** it creates the deployment-owned release, service accounts/groups, runtime directory, units, and private-access configuration as documented without touching repositories or DevContainers

#### Scenario: Re-running status or verification is read-only
- **WHEN** an operator runs the status or verification procedure
- **THEN** it reports service, release, permission, socket, network, and provenance state without modifying host state

### Requirement: Validate configuration before service changes
Deployment procedures SHALL validate release compatibility, unit syntax, bind configuration, socket runtime directory/mode/group constraints, Docker policy, Docker publisher and bridge constraints when explicitly enabled, and required host prerequisites before installing, switching releases, or restarting services. Validation failures SHALL abort before service files or running services change.

#### Scenario: Invalid configuration aborts cleanly
- **WHEN** validation finds an incompatible binary, non-loopback bind host, unsafe socket permissions, missing required group, enabled direct Docker policy violation, or invalid Docker publisher/bridge configuration
- **THEN** the procedure exits non-zero with actionable diagnostics and leaves the active release and running services unchanged

#### Scenario: Validation passes before switching release
- **WHEN** all deployment configuration checks pass, including default-disabled or explicitly approved Docker monitoring settings
- **THEN** the procedure stages and verifies the release before atomically switching the active release and restarting the selected services

### Requirement: Preserve repositories and DevContainers
Deployment procedures SHALL NOT modify, move, prune, reset, or delete existing Git repositories, worktrees, OpenSpec files, Pi credentials, shared Pi configuration, DevContainer configuration, containers, or user home directories. They SHALL NOT provision repository or agent-workspace permissions in this change.

#### Scenario: Existing development environment is preserved
- **WHEN** an operator installs, upgrades, rolls back, or uninstalls the production service
- **THEN** repositories, worktrees, `/home` permissions/ACLs, the DevContainer, `/srv/pi`, and existing Pi configuration remain unchanged

#### Scenario: No automatic destructive cleanup
- **WHEN** install, upgrade, rollback, or uninstall runs
- **THEN** it performs no implicit removal of releases, user data, repositories, branches, containers, or service accounts and removes only explicitly selected deployment-owned artifacts

### Requirement: Status and verification procedures
Deployment procedures SHALL report releases, units, sockets/runtime permissions, groups, Docker/Tailscale isolation, connectivity, publisher bridge state, and collector bridge configuration. Verification SHALL check security isolation, provenance, freshness, and API/UI responses; full native-host workspace verification remains a separate approved manual procedure.

#### Scenario: Verification covers security and lifecycle
- **WHEN** an operator runs production verification
- **THEN** it checks service lifecycle/reboot enablement, host system provenance, unauthorized local socket and non-loopback network rejection, publisher bridge permissions and isolation, disabled or isolated workspace configuration, degraded collector/publisher behavior, and dashboard/API responses

#### Scenario: Verification reports missing manual permissions
- **WHEN** optional manual Pi metadata directory or native-host workspace verification has not been configured or approved
- **THEN** verification reports those items as disabled or requiring separate manual verification rather than requiring repository ACLs, home permission changes, or claiming unverified live workspace data

### Requirement: Safe uninstall
Uninstall SHALL stop and disable only the deployment's units and remove deployment-owned release, unit, runtime, and optionally service-account/group artifacts selected explicitly by the operator, preserving repositories, DevContainers, user data, and unrelated services. Package removal and Tailscale changes SHALL be documented as manual steps.

#### Scenario: Uninstall removes deployment artifacts only
- **WHEN** an operator runs the documented uninstall procedure
- **THEN** the production units and deployment-owned artifacts are removed while repositories, worktrees, DevContainers, `/srv/pi`, and unrelated host services remain intact

#### Scenario: No packages or global configuration are removed automatically
- **WHEN** uninstall completes
- **THEN** it has not uninstalled system packages or modified global Workmux, Pi, Tailscale, or DNS configuration automatically

### Requirement: Install and upgrade workspace publisher and bridge
Deployment install and upgrade SHALL create or validate deployment-owned workspace publisher prerequisites, dedicated bridge group, out-of-home runtime bridge directory, root-owned publisher and collector env files, and publisher unit. Upgrade SHALL preserve operator env files, restrict publisher roots, keep collector direct source settings blank, and keep Docker monitoring disabled unless an operator has already explicitly enabled a valid Docker publisher and bridge configuration.

#### Scenario: Install provisions isolated bridge deployment artifacts
- **WHEN** an operator installs the production release
- **THEN** deployment creates or validates the dedicated workspace bridge group, runtime directory with restrictive ownership/mode, publisher unit/environment, and collector workspace bridge configuration, while leaving Docker monitoring disabled by default and without modifying `/home` permissions, repository ACLs, or global Pi/Workmux configuration

#### Scenario: Upgrade preserves operator configuration and isolation
- **WHEN** an operator upgrades from an existing installation
- **THEN** existing workspace environment files are preserved, validation requires publisher roots restricted to explicit configured roots, collector direct workspace sources and raw Pi bridge blank, no API/collector direct Docker enablement, and services restart with the validated configuration while previously explicit valid Docker activation may be preserved but never enabled implicitly

#### Scenario: Invalid publisher or bridge configuration aborts before changes
- **WHEN** validation finds a missing or insecure bridge directory or group, unexpected publisher root, collector direct workspace source, enabled direct Docker policy, or unsafe unit/environment state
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

### Requirement: Explicit operator-approved Docker monitoring activation
Deployment configuration SHALL provide explicit operator-invoked activation and disablement for Docker monitoring requiring Docker socket risk acceptance. Activation SHALL provision only the dedicated Docker metadata publisher service, account, bridge, and collector read-only bridge configuration, and MUST NOT grant Docker access to API, collector, workspace publisher, or direct collector Docker mode.

#### Scenario: Default deployment leaves Docker disabled
- **WHEN** install, upgrade, package, status, or verify runs without explicit Docker activation approval
- **THEN** Docker monitoring remains disabled, the publisher unit is not enabled or started, and no Docker bridge is configured for the collector

#### Scenario: Operator explicitly enables Docker monitoring
- **WHEN** an operator invokes the documented activation with explicit risk acceptance after prerequisites are available
- **THEN** deployment validates fixed socket/bridge settings and group/unit isolation, enables and starts only the Docker publisher, configures the collector read-only bridge source, and records the sanitized activation state without changing other services or host Docker configuration

#### Scenario: Operator disables Docker monitoring
- **WHEN** an operator explicitly disables Docker monitoring
- **THEN** the publisher service is stopped and disabled, the collector returns to Docker disabled without socket access, and workspace metadata/Pi bridge configuration and permissions remain unchanged

#### Scenario: Activation preserves unrelated host and deployment state
- **WHEN** Docker monitoring is enabled or disabled
- **THEN** host Docker daemon configuration, repositories, home permissions, DevContainers, Pi data, workspace bridge, and unrelated service units and environment files remain unchanged

### Requirement: Docker deployment validation, status, and verification
Status and read-only verification SHALL report whether Docker monitoring is disabled or explicitly enabled, Docker publisher service state, Docker bridge directory/group/ownership/permissions, snapshot freshness, and isolation of API, collector, workspace publisher, and Docker publisher accounts and units. Verification SHALL fail closed on Docker socket/group grants to unauthorized services or unsafe bridge configuration.

#### Scenario: Disabled status is reported truthfully
- **WHEN** verification runs with Docker monitoring disabled
- **THEN** it reports Docker disabled with no publisher process, no Docker bridge required, and no Docker group or socket access for any production service

#### Scenario: Enabled status verifies isolation and freshness
- **WHEN** verification runs with Docker monitoring explicitly enabled
- **THEN** it confirms only the dedicated publisher account has Docker socket access, the publisher unit is sandboxed, the bridge directory/file permissions are restrictive, API/collector/workspace publisher remain without Docker privilege, and snapshot state/freshness matches the collector and API

#### Scenario: Unsafe Docker configuration fails verification
- **WHEN** verification detects API, collector, or workspace publisher Docker group/socket access, unsafe bridge permissions, direct collector Docker enablement, or a generic proxy/listener
- **THEN** verification exits non-zero with diagnostics without modifying host state

### Requirement: Docker publisher rollback and uninstall
Rollback SHALL safely handle retained releases with or without the Docker metadata publisher. Rolling back to a release without the publisher SHALL stop and disable the publisher service and preserve isolated system and workspace monitoring; uninstall SHALL remove deployment-owned Docker publisher unit/env/runtime artifacts only through explicit operator-selected deployment actions and preserve repositories, home permissions, DevContainers, Pi data, workspace bridge, and unrelated services.

#### Scenario: Rollback to release without Docker publisher
- **WHEN** an operator rolls back to a retained compatible release that lacks the Docker metadata publisher binary or unit support
- **THEN** deployment disables and stops the Docker publisher service, ensures the collector has no direct Docker socket access and reports Docker disabled/unavailable rather than failing, and preserves system and workspace monitoring

#### Scenario: Rollback validation failure leaves active deployment unchanged
- **WHEN** a requested rollback cannot safely reconcile configured Docker monitoring with the target release
- **THEN** rollback fails clearly and leaves the active release, services, and Docker isolation state unchanged

#### Scenario: Uninstall preserves user and unrelated host data
- **WHEN** an operator uninstalls the deployment with deployment-owned cleanup options
- **THEN** Docker publisher unit/env/runtime artifacts and deployment-owned accounts are removed only when explicitly selected, while repositories, worktrees, `/home` permissions and ACLs, `/srv/pi`, Pi configuration/sessions, workspace bridge, DevContainers, the host Docker daemon, and unrelated services remain intact

### Requirement: Docker deployment fixture tests
Automated deployment tests SHALL use temporary roots and fixture releases/users/groups without invoking real systemd or Docker on the host. They SHALL cover default-disabled install/upgrade, explicit activation, disablement, unit and env validation, permission/group isolation, rejection of direct collector Docker or unauthorized Docker group access, rollback to releases with and without the Docker publisher, rollback failure atomicity, and uninstall preservation.

#### Scenario: Deployment fixture suite verifies Docker lifecycle
- **WHEN** deployment script tests run
- **THEN** they verify the complete disabled, activated, disabled-again, rollback, and uninstall matrix using temporary fixtures and assert no host permissions, services, or Docker state are modified

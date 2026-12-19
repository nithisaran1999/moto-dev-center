# Spec Delta

## MODIFIED Requirements

### Requirement: Validate configuration before service changes
Deployment procedures SHALL validate release compatibility, unit syntax, bind configuration, socket runtime directory/mode/group constraints, Docker policy, Docker publisher and bridge constraints when explicitly enabled, and required host prerequisites before installing, switching releases, or restarting services. Validation failures SHALL abort before service files or running services change.

#### Scenario: Invalid configuration aborts cleanly
- **WHEN** validation finds an incompatible binary, non-loopback bind host, unsafe socket permissions, missing required group, enabled direct Docker policy violation, or invalid Docker publisher/bridge configuration
- **THEN** the procedure exits non-zero with actionable diagnostics and leaves the active release and running services unchanged

#### Scenario: Validation passes before switching release
- **WHEN** all deployment configuration checks pass, including default-disabled or explicitly approved Docker monitoring settings
- **THEN** the procedure stages and verifies the release before atomically switching the active release and restarting the selected services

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

## ADDED Requirements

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

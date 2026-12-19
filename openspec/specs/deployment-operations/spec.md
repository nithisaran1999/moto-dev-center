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
Deployment procedures SHALL validate release compatibility, unit syntax, bind configuration, socket runtime directory/mode/group constraints, Docker-disablement policy, and required host prerequisites before installing, switching releases, or restarting services. Validation failures SHALL abort before service files or running services change.

#### Scenario: Invalid configuration aborts cleanly
- **WHEN** validation finds an incompatible binary, non-loopback bind host, unsafe socket permissions, missing required group, or enabled Docker policy violation
- **THEN** the procedure exits non-zero with actionable diagnostics and leaves the active release and running services unchanged

#### Scenario: Validation passes before switching release
- **WHEN** all deployment configuration checks pass
- **THEN** the procedure stages and verifies the release before atomically switching the active release and restarting services

### Requirement: Preserve repositories and DevContainers
Deployment procedures SHALL NOT modify, move, prune, reset, or delete existing Git repositories, worktrees, OpenSpec files, Pi credentials, shared Pi configuration, DevContainer configuration, containers, or user home directories. They SHALL NOT provision repository or agent-workspace permissions in this change.

#### Scenario: Existing development environment is preserved
- **WHEN** an operator installs, upgrades, rolls back, or uninstalls the production service
- **THEN** repositories, worktrees, `/home` permissions/ACLs, the DevContainer, `/srv/pi`, and existing Pi configuration remain unchanged

#### Scenario: No automatic destructive cleanup
- **WHEN** install, upgrade, rollback, or uninstall runs
- **THEN** it performs no implicit removal of releases, user data, repositories, branches, containers, or service accounts and removes only explicitly selected deployment-owned artifacts

### Requirement: Status and verification procedures
Deployment procedures SHALL report release version, unit states, loopback listener, socket/runtime permissions, group membership, Docker isolation, Tailscale Serve/Funnel state, release compatibility, and collector/API connectivity. Verification SHALL check unauthorized socket/network rejection, native host system provenance, system-only disabled integrations, disconnected collector behavior, and dashboard/API responses; workspace metadata verification is deferred.

#### Scenario: Verification covers security and lifecycle
- **WHEN** an operator runs production verification
- **THEN** it checks service lifecycle/reboot enablement, host system provenance, unauthorized local socket and non-loopback network rejection, system-only disabled project/agent/Docker integrations, degraded collector behavior, and dashboard/API responses

#### Scenario: Verification reports missing manual permissions
- **WHEN** deferred workspace/agent integration is not configured
- **THEN** verification reports those integrations as disabled/deferred rather than requiring repository ACLs or escalating privileges

### Requirement: Safe uninstall
Uninstall SHALL stop and disable only the deployment's units and remove deployment-owned release, unit, runtime, and optionally service-account/group artifacts selected explicitly by the operator, preserving repositories, DevContainers, user data, and unrelated services. Package removal and Tailscale changes SHALL be documented as manual steps.

#### Scenario: Uninstall removes deployment artifacts only
- **WHEN** an operator runs the documented uninstall procedure
- **THEN** the production units and deployment-owned artifacts are removed while repositories, worktrees, DevContainers, `/srv/pi`, and unrelated host services remain intact

#### Scenario: No packages or global configuration are removed automatically
- **WHEN** uninstall completes
- **THEN** it has not uninstalled system packages or modified global Workmux, Pi, Tailscale, or DNS configuration automatically

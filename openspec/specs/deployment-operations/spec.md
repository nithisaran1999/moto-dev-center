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

### Requirement: Opt-in DevContainer local Pi integration
Development container integration SHALL stay disabled by default and SHALL require an explicit opt-in configuration that preserves existing workspace, worktree, SSH agent, UID mapping, and Pi status integrations while isolating and verifying local usage input.

#### Scenario: Non-opted-in development remains disabled
- **WHEN** the default DevContainer configuration is used or a project has no local usage opt-in
- **THEN** no local AI usage input directory, supplementary local-input GID, or `MOTO_AI_USAGE_*` environment is configured and local usage capture remains inert

#### Scenario: Explicit opt-in uses a restricted identical-path mount and configurable group
- **WHEN** an operator selects the opt-in DevContainer configuration with a valid host-provided numeric GID and manually provisioned host directory
- **THEN** it bind-mounts only `/var/lib/moto-dev-center-ai-usage-local` read-write at the identical absolute container path, supplies the configurable numeric GID as a supplementary group with no hardcoded host-specific GID, sets `MOTO_AI_USAGE_DIR` and `MOTO_AI_USAGE_GROUP` for participating Pi sessions, preserves existing workspace/worktree/SSH/Pi-status mounts and UID mapping, and never mounts provider credentials, publisher SQLite state, or isolated Codex authentication

#### Scenario: Host and Pi verification fail closed on unsafe configuration
- **WHEN** the opt-in host directory, GID, mount, effective process UID/groups, or sanitized `0640` event files do not match the configured restrictions
- **THEN** host preflight, container preflight, Pi launch verification, and workspace verification fail closed with actionable diagnostics and refuse to start Pi with partial local usage configuration

### Requirement: Explicit per-provider AI usage opt-in and manual prerequisites
Deployment templates and procedures SHALL leave AI usage providers and local input disabled by default and MUST NOT create credential/provider/state directories automatically or modify global Pi/Workmux/Codex configuration. Explicit operator configuration SHALL enable OpenCode Go/Go Plus and ChatGPT/Codex independently, validate dedicated credential references, isolated state/input paths, ownership/permissions, polling/backoff/retention bounds, and bridge/group policies before changing services.

#### Scenario: Default deployment leaves all AI usage disabled
- **WHEN** install, upgrade, package, status, or verify runs without explicit AI usage opt-in
- **THEN** all provider adapters and local input remain disabled, no credential files/directories are created, and no provider network requests occur

#### Scenario: Per-provider opt-in is validated independently
- **WHEN** an operator explicitly enables OpenCode and/or ChatGPT/Codex usage
- **THEN** deployment validates only the selected provider credentials/paths/bounds and updates only the dedicated publisher environment/credential references

#### Scenario: Effective runtime configuration is applied automatically
- **WHEN** an operator enables or disables a provider or local Pi input while another integration is active
- **THEN** deployment writes the saved env/units, restarts the active publisher when effective configuration changed, starts it when newly active, skips unnecessary daemon-reload/restart for unchanged configuration, disables/stops it when the final integration is disabled, and preserves other integrations/credentials/state

#### Scenario: Runtime verification fails closed with sanitized diagnostics
- **WHEN** deployment verifies effective publisher configuration after activation
- **THEN** it re-resolves the live MainPID using bounded retries for startup races, verifies the PID remains the active service process, parses NUL-delimited `/proc/<PID>/environ`, compares saved `MOTO_AI_USAGE_*` values using systemd EnvironmentFile assignment semantics, distinguishes unreadable/empty environment data from actual key/value mismatches, never prints environment values or credentials, and fails closed if runtime state cannot be confirmed

#### Scenario: Failed configuration rolls back only modified services
- **WHEN** an AI usage configuration change fails or runtime verification fails
- **THEN** rollback restores only env/unit/service artifacts actually modified by the transaction to their exact previous enabled/active states, preserves provider enablement, credentials, SQLite state, releases, and unrelated API/collector/workspace/Docker service enablement/activity without disabling, stopping, or restarting them, and reports any rollback failure explicitly

#### Scenario: Local Pi production input avoids home traversal
- **WHEN** local Pi production input is provisioned or enabled
- **THEN** deployment requires a dedicated path outside `/home` (default `/var/lib/moto-dev-center-ai-usage-local`) with parent directories traversable by the publisher through normal permissions, validates owner/group/mode `0750` and no symlink components, and documents exact container UID/supplementary-GID bind-mount steps without modifying `/home` permissions/ACLs or granting broad access

#### Scenario: Unsafe configuration aborts cleanly
- **WHEN** a credential path, isolated Codex home, state/input directory, bridge path, group, or polling/retention bound is missing, relative, symlinked, group/world accessible, wrongly owned, or inside forbidden paths
- **THEN** the operation fails with actionable sanitized diagnostics and leaves active units, env, credentials, and stored history unchanged

#### Scenario: Identity names are portable and validated before mutation
- **WHEN** any deployment-owned AI usage account or group name is over 32 characters or syntactically invalid
- **THEN** validation fails before creating/modifying hosts accounts, groups, directories, units, env files, or releases, and rollback cleanup never deletes pre-existing accounts or groups

#### Scenario: Manual credentials and isolated auth are documented
- **WHEN** an operator configures OpenCode Usage Read or ChatGPT/Codex auth
- **THEN** documentation specifies dedicated restricted credentials, isolated Codex home/auth boundary, no sharing of shared Pi/Codex configuration, and no automatic credential creation/copying

### Requirement: AI usage publisher deployment, status, and verification
Status and read-only verification SHALL report publisher unit/account/group state, provider enablement, credential/source-path validation without reading secrets, state/bridge permissions and ownership, snapshot freshness/disabled/unavailable/unsupported provider states, collector bridge-only isolation, and API/dashboard availability without modifying host state.

#### Scenario: Disabled status is truthful
- **WHEN** status or verification runs with AI usage disabled
- **THEN** it reports the disabled state, no active credential reads/provider requests, and no false failures for absent optional credential/provider config

#### Scenario: Enabled status checks isolation and permissions
- **WHEN** status or verification runs with one or more providers enabled
- **THEN** it verifies the publisher identity/sandbox, owner-only state, restricted bridge `0750`/`0640` permissions, collector read-only group isolation, no credential leakage in env/unit exposure, and sanitized snapshot freshness/provider states

#### Scenario: Verification never reads or prints secrets
- **WHEN** verification inspects credentials/auth paths
- **THEN** it checks existence/ownership/mode/reference only and never reads or outputs tokens, cookies, auth JSON content, raw provider responses, or member identities

### Requirement: Exact collector bridge and credential denial verification
Read-only verification SHALL compare collector unit `SupplementaryGroups` and `ReadOnlyPaths` against the exact expected set for independently enabled workspace, Docker, and AI usage bridges. It SHALL reject unexpected or credential/private groups and paths, validate production `LoadCredential` layout for enabled OpenCode, and verify unauthorized service users cannot read credential or private state.

#### Scenario: Exact bridge combination is enforced
- **WHEN** any combination of workspace, Docker, and AI usage bridges is enabled or disabled
- **THEN** verification requires the exact expected collector group/path set, rejects extra or missing entries, and covers collector user supplementary group membership

#### Scenario: Unauthorized credential access is denied
- **WHEN** verification checks API, collector, workspace publisher, or Docker publisher access to credential source or private AI state
- **THEN** only the dedicated publisher unit may use `LoadCredential`, other units/envs contain no credential source path, and access probes confirm denial

### Requirement: AI usage packaging and safe rollback/uninstall
Releases SHALL package the AI usage publisher binary with root-owned assets, checksums, and compatibility metadata. Rollback SHALL stop/disable it safely when reverting to releases without it while preserving existing monitoring, state, and credentials; validation failures leave deployment unchanged; uninstall preserves manual credentials/state unless explicitly removed.

#### Scenario: Rollback to release without AI usage publisher
- **WHEN** an operator rolls back to a retained release lacking the AI usage publisher binary/unit
- **THEN** deployment disables/stops the AI usage service safely, preserves existing integrations/state/credentials, and API/UI report AI usage unavailable/disabled rather than failing

#### Scenario: Rollback validation failure leaves deployment unchanged
- **WHEN** a requested rollback cannot safely reconcile AI usage configuration with the target release
- **THEN** rollback fails clearly and leaves active release, services, credentials, state, and bridge behavior unchanged

#### Scenario: Uninstall preserves user/platform state
- **WHEN** an operator uninstalls deployment artifacts
- **THEN** deployment-owned unit/env/runtime artifacts are handled as selected while provider credentials, isolated Codex auth, persistent usage state, Pi input data, repositories, `/home` permissions/ACLs, DevContainers, and unrelated services remain intact unless explicitly documented manual removal is performed

### Requirement: Separate manual authenticated provider and native-host verification
Authenticated provider verification and native-host deployment verification SHALL remain explicit operator-approved manual procedures separate from repository checks. Automation MUST NOT access real credentials, run live probes, deploy, or claim verification; manual evidence SHALL record provider/account capabilities, scope separation, isolation, freshness/errors, and rollback.

#### Scenario: Repository workflow performs no authenticated probes
- **WHEN** quality gates, tests, packaging, or automated deployment validation run
- **THEN** they use only synthetic fixtures/mock transports, never read real credentials, never call live provider APIs, and never claim live provider/native verification

#### Scenario: Manual provider verification confirms official contracts
- **WHEN** an operator explicitly approves and performs documented provider verification
- **THEN** evidence records authenticated OpenCode Go/Go Plus meter/export behavior and permissions, ChatGPT/Codex detected version/schema/auth mode/returned rate-limit and account-usage fields, unsupported capabilities, and sanitized error handling

#### Scenario: Manual native-host verification confirms isolation and rollback
- **WHEN** an operator explicitly approves and performs native-host verification
- **THEN** evidence records dedicated service isolation, credential/state/bridge permissions, collector read-only bridge-only access with `ProtectHome=yes`, no Docker changes, independent provider freshness/failure/rate-limit recovery, scope separation, rollback preservation, and unchanged `/home`/Pi/Codex/global configuration

### Requirement: Task management disabled by default in production deployment
Install and upgrade SHALL keep production tasks disabled by default with `MOTO_TASKS_ENABLED=false`, blank trusted origin/state path, and no API task state-directory write directive; only a previously explicit valid activation may be preserved. Status/read-only verification SHALL report disabled/enabled state, origin presence without secrets, directory safety, unit isolation, and cross-service denial without changing host state or reading task contents; unsafe state SHALL fail.

#### Scenario: Fresh install leaves tasks disabled and isolated
- **WHEN** an operator installs the production release without explicit task activation
- **THEN** API environment reports task disabled with blank origin/path, the API unit has no task state-directory write directive, and collector/publisher isolation is unchanged

#### Scenario: Upgrade does not implicitly enable tasks
- **WHEN** an operator upgrades a disabled deployment or a deployment with an already explicit valid task activation
- **THEN** the disabled deployment remains disabled, the explicitly activated valid deployment preserves its configuration and data, and no implicit enablement or permission change occurs

#### Scenario: Status and verification report task state truthfully
- **WHEN** status or read-only verification runs
- **THEN** it reports disabled/enabled state, canonical-origin presence without secrets, directory ownership/mode/symlink safety, unit/env isolation, and cross-service denial without modifying host state, reading task contents, or printing sensitive values, and fails on unsafe or inconsistent state

### Requirement: Explicit production task activation and disablement
Only `configure --enable-tasks --tasks-trusted-origin <https-origin> --accept-single-operator-tailnet-trust` may enable production tasks. It SHALL refuse missing/invalid/wildcard/non-HTTPS origins or missing trust acceptance, provision the API-owned `0700` directory, render the conditional unit directive, change only managed API/unit state, verify live security, and roll back API changes on failure preserving data/unrelated services; `--disable-tasks` restores disabled access.

#### Scenario: Activation refuses missing origin or trust confirmation
- **WHEN** an operator invokes task activation without a single valid HTTPS canonical origin or without explicit Tailnet/single-operator trust acceptance
- **THEN** deployment exits non-zero before changing units, environment files, directories, services, or task data

#### Scenario: Activation provisions isolated task access transactionally
- **WHEN** an operator provides a valid single HTTPS canonical origin and explicit trust acceptance
- **THEN** deployment provisions/validates the API-owned `0700` task directory, renders the exact conditional state-directory directive, updates only managed API environment/unit state, restarts only affected API service state, verifies effective runtime security, and preserves unrelated services and data

#### Scenario: Failed activation rolls back only API changes
- **WHEN** activation fails verification after partially modifying API environment, unit, or service state
- **THEN** deployment restores the exact prior API artifacts/service state, preserves any task data and unrelated services, and reports the failure without enabling task access

#### Scenario: Disablement restores disabled defaults and preserves data
- **WHEN** an operator invokes `configure --disable-tasks`
- **THEN** enablement, trusted-origin, and state-path settings are cleared, the task state-directory write directive is removed, only affected API service state restarts when needed, task endpoints report disabled, and the task database/state directory and unrelated services remain unchanged

### Requirement: Task backup, restore, and rollback procedures documented
Production documentation SHALL provide explicit manual SQLite task backup, restore, upgrade, rollback, disable, and uninstall procedures. Upgrade, rollback, disable, and uninstall MUST preserve task data and the state directory without automatic migration, deletion, or pruning; legacy rollback preserves data while reporting tasks unavailable, and schema-incompatible rollback uses the documented stopped-service backup restore with original ownership/mode.

#### Scenario: Pre-upgrade backup and restore are reproducible
- **WHEN** an operator follows the documented procedure to back up before an upgrade and later restore after a failed or schema-incompatible rollback
- **THEN** the backup is taken consistently, the restored database retains tasks and has API-user ownership and `0600` mode, and the procedure modifies no repositories, home permissions, or unrelated service state

#### Scenario: Rollback, disable, and uninstall preserve task state
- **WHEN** an operator rolls back to a legacy release, disables tasks, or uninstalls deployment artifacts
- **THEN** the task database and state directory remain intact unless the operator explicitly performs the documented manual removal outside deployment automation

### Requirement: Separate manual native task verification
Native-host task verification SHALL be separately approved manual work; repository automation MUST NOT deploy, use sudo, create host paths, probe production data, or claim verification. Operators SHALL confirm Tailnet policy and single-operator trust, record performed evidence, and explicitly list unperformed or deferred verification without claiming it passed. Explicit operator approval MAY defer disruptive rollback, live-restore, uninstall, and reboot drills to a follow-up change.

#### Scenario: Repository workflow performs no native verification
- **WHEN** quality gates, tests, packaging, or deployment fixture tests run
- **THEN** they use temporary fixture directories, explicit fixture origins, and fixture releases only and do not modify production services, host permissions, or task data

#### Scenario: Manual verification records performed evidence and untested gaps
- **WHEN** an operator explicitly approves and performs native-host task verification
- **THEN** evidence records confirmation of the restrictive Tailnet policy and localized single-operator trust, disabled/enabled state behavior, API-only state-directory isolation, missing/null/malformed/mismatched Origin and Host/X-Forwarded spoof rejection, non-JSON rejection, no state-changing GET, no CORS, CSRF-is-not-authentication with no multi-user identity claims, restart/upgrade persistence, performed backup/restore results, and explicitly lists anything unperformed or deferred without claiming it passed

#### Scenario: Disruptive disaster recovery drills are deferred by explicit approval
- **WHEN** an operator explicitly approves separating disruptive native retained-release rollback/live database restore/uninstall/reboot drills into a follow-up OpenSpec change
- **THEN** the task change records the revised acceptance scope and operator approval, claims only verified upgrade/security/persistence/isolated-restore results, keeps unperformed verification tasks unchecked in the follow-up change, and preserves all implementation, persistence, security, backup, rollback, and uninstall safety requirements

### Requirement: Task deployment regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases/users/groups, explicit fixture origins, and synthetic task files without real systemd, sudo, network, or production paths. They SHALL cover the full task activation matrix: default-disabled install/upgrade, activation refusal/validation, explicit enable/disable and rollback-on-failure, isolation/permission rejection, legacy/task rollback, uninstall preservation, and read-only verify negative security checks.

#### Scenario: Deployment fixture suite verifies task lifecycle and negative security cases
- **WHEN** deployment tests run
- **THEN** they verify the task default-disabled, activation refusal, activation, disable, upgrade, validation failure, rollback, uninstall, read-only verify, negative origin/security, and isolation matrix using temporary fixtures and assert no host state or real task data is modified

### Requirement: Transactional retained-release rollback
Retained-release rollback SHALL run as a deployment transaction using the same backup/restore mechanism as upgrade and configuration changes. On any activation, unit-reload, or service-restart failure, rollback SHALL restore the exact previous release reference, environment and unit configuration, and service enablement/activity states.

#### Scenario: Activation failure restores previous deployment
- **WHEN** rollback switches the release or rewrites applicable configuration/units and a later activation, daemon-reload, or restart step fails
- **THEN** the previous release reference, environment files, unit files, and each affected service's prior enabled/active state are restored

#### Scenario: Legacy rollback failure restores previously active publishers
- **WHEN** rollback disables legacy-incompatible publisher services and subsequent activation or restart fails
- **THEN** those services return to their prior enabled/active state and the previous release and configuration remain active

#### Scenario: Pre-mutation validation failure changes nothing
- **WHEN** rollback rejects a missing, incompatible, or unsafe target before transaction mutation begins
- **THEN** the active release, configuration, service states, and persistent state remain unchanged

### Requirement: Rollback database schema compatibility guard
Before rollback mutation, deployment SHALL read only task and applicable AI usage SQLite schema versions and validate target release schema support plus, when the target may migrate forward, the previous release support required for automatic recovery. Unsupported, unreadable, or undeclared compatibility SHALL fail closed before mutation.

#### Scenario: Incompatible task or AI usage schema blocks rollback
- **WHEN** a live task or applicable AI usage database has a schema version newer than the target release declares it supports
- **THEN** rollback exits non-zero before mutation, leaves release/configuration/services/databases unchanged, and reports the incompatible schema versions without reading database contents or secrets

#### Scenario: Missing target schema declaration fails closed
- **WHEN** a relevant live database exists and the target release manifest lacks the required schema support declaration
- **THEN** rollback refuses activation before changing host state and directs operators to prepare a fallback release instead of assuming compatibility or editing retained manifests

#### Scenario: Target migration beyond previous recovery support is blocked
- **WHEN** the target release may migrate a database to a schema newer than the previous release manifest declares it can open, or the previous declaration is missing
- **THEN** rollback refuses before mutation so automatic recovery to the previous release cannot be stranded on an incompatible database

#### Scenario: Compatible schema proceeds without database mutation
- **WHEN** both target and previous recovery schema support are declared and compatible with the live database schema
- **THEN** rollback proceeds while preserving database bytes, ownership/mode, sidecars, and data, and reports the schema check as read-only

### Requirement: Compatible fallback release preparation
Packaging SHALL derive schema metadata from the source checkout's schema version constants, allow an explicitly named new release without replacing retained releases, and support packaging from an original source checkout so an older release lacking metadata can be safely rebuilt without modifying its retained manifest. Fallback releases with older schema support SHALL still be refused for newer databases.

#### Scenario: Fallback release preserves retained release and declares source schema support
- **WHEN** an operator packages binaries built from a retained release's original source checkout under a new release name using the updated packaging tool
- **THEN** schema metadata is derived from that source checkout, the new release directory is created separately, and the existing retained release manifest and checksums remain unchanged

#### Scenario: Fallback from older source does not bypass schema guard
- **WHEN** the original source checkout supports an older database schema than the live database
- **THEN** rollback to the fallback release is still refused by the compatibility guard rather than fabricating support

### Requirement: Rollback preserves persistent state, credentials, and unrelated services
Normal rollback, failed rollback, and recovery SHALL preserve task and AI usage persistent state, provider credentials, local input, and unrelated host services. They MUST NOT migrate, delete, replace, or grant new access to those artifacts and MUST NOT start, stop, restart, enable, or disable unrelated service units.

#### Scenario: Persistent state and credentials remain untouched
- **WHEN** rollback fails and restores the previous deployment
- **THEN** task databases, AI usage state, provider credentials, and local input remain unchanged with original ownership, modes, and contents

#### Scenario: Unrelated services are not modified
- **WHEN** rollback activates, fails, or recovers
- **THEN** only deployment services affected by the transaction are targeted by service state changes, and unrelated units remain as they were

### Requirement: Bounded post-activation rollback verification
After switching a release and restarting affected services, rollback SHALL verify deployment health within bounded, configurable timeout and retry limits. Verification SHALL confirm affected services are active as configured, the loopback API health endpoint reports healthy status, and applicable enabled integrations are healthy. Verification failure SHALL fail the command and trigger transactional restoration.

#### Scenario: Healthy activation passes bounded verification
- **WHEN** rollback activates a compatible release and all required service and health checks pass within the configured bounds
- **THEN** rollback reports success and retains the newly active release, configuration, and service states

#### Scenario: Verification timeout or unhealthy service triggers restoration
- **WHEN** post-activation service activity, loopback API health, or applicable integration verification does not pass within the configured bounds
- **THEN** rollback exits non-zero and restores the previous release, configuration, and service states

#### Scenario: No-start rollback skips service health checks
- **WHEN** rollback runs with service start disabled
- **THEN** it performs configuration/release transaction checks without changing service states or claiming live service health verification

### Requirement: Explicit rollback and recovery failure reporting
Rollback SHALL report activation, verification, and recovery outcomes explicitly, including the failing phase, failed checks, what was restored, and safe manual recovery instructions. It MUST exit non-zero on failure and MUST NOT report success when verification or restoration is incomplete.

#### Scenario: Activation or verification failure reports phase and restoration
- **WHEN** rollback fails during activation, service restart, or post-activation verification
- **THEN** output identifies the failure phase, failed checks or service operations, and whether previous release, configuration, and service states were restored

#### Scenario: Recovery failure reports incomplete restoration and recovery guidance
- **WHEN** restoring any previous release, configuration, unit, or service state fails during rollback recovery
- **THEN** rollback reports every recovery failure, identifies artifacts or service states not confirmed restored, provides safe manual recovery guidance, and exits non-zero without claiming recovery succeeded

### Requirement: Rollback recovery failure isolation
If rollback recovery fails for one artifact or service, recovery SHALL continue attempting other independent restoration steps, report all failures, and preserve persistent state, credentials, and unrelated services.

#### Scenario: One recovery failure does not stop independent restoration
- **WHEN** restoring one environment file, unit file, release reference, or service state fails
- **THEN** recovery still attempts the remaining independent restoration steps and reports each success or failure explicitly

#### Scenario: Recovery failure does not cause destructive cleanup
- **WHEN** rollback recovery encounters a restoration failure
- **THEN** it does not remove retained releases, persistent state, credentials, local input, or unrelated service configuration

### Requirement: Rollback failure regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases, fixture accounts, and fake service tooling to cover rollback activation failures, post-activation verification failures, recovery failures, exact previous-state restoration, and persistent-state/credential/unrelated-service preservation. Tests SHALL NOT invoke real systemd, use sudo, access credentials, or modify production, and SHALL NOT substitute for native drills tracked in `verify-disaster-recovery`.

#### Scenario: Fixture suite covers activation and verification failure rollback
- **WHEN** deployment fixture tests simulate post-activation service or health-check failures during rollback
- **THEN** they assert restoration of the previous release, configuration, units, and exact service enablement/activity states with explicit failure output

#### Scenario: Fixture suite covers recovery failure reporting and isolation
- **WHEN** deployment fixture tests simulate a failure while restoring a previous artifact or service state
- **THEN** they assert explicit non-zero reporting of every recovery failure, continued independent restoration attempts, and preservation of state, credentials, and unrelated services

#### Scenario: Native maintenance-window drills remain separate
- **WHEN** repository fixture tests run for this change
- **THEN** they perform no native rollback, restore, uninstall, reboot, deployment, or credential access and leave `verify-disaster-recovery` native drill tasks unclaimed

### Requirement: Explicit inactive release staging command
Deployment SHALL provide `deploy-production.sh stage --source-root DIR --release NAME` to validate a packaged source release and publish an inactive copy under the deployment releases directory. Actual staging SHALL require root; `--dry-run` SHALL be non-mutating. Staging MUST NOT activate the release or modify current release link, services, accounts, configuration, credentials, or databases.

#### Scenario: Valid packaged release stages without activation
- **WHEN** an operator runs staging as root with a valid packaged source release and unused release name
- **THEN** a root-owned validated copy is published in the deployment releases directory, the current release symlink and service/account/configuration/credential/database state remain unchanged, and activation is not performed

#### Scenario: Dry run validates without mutation
- **WHEN** staging runs with `--dry-run`
- **THEN** it performs validation and reports planned staging actions without creating directories, copying files, changing permissions, or modifying any active or persistent state

#### Scenario: Non-root actual staging is refused
- **WHEN** actual staging is invoked without root privileges outside the explicit non-root test-root mode
- **THEN** it exits non-zero before creating or changing release or production state

### Requirement: Staged release validation and atomic publication
Staging SHALL validate source and copied releases for safe names/paths, no symlink traversal or escapes, checksums, manifest metadata, permissions, required artifacts, and binary compatibility. It SHALL validate the staged copy before publishing it atomically without overwriting an existing release, and SHALL report success only after final validation.

#### Scenario: Validation failure leaves no published release
- **WHEN** checksum, manifest, permission, artifact, compatibility, symlink, path-escape, or staged-copy validation fails
- **THEN** staging exits non-zero, does not publish or overwrite a release directory, and removes only staging artifacts owned by the failed transaction

#### Scenario: Existing destination or concurrent staging cannot overwrite
- **WHEN** the destination release already exists or two staging operations target the same release name concurrently
- **THEN** at most one operation publishes the release and every other attempt fails without overwriting or modifying the published or pre-existing release

#### Scenario: Inactive publication preserves production state
- **WHEN** staging succeeds
- **THEN** the current release reference, service enablement/activity, accounts, environment/unit configuration, credentials, databases, and unrelated state remain unchanged

### Requirement: Inactive release staging regression fixtures
Automated deployment tests SHALL use temporary roots and packaged fixture releases without real systemd, sudo, network, credentials, or production paths. They SHALL cover successful staging, checksum failure, existing destination refusal, unsafe paths/symlinks, concurrent attempts, cleanup of transaction-owned staging artifacts, dry-run behavior, and unchanged production state.

#### Scenario: Fixture suite verifies staging safety
- **WHEN** deployment fixture tests exercise inactive staging
- **THEN** they verify all validation, collision, concurrency, cleanup, dry-run, and preservation cases using isolated temporary fixtures

#### Scenario: Fixture tests do not claim native deployment verification
- **WHEN** repository quality gates run inactive staging tests
- **THEN** they perform no host deployment, sudo action, credential access, production modification, or native maintenance-window drill

### Requirement: Deployment assets contain no workspace executor activation paths
Production deployment scripts, systemd templates, and repository assets SHALL NOT install, enable, provision, or configure a dedicated workspace executor, workspace-ops socket/unit, dedicated accounts/groups, grant manifest/CLI, ACL/default grants, chown, or generated wildcard `safe.directory` config. Deployment defaults and existing unrelated service behavior SHALL remain unchanged.

#### Scenario: Fresh/upgrade deployment has no executor activation surface
- **WHEN** deployment scripts/assets/status are inspected
- **THEN** no workspace-executor flags, systemd templates, env keys, account/group setup, ACL/safe.directory provisioning, or runtime/state directories exist and existing deployment behavior is unchanged

#### Scenario: Removed assets do not linger in unsupported paths
- **WHEN** repository deployment tree and documentation are audited
- **THEN** old workspace-ops unit/env templates, isolation/native verification harnesses, grant scripts, and old executor implementation are absent with regression tests asserting removal

### Requirement: Manual CLI requires no deployment provisioning or native claim
The manual workspace-owner CLI SHALL require no production deployment changes, service accounts, permissions/ACLs, or daemon. Production documentation SHALL state it is an explicit manual owner action and that dedicated executor automation/native acceptance is deferred and not claimed passed.

#### Scenario: Deployment documentation distinguishes manual CLI from deferred executor
- **WHEN** production documentation describes workspace creation
- **THEN** it identifies the manual owner CLI and read-only Dashboard boundary, states no production executor/ACL/account/activation exists, and defers dedicated executor/native verification without claiming passage

#### Scenario: Isolated fixture verification touches no host/production state
- **WHEN** repository checks, fixture tests, or isolated preview run
- **THEN** they use only temporary repositories/directories and do not modify production services, accounts, ACLs, permissions, real workspaces, Docker, tmux, or agents

### Requirement: Deferred dedicated executor and cleanup execution remain explicitly scoped
Dedicated executor identity/grants/safe.directory/systemd/native verification and cleanup execution SHALL remain deferred future work. No production account, ACL, safe.directory, unit, deployment change, or native drill is authorized or claimed by this change.

#### Scenario: Deferred work requires separate approval
- **WHEN** future dedicated executor or cleanup execution work is considered
- **THEN** it is planned and approved separately with explicit blockers resolved and native acceptance tasks remain unchecked until actual execution

#### Scenario: Deployment checks prove no unsupported activation
- **WHEN** `just deploy-check`, repository audit tests, and documentation review run
- **THEN** they pass with no workspace executor activation path present and no native/production acceptance overclaim

### Requirement: Release packaging and explicit invocation of the manual operator CLI
Versioned releases SHALL include reviewed `bin/moto-workspace-operator` covered by `SHA256SUMS` and `release.json` (`workspace_operator` component, `has_workspace_operator: true`) with compatibility checks. Validation SHALL check it when declared while retaining legacy release compatibility. Packaging MUST NOT install a service/unit/account/socket or add it to `PATH`; docs/UI SHALL use explicit absolute release paths.

#### Scenario: Packaged release includes the operator binary without service activation
- **WHEN** `deploy/scripts/package-release.sh` packages a release with a valid operator binary
- **THEN** `bin/moto-workspace-operator` is executable, listed in `SHA256SUMS`, declared in `release.json` as `workspace_operator`/`has_workspace_operator: true`, compatibility-checked, and no workspace-operator/executor service unit or account is created

#### Scenario: Unsafe or missing operator binary is rejected
- **WHEN** packaging receives a missing/symlinked/incompatible operator binary or a manifest claims `has_workspace_operator` without the executable
- **THEN** packaging or release validation fails closed before activation and no release is switched

#### Scenario: Operator obtains and invokes the binary by explicit release path
- **WHEN** documentation or UI explains invocation
- **THEN** it points to `/opt/moto-dev-center/current/bin/moto-workspace-operator` or a retained release path and does not assume `moto-workspace-operator` is already on `PATH`

### Requirement: Native-host fixture acceptance script uses only release binary, Git, and Python 3
Assets SHALL provide a native-host acceptance script taking an explicit release directory/operator binary (never PATH), verifying release manifest/checksum, refusing root/sudo, using private temporary Git fixtures with Python 3 stdlib and Git only, running preview/confirm/create/duplicate/stale/protected/unsafe/owner-workflow checks, and removing only its fixture. Local validation MUST NOT be claimed as native acceptance passed.

#### Scenario: Script verifies release binary and temporary fixture checks
- **WHEN** the non-root owner runs `python3 scripts/workspace-operator-native-acceptance.py --release-dir <release>`
- **THEN** it checks `release.json`/`SHA256SUMS`, invokes `<release>/bin/moto-workspace-operator` explicitly, runs fixture-only checks with Python 3/Git only, removes its temporary fixture, and exits non-zero on failure

#### Scenario: Script fails closed without PATH/Cargo/jq/sudo
- **WHEN** the operator binary is not explicitly provided/resolvable via release directory, the process is root/setgid, release metadata/checksum is invalid, or a required check fails
- **THEN** the script refuses or fails closed without modifying real repositories, permissions, services, or deployments and without using jq, Cargo, or PATH lookup for the operator

### Requirement: Disaster recovery drills require separate approval and maintenance window
Disruptive native task disaster recovery drills SHALL NOT run as routine acceptance checks or repository automation; each drill SHALL require separate explicit operator approval, a documented maintenance window, confirmation of affected services, and recovery criteria before execution. Approval for one drill or window SHALL NOT authorize another drill automatically.

#### Scenario: Repository automation never runs disaster recovery drills
- **WHEN** repository checks, tests, packaging, or deployment fixture scripts run
- **THEN** they do not perform rollback, live database restore, uninstall, reboot, or any destructive native drill

#### Scenario: Missing approval or maintenance window blocks execution
- **WHEN** an operator requests or attempts a drill without separate explicit approval or a documented maintenance window
- **THEN** the drill is not executed and no production service, release, or task data is changed

#### Scenario: Approval is scoped to the requested drill and window
- **WHEN** approval was recorded for one drill or maintenance window
- **THEN** a different drill, release, or window requires its own explicit approval before execution

### Requirement: Verified pre-drill backups and documented recovery procedures
Before any rollback, live-restore, uninstall, or reboot drill, operators SHALL verify an owner-only online SQLite task backup including committed WAL transactions, check integrity/task records, confirm isolated restore capability, document the exact recovery procedure and rollback-of-drill criteria, and preserve unrelated service, repository, home, credential, and bridge boundaries. Missing or unverified backups SHALL block execution.

#### Scenario: Verified backup and isolated restore precede disruptive drills
- **WHEN** an operator prepares for a disruptive task-management drill
- **THEN** an owner-only SQLite backup is created with the online backup procedure, passes integrity and task-record checks, and is verified in an isolated temporary directory before any live path is changed

#### Scenario: Missing or unverified backup blocks the drill
- **WHEN** the backup file is missing, permissions are not owner-only, integrity checks fail, or isolated restore verification has not passed
- **THEN** the disruptive drill is not executed and no live task database or production service is modified

#### Scenario: Recovery procedure and rollback-of-drill criteria are documented
- **WHEN** an operator prepares the maintenance window
- **THEN** the exact recovery procedure, responsible operator, service impact, rollback-of-drill criteria, and post-recovery checks are recorded before execution

### Requirement: Full retained-release rollback and re-upgrade native verification
Native retained-release rollback and re-upgrade verification SHALL use the documented deployment procedure to switch to a retained compatible release and back, confirming release/checksum compatibility, task configuration and state preservation, service health, and isolation. Failed switches SHALL leave the active deployment and task data unchanged or follow the documented recovery procedure.

#### Scenario: Rollback and re-upgrade verified natively
- **WHEN** an operator performs the approved rollback to a retained compatible release and re-upgrade within the maintenance window
- **THEN** release activation, checksum/compatibility checks, task configuration/state preservation, service health, and isolation are recorded as verified

#### Scenario: Failed rollback preserves active deployment or recovers
- **WHEN** a rollback or re-upgrade check fails during the drill
- **THEN** the documented rollback-of-drill or recovery procedure restores the previous state, and the failure and outcome are recorded rather than silently ignored

#### Scenario: Unperformed rollback verification remains unchecked
- **WHEN** retained-release rollback and re-upgrade have not actually been executed on the native host
- **THEN** the verification task remains unchecked and no native rollback claim is made

### Requirement: Live task database restore with verified backup
Live task database restore verification SHALL replace the production task database only after explicit drill approval using a verified backup; it SHALL stop only the related API service if required, reconcile stale live WAL/SHM sidecars, restore API-user ownership and `0600` mode, validate integrity/schema/task records, start the API, and run post-recovery verification. Isolated restore verification MUST NOT be reported as live restore.

#### Scenario: Live restore verified from a verified backup
- **WHEN** an operator performs the approved live restore using the verified backup
- **THEN** the restored live database has API-user ownership and `0600` mode, passes integrity/foreign-key/schema/task-record checks, and post-recovery API/security/isolation verification is recorded

#### Scenario: Isolated restore is not live restore evidence
- **WHEN** only isolated temporary-directory restore verification has been performed
- **THEN** live database replacement/restore remains unchecked and is not claimed as verified

#### Scenario: Live restore failure follows recovery criteria
- **WHEN** live restore validation fails or the API does not recover
- **THEN** the documented recovery procedure and previous verified backup are used, and the failure and final state are recorded without claiming success

### Requirement: Uninstall and state-preservation native verification
Native uninstall verification SHALL use the documented manual uninstall procedure in the approved maintenance window, remove only selected deployment-owned units/artifacts, and verify task state/database, repositories, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, and unrelated services remain preserved. Optional destructive flags SHALL be explicitly selected by the operator and documented.

#### Scenario: Uninstall preserves task state and unrelated host data
- **WHEN** an operator performs approved native uninstall verification
- **THEN** selected deployment-owned artifacts are removed while task state/database, repositories, home permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, and unrelated services are verified preserved

#### Scenario: Optional destructive uninstall flags are explicit
- **WHEN** the drill includes optional release-root or account removal flags
- **THEN** the flags, affected artifacts, operator approval, and resulting state are explicitly recorded before and after execution

#### Scenario: Unperformed uninstall verification remains unchecked
- **WHEN** native uninstall has not actually been executed in the approved window
- **THEN** uninstall/state-preservation verification remains unchecked and is not claimed as verified

### Requirement: Host reboot and service recovery native verification
Native host reboot verification SHALL reboot the host only within an approved maintenance window and verify enabled services recover, loopback binding and tailnet-only HTTPS boundaries remain intact, task activation/configuration and stored task records persist, and collectors/publishers reconnect with truthful freshness. Failures SHALL be recorded with untested boundaries and no automatic repair.

#### Scenario: Approved reboot recovers services and task state
- **WHEN** the approved host reboot drill completes within the maintenance window
- **THEN** enabled production services recover, loopback and tailnet-only HTTPS boundaries are confirmed, task configuration/state persist, and freshness/connectivity behavior is recorded truthfully

#### Scenario: Reboot failure is recorded without automatic repair
- **WHEN** a service or task-state check fails after reboot
- **THEN** operators record the sanitized failure and untested boundary, follow the documented recovery procedure manually if approved, and do not claim successful reboot recovery

#### Scenario: Unperformed reboot verification remains unchecked
- **WHEN** the approved reboot drill has not actually been executed
- **THEN** host reboot/service-recovery verification remains unchecked and no reboot recovery claim is made

### Requirement: Post-recovery verification and sanitized evidence
After every drill, operators SHALL run documented post-recovery checks covering service health, deployment/unit isolation, task API security behavior, backup/restore integrity, and unrelated-service preservation, and SHALL record sanitized approvals, window, backup checks, commands/outcomes, failures, and untested boundaries. Incomplete, failed, or partial drills SHALL remain unchecked and unclaimed.

#### Scenario: Post-recovery checks and evidence are recorded
- **WHEN** a drill completes or is stopped
- **THEN** post-recovery verification results, sanitized command outcomes, affected/unchanged artifacts, failures, and untested boundaries are recorded with release and operator approval metadata

#### Scenario: Incomplete or failed drill is not marked complete
- **WHEN** required post-recovery checks fail, are skipped, or the drill is partially executed
- **THEN** the affected verification tasks remain unchecked and the record explicitly states what was not verified

### Requirement: Phased disaster recovery verification matrix and baseline recapture
Disaster recovery verification SHALL follow ordered phases: isolated fixtures, non-destructive native acceptance, and approved production maintenance-window drills. Earlier-phase results SHALL NOT substitute for later phases, and each approved production drill SHALL begin with a read-only baseline capture of release, services, configuration presence, and isolation.

#### Scenario: Ordered phases prevent evidence substitution
- **WHEN** isolated fixture tests or isolated temporary-directory restore verification pass
- **THEN** no production maintenance-window drill task is marked complete and the phase distinction is recorded

#### Scenario: Current baseline is recaptured before production mutation
- **WHEN** an operator begins an approved production drill against a baseline that postdates recorded verification evidence
- **THEN** read-only status, verification, release/checksum, and service-state checks establish the current baseline before any service or file mutation, and historical records are labeled as historical

### Requirement: Recovery dependency preservation across disaster recovery drills
Disaster recovery drills SHALL preserve persistent recovery dependencies outside the explicitly approved scope, including task and AI usage state and credentials, configuration and identities, retained releases, bridges, repositories, home/Pi/DevContainer state, Tailscale policy, and unrelated services. Preparation and evidence SHALL use path and ownership metadata only and SHALL NOT read secrets or private content.

#### Scenario: Dependencies are preserved and documented without secret access
- **WHEN** a drill completes rollback, live restore, uninstall, or reboot
- **THEN** task SQLite state and backups, AI usage SQLite/local-input/credential paths, env/unit configuration and accounts, retained releases and the current symlink, runtime bridges, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, Tailscale tailnet-only policy, and unrelated services are verified unchanged except for explicitly approved artifacts, and no secret or private content is read or recorded

#### Scenario: Optional destructive uninstall flags are separately approved
- **WHEN** a drill would use `--purge-release-root` or `--remove-accounts`
- **THEN** each flag, its exact affected artifacts, operator approval, and resulting state are explicitly selected and recorded, and preservation is not claimed for paths intentionally removed

### Requirement: Drill abort, rollback-of-drill, and cleanup conditions
Disruptive drills SHALL stop and follow documented recovery on unverified backups, failed isolated restore, release/checksum/binary/schema incompatibility, failed health/service/database validation, unexpected preservation violations, or expired/ambiguous approval. Cleanup SHALL remove only operator-created temporary verification artifacts while retaining verified backups, sanitized evidence, retained releases, persistent state, and unrelated host data.

#### Scenario: Abort conditions stop a drill and restore previous state
- **WHEN** an unverified backup, failed isolated restore, checksum or schema guard refusal, failed bounded health check, failed live database validation, unexpected change to a preserved dependency, or expired/ambiguous approval occurs
- **THEN** the drill stops, the documented rollback-of-drill or recovery procedure restores the prior release/configuration/service/data state, and all failures and untested boundaries are recorded without claiming success

#### Scenario: Cleanup removes only temporary drill artifacts
- **WHEN** a drill or fixture phase finishes
- **THEN** only its isolated temporary restore directories, fixture roots, and drill-created temporary files are removed while verified pre-drill backups, sanitized evidence, retained releases, persistent task/AI state, and unrelated host data remain

### Requirement: Non-mutating Phase B preparation and native tool constraints
Phase B native preparation SHALL use read-only baseline recapture, Python 3 stdlib rather than `jq`, existing host tools without Cargo or new packages, and verified non-mutating `--dry-run` implementations for stage, rollback, and uninstall. Retained fallback releases SHALL be checked for manifest/schema, checksum, and binary compatibility before being treated as a rollback target.

#### Scenario: Dry-run implementations are non-mutating
- **WHEN** an operator previews `stage --dry-run`, `rollback --dry-run`, or `uninstall --dry-run`
- **THEN** no release symlink, service, unit, env file, account, group, bridge, database, or retained release is changed, and planned actions are printed for review

#### Scenario: Fallback compatibility is verified rather than assumed
- **WHEN** a retained fallback release such as `0.1.0-761bcd7-fallback` is considered for rollback
- **THEN** its manifest schema fields, checksums, required components, binary compatibility, and read-only rollback schema compatibility check are verified against the current baseline before selection

### Requirement: AI usage database backup and isolated restore acceptance criteria
AI usage backup and isolated restore verification SHALL use an owner-only online SQLite backup with committed WAL transactions, integrity/foreign-key/schema-version checks, and a temporary-directory restore validated before cleanup. Live AI usage database replacement SHALL remain out of scope for this change; isolated restore evidence SHALL NOT be reported as live restore.

#### Scenario: AI usage backup and isolated restore are verified without live replacement
- **WHEN** an operator verifies AI usage backup and isolated restore
- **THEN** an owner-only backup passes `integrity_check`, `foreign_key_check`, and `user_version` checks, restores and validates only in a temporary directory, removes only that temporary directory, and leaves the live AI usage database, sidecars, isolated auth, local input, and credentials unchanged

#### Scenario: Live AI usage database replacement remains out of scope
- **WHEN** AI usage isolated restore evidence is recorded
- **THEN** no live AI usage database replacement is executed or claimed, and rollback schema guards and data/credential preservation requirements remain authoritative

### Requirement: Online backup and isolated restore verifier safeguards
Backup verification tooling SHALL run each SQLite online backup as the existing database owner with read-only connections into private staging, require a root-owned hash-verified copy with fail-closed protected storage and absolute sanitized interpreter, never let root open live databases or create root-owned WAL/SHM sidecars, treat concurrent commits as expected, preserve prior backups, and validate completed snapshots via guarded isolated restore with bounded aborts and no private output.

#### Scenario: Owner-UID online backup and root validation never mutate live state
- **WHEN** root coordinates from a reviewed root-owned hash-verified copy with an absolute sanitized Python interpreter
- **THEN** each worker runs as the existing database owner with read-only connections and pre-existing WAL/SHM sidecars, writes a private staged snapshot, root validates SHA-256/integrity/foreign-key/schema/metadata and isolated restore before preserving a root-owned backup, source identity and sidecar set remain unchanged, normal concurrent commits are recorded truthfully, and no row contents or credentials are printed

#### Scenario: Unsafe conditions abort without claiming verification
- **WHEN** backup storage ownership or permissions are wrong, root execution uses a user-writable script or unsanitized Python environment, schema or checksum checks fail, a deadline expires, a backup already exists, or an interruption occurs
- **THEN** the verifier fails closed with a distinct exit reason, removes only incomplete current-run artifacts and private staging directories, preserves prior successful backups, leaves live state unchanged, and does not mark any drill complete

#### Scenario: Fixture tests do not claim native UID isolation
- **WHEN** fixture tests mock privilege-drop paths on temporary databases
- **THEN** they verify code paths only and do not claim native UID isolation, which requires separate operator confirmation on the native host

### Requirement: Hash-pinned native fixture-only coordinator/worker acceptance
Before production drills, operators SHALL have a hash-pinned fixture-only native acceptance harness using temporary SQLite databases, an existing non-root account, and the reviewed root-owned verifier. It SHALL verify actual privilege dropping, private staged snapshot access, no root-owned source WAL/SHM sidecars, no-follow protected backup validation, isolated restore, bounded timeout, and guarded cleanup without new accounts/packages or production access.

#### Scenario: Native fixture acceptance verifies coordinator/worker boundaries
- **WHEN** the operator runs the reviewed fixture-only harness from the hash-verified root-owned copy
- **THEN** the worker UID equals the fixture database owner UID, source and sidecar ownership stay non-root, protected backups are no-follow `0600 root:root` copies matching validated isolated restore, bounded timeout aborts without altering prior backups, and only temporary fixture artifacts are removed

#### Scenario: Unexecuted native fixture acceptance is not claimed
- **WHEN** the harness has been prepared but not run on the native host
- **THEN** no native UID isolation or backup drill acceptance is claimed and all related tracked tasks remain unchecked

### Requirement: Fail-closed Jobs schema compatibility guards
Before upgrade or rollback mutation, deployment SHALL read `PRAGMA user_version` of `jobs.sqlite3` read-only as the database owner whenever that database exists, irrespective of `MOTO_JOBS_ENABLED`, and validate target and previous-release `job_schema_version` support. Missing, malformed, unknown, or incompatible versions SHALL fail closed before mutation; with no Jobs database, legacy releases without metadata SHALL remain usable.

#### Scenario: Incompatible live Jobs schema blocks upgrade or rollback
- **WHEN** a live `jobs.sqlite3` reports a schema version newer than the target release declares in `job_schema_version`
- **THEN** deployment exits non-zero before mutation, reports only sanitized schema versions, and leaves the release link, units, services, credentials, database bytes, ownership, and sidecars unchanged

#### Scenario: Missing or unknown Jobs schema declaration fails closed when database exists
- **WHEN** a live Jobs database exists and the target or previous recovery release lacks a well-formed `job_schema_version`, or the target would migrate beyond previous recovery support
- **THEN** deployment refuses upgrade or rollback before mutation even if Jobs is disabled and directs the operator to prepare a compatible fallback release rather than editing retained manifests

#### Scenario: Target forward migration beyond previous recovery support is refused
- **WHEN** the target release declares a `job_schema_version` higher than the live database and the currently active release declares lower support or lacks metadata
- **THEN** deployment refuses before mutation so automatic recovery cannot be stranded on a migrated database

#### Scenario: Legacy release remains compatible with no Jobs database
- **WHEN** no `jobs.sqlite3` exists and an older retained release without `job_schema_version` is installed, upgraded to, or rolled back to
- **THEN** the operation proceeds under existing Tasks and AI Usage guards, creates no Jobs database, and never implicitly enables Jobs

### Requirement: Jobs state and credential preservation across release transitions
Install, upgrade, rollback, disablement, and default uninstall SHALL preserve `jobs.sqlite3`, its WAL/SHM sidecars, the API-owned `0700` Jobs state directory with `0600` files, and operator-managed `MOTO_JOBS_*` credential configuration without migration, deletion, pruning, ownership change, permission widening, or reading database contents. No non-API service SHALL receive a new grant to Jobs state or credentials.

#### Scenario: Upgrade, rollback, and default uninstall preserve Jobs state and credentials
- **WHEN** an operator installs, upgrades, rolls back, disables Jobs, or performs default uninstall with an existing Jobs database and credential configuration
- **THEN** database bytes, sidecars, directory ownership and modes, and managed credential keys remain intact and unchanged, with no implicit enablement or new service privilege

#### Scenario: Unsafe Jobs state fails closed before mutation
- **WHEN** the Jobs state directory or database is a symlink, wrongly owned, group/world accessible, or a regular-file invariant is violated
- **THEN** deployment refuses the transition before modifying release or service state and prints no database contents or secret values

### Requirement: Owner-safe Jobs database backup and isolated restore
Production documentation and disaster-recovery tooling SHALL provide an owner-UID SQLite online backup of `jobs.sqlite3` with committed WAL transactions into private owner-only staging, root-owned protected snapshot verification (SHA-256, integrity, foreign-key, `user_version`), and guarded isolated temporary-directory restore validation. Root MUST NOT open a live production database as a SQLite connection, and credentials, session secrets, and job instructions MUST NOT be read or printed.

#### Scenario: Owner-UID online backup and root validation preserve live state
- **WHEN** an operator runs the documented backup and verification procedure with normal concurrent commits
- **THEN** the worker runs as the existing database owner with read-only connections, root validates the completed snapshot and isolated restore, source ownership/mode/sidecars remain unchanged, and prior backups are preserved

#### Scenario: Isolated restore is verified without live replacement
- **WHEN** backup verification restores the snapshot in a private temporary directory
- **THEN** integrity, foreign-key, schema version, and checksum checks pass only in that isolated directory, only that directory is removed, and the live Jobs database is untouched

#### Scenario: Unsafe backup conditions abort without secret output
- **WHEN** storage ownership or permissions are wrong, checksum or integrity checks fail, source identity changes, or a bounded deadline expires
- **THEN** the procedure fails closed, removes only its incomplete current-run artifacts, preserves prior backups and live state, and prints no row contents or credential values

### Requirement: Jobs disabled by default with explicit operator activation and disablement
Install, upgrade, status, verification, and default configuration SHALL keep Jobs disabled with blank managed origin, state, and credential settings and no API state-directory directive. Only explicit operator activation with one canonical HTTPS origin, canonical worktree root, root-owned Argon2id PHC file, and Tailnet/single-operator trust acceptance MAY enable Jobs transactionally with `0700` owner-only state; disablement SHALL restore disabled defaults while preserving state.

#### Scenario: Default deployment leaves Jobs disabled
- **WHEN** an operator installs or upgrades without explicit Jobs activation
- **THEN** `MOTO_JOBS_ENABLED=false`, no managed origin, worktree root, credential material, or Jobs state-directory directive is added, and no Jobs database is created

#### Scenario: Activation refuses missing or unsafe operator input
- **WHEN** activation omits the canonical HTTPS origin, worktree root, credential file, or trust acceptance, or supplies a wildcard, non-HTTPS, multi-value, plaintext, or over-budget PHC credential
- **THEN** deployment exits non-zero before changing environment files, units, directories, services, or Jobs data

#### Scenario: Activation provisions isolated access transactionally
- **WHEN** all operator inputs and rendered units pass validation
- **THEN** deployment provisions or validates the API-owned `0700` directory, writes only managed keys and the exact conditional unit directive, restarts only the API service, runs bounded verification, and preserves unrelated services

#### Scenario: Failed activation restores prior API state and disablement preserves data
- **WHEN** activation fails during provisioning or verification, or an operator explicitly disables Jobs
- **THEN** prior API environment, unit, and service enablement/activity states are restored or disabled defaults are applied while `jobs.sqlite3`, credentials, and unrelated services remain preserved

### Requirement: Jobs credential rotation and sanitized verification
Credential rotation SHALL replace Argon2id PHC material only from an operator-provided root-owned `0600` file without leaving superseded hash material and restart only the API to revoke sessions bound to the prior credential digest. Status and verification SHALL report Jobs disabled/enabled state, canonical-origin presence, state directory ownership/mode/symlink safety, unit isolation, and cross-service denial without secrets or database reads, failing closed on unsafe state.

#### Scenario: Rotation replaces credential material and revokes prior sessions
- **WHEN** an operator supplies a new validated PHC file and invokes rotation
- **THEN** the prior hash is replaced without plaintext or old hash appearing in arguments, logs, or output, only the API restarts, and sessions bound to the old credential digest are invalidated

#### Scenario: Verification reports Jobs state without secrets or database reads
- **WHEN** an operator runs status or read-only verification with Jobs disabled or enabled
- **THEN** output reports sanitized enablement, origin presence, directory ownership/mode/symlink status, and isolation checks without printing credential values, session secrets, or job instructions, and fails on unsafe state

### Requirement: No additional Jobs privileges or execution surface
Jobs deployment activation SHALL NOT create accounts, groups, ACLs, sockets, listeners, executor units, or wildcard `safe.directory` entries, enable Docker/tmux/SSH-agent access, add CORS or public exposure, create worktrees, execute shells, or launch agents. The manual `moto-workspace-operator` CLI SHALL remain creation-only, non-root, and invoked by explicit release path.

#### Scenario: Jobs activation preserves existing boundaries
- **WHEN** Jobs is explicitly activated or verified on the host
- **THEN** loopback-only binding, tailnet-only Serve HTTPS, strict API sandboxing, read-only manual handoff, disabled-by-default bridges, and unchanged `/home`/Pi/DevContainer boundaries are confirmed

### Requirement: Jobs deployment regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases, fixture accounts/origins, synthetic SQLite databases, and fake service tooling without real systemd, sudo, network, credentials, or production paths. Coverage SHALL include metadata, schema-guard, legacy, failed-transaction, state/credential preservation, owner-safe backup/isolated-restore, and default-disabled cases, with no secret or job-instruction output and no native verification claim.

#### Scenario: Fixture suite verifies the Jobs deployment matrix
- **WHEN** `just deploy-check` and the Python backup fixture suites run
- **THEN** all metadata, schema-guard, legacy, refusal, failed-transaction, preservation, backup/restore, and default-disabled cases pass using isolated fixtures and assert no secret or job-instruction output

#### Scenario: Fixture tests do not claim native verification
- **WHEN** repository quality gates pass for Jobs deployment safety
- **THEN** no native deployment, production database access, live restore, sudo action, or Jobs activation is performed or claimed

### Requirement: Private-checkout Jobs schema helper execution
Jobs schema checks SHALL supply validated helper source to the owner-UID interpreter without requiring checkout traversal after privilege drop. They SHALL preserve read-only owner access, fail-closed validation, exact integer output, and existing repository permissions.

#### Scenario: Private reviewed helper remains readable without checkout access
- **WHEN** validation, install, upgrade, rollback, Jobs activation, or credential rotation reads an existing Jobs schema through either supported privilege-drop mechanism and the reviewed helper has a `0700` source ancestor inaccessible to the database owner
- **THEN** the privileged coordinator supplies only the validated helper source to the owner-UID interpreter, the database is opened read-only by its owner and never by root, output is exactly one sanitized integer schema version, and no checkout permission or repository grant changes

#### Scenario: Helper or schema validation failure remains fail-closed
- **WHEN** the helper source cannot be opened or validated before privilege drop, owner-UID execution fails, or the helper rejects the database path, identity, ownership, mode, sidecars, or schema value
- **THEN** the operation exits non-zero without mutation and without printing database rows, credentials, or unsanitized interpreter output

#### Scenario: Runuser requires a canonical verified owner account
- **WHEN** the `runuser` fallback resolves the numeric Jobs database owner UID
- **THEN** deployment requires one system-account entry and a reverse name lookup mapping to the same non-root UID, passes the canonical account name to `runuser`, and refuses missing, ambiguous, root, or mismatched resolution before Python or SQLite execution

### Requirement: Real distinct-UID Jobs schema reader regression
Deployment regression assets SHALL prove both privilege-drop paths beneath a `0700` helper-source ancestor using real distinct UIDs in isolated synthetic state. Unprivileged routine checks SHALL report this privileged case as skipped, not passed.

#### Scenario: Real distinct-UID fixture covers private helper access
- **WHEN** the explicitly privileged isolated schema-reader regression runs as root with existing non-root fixture identities
- **THEN** both `setpriv` and `runuser` paths execute the helper as a real database-owner UID distinct from the coordinator beneath a `0700` source ancestor, return only the expected integer, preserve database ownership/modes, and demonstrate that the owner cannot directly open the helper path

#### Scenario: Unprivileged quality checks handle privileged regression honestly
- **WHEN** deployment checks run without the root privileges required for real distinct-UID execution
- **THEN** ordinary synthetic helper and mocked operation coverage still runs, the real-UID case is reported as skipped rather than passed, and documentation provides the exact isolated native command required to execute it

#### Scenario: Fixture tests do not claim native production verification
- **WHEN** schema-reader regression fixtures complete or skip
- **THEN** no production database access, native deployment, live restore, Jobs activation, credential rotation, or service change is performed or claimed

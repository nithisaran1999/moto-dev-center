# systemd-services Specification

## Purpose

Defines separate, hardened systemd services for the production API and collector, including dedicated unprivileged accounts, lifecycle behavior, boot persistence, graceful shutdown, and journald logging.

## Requirements

### Requirement: Separate API and collector services
Production SHALL run the API and collector as two separate systemd services with distinct dedicated unprivileged system users. The collector service user SHALL not run the API or web assets, and the API service user SHALL not own the collector socket or collector data reads.

#### Scenario: Services run under distinct accounts
- **WHEN** both production services are active
- **THEN** the API process runs as the API service user and the collector process runs as the collector service user, neither as root or a login user

#### Scenario: API independent of collector lifecycle
- **WHEN** the collector service is stopped or fails
- **THEN** the API service remains running and reports collector disconnection while continuing to serve existing endpoints and cached snapshots

### Requirement: Automatic startup and restart policy
Both services SHALL be enabled for automatic startup after host reboot with a bounded restart policy for unexpected exits. A clean service stop SHALL NOT be restarted indefinitely.

#### Scenario: Services start after reboot
- **WHEN** the host boots with both units enabled and host prerequisites available
- **THEN** both services start without operator intervention and become ready

#### Scenario: Unexpected crash is restarted
- **WHEN** either service exits unexpectedly
- **THEN** systemd restarts it according to the configured bound and logs the restart

### Requirement: Graceful shutdown
The systemd units SHALL send a termination signal with a bounded stop timeout so the API drains in-flight HTTP requests and refresh tasks and the collector drains bounded in-flight connections and removes its socket before exit.

#### Scenario: Service stop drains work
- **WHEN** an operator stops or restarts either service
- **THEN** the process performs graceful shutdown within the configured timeout and exits cleanly without leaving the collector socket behind

### Requirement: Journald logging
Both services SHALL emit structured logs to the systemd journal with configurable filters and SHALL NOT log credentials, secrets, transcripts, private Pi content, remote URLs, or sensitive data.

#### Scenario: Logs are available through journald
- **WHEN** either service starts, handles requests, encounters a failure, and stops
- **THEN** `journalctl` shows its structured lifecycle and error logs without sensitive content

### Requirement: Service hardening
Production units SHALL apply systemd sandboxing appropriate to each role: no privilege escalation, read-only system filesystem, private temporary directory, restricted runtime writes, no new privileges, and no unnecessary network or home-directory access. The collector SHALL receive read-only access only to explicitly configured host data paths.

#### Scenario: Services cannot write to host system or repositories
- **WHEN** the hardened services run
- **THEN** they cannot modify system files, release assets, repositories, or user configuration, and writable runtime access is limited to required service paths

#### Scenario: Collector has no general home access
- **WHEN** the hardened collector service inspects its filesystem view
- **THEN** unrelated home directories, SSH material, and Pi credentials/sessions are not readable through service-level exposure

### Requirement: Dedicated workspace publisher service
Production SHALL run `moto-workspace-publisher` as a separate systemd unit under the unprivileged workspace owner account rather than root, the API user, or the collector user. The unit SHALL be enabled for automatic startup after reboot, use a bounded restart policy for unexpected exits, and stop cleanly on operator stop/restart within a bounded timeout.

#### Scenario: Publisher starts automatically after reboot
- **WHEN** the host boots with the publisher unit enabled and the workspace owner/paths available
- **THEN** systemd starts the publisher as the workspace owner without operator intervention and it publishes fresh metadata

#### Scenario: Publisher crash restarts boundedly
- **WHEN** the publisher exits unexpectedly
- **THEN** systemd restarts it under the configured restart policy and logs the restart through journald

#### Scenario: Publisher graceful shutdown
- **WHEN** an operator stops or restarts the publisher service
- **THEN** it stops scheduling cycles, cleans temporary write state, exits within the timeout, and does not leave a partial snapshot

### Requirement: Restricted bridge group and runtime directory
Production deployment SHALL provision a dedicated restricted communication group for the workspace bridge and a runtime directory outside `/home` with publisher owner and bridge group, mode `0750`. The publisher SHALL run with permission to write snapshots there, and the collector SHALL receive only read access through the bridge group with no write permission.

#### Scenario: Bridge directory and group permissions are enforced
- **WHEN** both publisher and collector services are active in production
- **THEN** the bridge directory is a non-symlink `0750` directory owned by the workspace publisher user and dedicated bridge group, snapshots are `0640` files, and the collector can read but not create, modify, or delete bridge files

#### Scenario: Collector has no raw workspace or Pi group access
- **WHEN** the production collector service runs
- **THEN** it receives only the restricted bridge read group for workspace metadata and does not receive group access to raw Pi metadata, repositories, Docker, tmux, SSH agents, or home directories

### Requirement: Publisher sandboxing and resource limits
The publisher unit SHALL apply systemd sandboxing that allows read-only access to configured project roots and the manual Pi metadata input directory while denying write access to repositories and home data, denying access to `/srv/pi` and private home credential/config paths such as `.ssh`, `.gnupg`, and `.pi`, and denying Docker, tmux, SSH agent, and network access. It SHALL enforce bounded refresh/resource configuration through a root-owned environment file.

#### Scenario: Publisher cannot write repositories or read private configuration
- **WHEN** the hardened publisher service runs against `/home/moto/projects`
- **THEN** it can read configured project metadata but cannot modify repository files or read `/srv/pi`, `.ssh`, `.gnupg`, or private Pi configuration/session paths

#### Scenario: Publisher has no socket or network access
- **WHEN** the publisher unit runs
- **THEN** it has no Docker socket, tmux socket, SSH agent socket, or network access and can write only its designated bridge directory

#### Scenario: Publisher environment is root-owned and preserved on upgrade
- **WHEN** an operator installs or upgrades the production deployment
- **THEN** the publisher environment file is root-owned, not group/world writable, validated for allowed roots and intervals, and an existing environment file is preserved on upgrade unless explicitly changed by the operator

### Requirement: Publisher journald logging
The publisher service SHALL emit structured lifecycle, refresh-status, truncation, partial-failure, and sanitized error logs to journald without logging repository paths contents, source files, credentials, Pi configuration, prompts, transcripts, agent payloads, or environment secrets.

#### Scenario: Publisher lifecycle is visible without sensitive data
- **WHEN** the publisher starts, publishes snapshots, encounters a collection failure, and stops
- **THEN** journald shows structured counts, states, truncation, and sanitized errors without private contents or secrets

### Requirement: Dedicated Docker metadata publisher service
Production SHALL provide `moto-dev-center-docker-publisher.service` running `moto-docker-publisher` under a dedicated non-root service account and primary Docker bridge group, distinct from root, the workspace owner, API, collector, and workspace publisher. The service SHALL be disabled and inactive by default and enabled only by explicit operator activation, with bounded restart policy, graceful shutdown, and journald lifecycle logging.

#### Scenario: Publisher account and service are distinct
- **WHEN** the production Docker publisher service is installed
- **THEN** its system user and primary bridge group differ from the API, collector, workspace publisher, root, and workspace owner accounts

#### Scenario: Publisher is inactive by default
- **WHEN** deployment installs or upgrades without explicit Docker monitoring activation
- **THEN** the Docker publisher unit exists only as deployment-owned configuration and is neither enabled nor started

#### Scenario: Publisher crash and graceful shutdown
- **WHEN** the Docker publisher exits unexpectedly or receives a stop signal after explicit activation
- **THEN** systemd restarts it bounded according to policy or stops it within the configured timeout without leaving partial temporary snapshot files

### Requirement: Docker publisher socket access and sandboxing
Only the dedicated Docker metadata publisher service account SHALL receive Docker socket access through Docker group membership. Its unit SHALL apply systemd sandboxing denying home, repository, Pi, workspace bridge, collector socket, general network, and shell access while permitting only Docker socket access and writes to its own Docker bridge runtime directory, with empty capability sets and no new privileges.

#### Scenario: Docker group is granted only to the dedicated publisher
- **WHEN** production units and service accounts are inspected after explicit activation
- **THEN** only the dedicated Docker publisher account is in the `docker` group and no API, collector, or workspace publisher unit references the `docker` group or mounts `/var/run/docker.sock`

#### Scenario: Publisher is sandboxed from unrelated data
- **WHEN** the hardened Docker publisher service runs
- **THEN** it cannot read `/home` repositories or Pi data, `/srv/pi`, the collector socket, or the workspace metadata bridge, has no general network access, retains `NoNewPrivileges=yes` and empty capability sets, and writes only its designated runtime bridge

#### Scenario: Publisher environment is root-owned and validates bounded configuration
- **WHEN** an operator activates or upgrades Docker monitoring
- **THEN** the publisher environment file is root-owned and not group/world writable, validates the fixed socket path and bounded interval/size values, and is preserved on upgrade unless explicitly changed

### Requirement: Dedicated Docker bridge runtime directory and group
Production deployment SHALL provision a dedicated `moto-dev-center-docker` bridge group and `/run/moto-dev-center-docker` runtime directory outside `/home`, non-symlink, owned by the Docker publisher user and that group with mode `0750`; snapshots SHALL be `0640`. The directory and group SHALL be distinct from the workspace metadata bridge, agent bridge, and collector socket groups, and the collector SHALL receive read-only access only when production Docker monitoring is explicitly enabled.

#### Scenario: Docker bridge permissions are enforced
- **WHEN** the Docker publisher and collector run with Docker monitoring enabled
- **THEN** the bridge directory is `0750` owned by the publisher user and Docker bridge group, snapshot files are `0640`, and the collector can read but not create, modify, or delete bridge files

#### Scenario: Bridge groups remain separate
- **WHEN** deployment validates service groups and collector supplementary groups
- **THEN** the Docker bridge group differs from the workspace bridge, agent bridge, and socket groups and grants the collector access only to the Docker bridge directory, not home or repository paths

### Requirement: Existing service isolation preserved
Adding the Docker publisher and bridge SHALL preserve API, collector, workspace publisher, workspace bridge, and Pi bridge service isolation, hardening directives, and existing journald behavior. The workspace publisher SHALL continue to clear supplementary groups and deny Docker socket access.

#### Scenario: Existing services remain isolated after Docker activation
- **WHEN** production Docker monitoring is enabled alongside the existing services
- **THEN** API and workspace publisher have no Docker privilege, collector retains home isolation and socket security, workspace bridge permissions are unchanged, and existing Pi bridge behavior is unaffected

### Requirement: Dedicated AI usage publisher service
Production SHALL run `moto-ai-usage-publisher` as a separate hardened systemd service under a dedicated non-root account distinct from root, API, collector, workspace/Docker publishers, and the human identity unless explicitly risk-accepted. It SHALL be disabled by default, start only for opted-in config, restart boundedly, stop cleanly, and sanitize logs.

#### Scenario: Service identity and default state
- **WHEN** production deployment installs or upgrades without AI usage opt-in
- **THEN** the dedicated AI usage publisher unit exists, is not enabled or active, and no provider requests or credential reads occur

#### Scenario: Service lifecycle and restart
- **WHEN** an operator explicitly enables AI usage and the publisher crashes or receives a stop signal
- **THEN** systemd restarts it according to the bounded policy or stops it cleanly within timeout without leaving temp snapshot files

#### Scenario: Existing services remain independent
- **WHEN** the AI usage publisher starts, fails, or stops
- **THEN** API, collector, workspace publisher, Docker publisher, and Pi status services remain unaffected

### Requirement: Portable deployment identity names and safe rollback cleanup
All deployment-created AI usage service account and group names (including `moto-dev-center-ai-usage`, `moto-dev-center-ai-usage-local`, and `moto-dev-center-ai-usage-creds`) SHALL be validated for portable Linux account/group syntax and a maximum of 32 characters before any deployment mutation. Failed install/upgrade rollback SHALL remove only accounts, groups, units, env files, and empty directories created by the transaction, preserving pre-existing resources.

#### Scenario: Overlong or invalid identity name fails before mutation
- **WHEN** a configured AI usage service user or group name exceeds 32 characters or contains invalid characters
- **THEN** deployment fails with a clear validation error before creating accounts/groups, writing units/env, creating runtime/state directories, or switching releases

#### Scenario: Failed deployment rollback preserves pre-existing identities
- **WHEN** installation or upgrade fails after partially creating new deployment accounts/groups
- **THEN** rollback removes only the newly created accounts/groups and restores or removes deployment-owned AI usage env/unit/runtime artifacts without deleting pre-existing accounts or groups

### Requirement: systemd LoadCredential delivery for OpenCode
Production OpenCode credentials SHALL use systemd `LoadCredential=opencode-api-key:<source>` from a root-owned `0700` directory. Publisher env SHALL reference credential ID `opencode-api-key`, not the source path; runtime resolution SHALL use only `$CREDENTIALS_DIRECTORY/opencode-api-key` and fail closed without fallback. Other units and env files SHALL NOT reference `LoadCredential` or source paths.

#### Scenario: Restricted credential source and runtime credential are isolated
- **WHEN** OpenCode usage is enabled in production
- **THEN** PID 1 loads the root-owned restricted source into `$CREDENTIALS_DIRECTORY/opencode-api-key`, the publisher validates and uses the runtime ID, missing or unsafe credentials fail closed, and API, collector, workspace/Docker publishers, and frontend cannot read credential source or private AI state

#### Scenario: Disabled or legacy rollback omits LoadCredential
- **WHEN** OpenCode is disabled or deployment rolls back to a release without the AI publisher
- **THEN** the rendered publisher unit has no `LoadCredential` directive, collector AI access is removed, and private state/credentials remain preserved

### Requirement: AI usage publisher state, credential, and bridge isolation
The publisher SHALL have owner-only persistent state (`0700`/`0600` SQLite), read access only to configured inputs/workspace target, write access only to state and `/run/moto-dev-center-ai-usage`, restricted official provider egress, and dedicated credentials/isolated Codex home. It MUST NOT access Docker/tmux/SSH/collector/workspace sockets or shared `~/.pi`/`~/.codex` configs.

#### Scenario: Publisher sandbox limits filesystem and credential access
- **WHEN** the hardened publisher unit runs with provider adapters enabled
- **THEN** it runs without capabilities or privilege escalation, has no Docker/tmux/SSH/collector socket access, cannot read shared Pi/Codex configuration directories, and accesses only explicit provider/local inputs, dedicated credentials, state, and its bridge runtime directory

#### Scenario: Collector has read-only dedicated bridge access only
- **WHEN** collector is configured for AI usage
- **THEN** it receives only the dedicated `moto-dev-center-ai-usage` group and read-only `/run/moto-dev-center-ai-usage` path, with no write permission, credentials, raw provider/Pi inputs, home access, or Docker privileges

#### Scenario: Network egress is bounded and documented
- **WHEN** provider adapters access official OpenCode or Codex services
- **THEN** network access is limited to the documented fixed official host/paths and bounded timeouts/response sizes, without a generic proxy or arbitrary destination override

#### Scenario: Logs remain sanitized
- **WHEN** the publisher syncs, imports, encounters provider errors, rate limits, or validation failures
- **THEN** journald logs contain only counts, provider names, states, bounds, and sanitized error categories without credentials, cookies, auth files, raw responses, member PII, prompts, or usage payloads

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

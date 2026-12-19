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

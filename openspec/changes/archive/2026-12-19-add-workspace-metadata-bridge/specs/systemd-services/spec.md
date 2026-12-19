# Spec Delta

## ADDED Requirements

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

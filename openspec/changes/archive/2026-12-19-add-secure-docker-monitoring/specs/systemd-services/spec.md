# Spec Delta

## ADDED Requirements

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

# production-docker-isolation Specification

## Purpose

Defines production service Docker privilege isolation, disabled-by-default Docker monitoring, and the evaluation and approval requirements for any separately isolated read-only Docker metrics integration.

## Requirements

### Requirement: Docker monitoring disabled by default in production
Production deployment SHALL keep Docker monitoring disabled by default, with no Docker publisher service active, no Docker metadata bridge configured, and no Docker socket access. With Docker disabled, the collector SHALL perform no Docker socket I/O and report the documented disabled Docker state.

#### Scenario: Default production collector has no Docker access
- **WHEN** the production collector starts with default deployment configuration
- **THEN** Docker monitoring is disabled, no Docker socket is opened, no Docker publisher or bridge is active, and container status reports disabled with empty inventory

#### Scenario: Enabling Docker without access degrades safely
- **WHEN** Docker monitoring is explicitly configured but the Docker publisher is stopped, unavailable, or has no usable Docker socket access
- **THEN** the Docker snapshot reports unavailable or stale with a sanitized reason without failing other collection domains or the API

### Requirement: Production services receive no Docker privilege
Neither the API, collector, nor workspace publisher service user SHALL be a member of the `docker` group, receive supplementary Docker group membership, have `/var/run/docker.sock` mounted or readable through service configuration, or otherwise receive Docker socket access. Deployment verification SHALL check unit configuration and service user groups.

#### Scenario: Unit and account inspection shows no Docker privilege
- **WHEN** an operator or verification script inspects API, collector, and workspace publisher units and service accounts
- **THEN** none has Docker socket access, Docker socket bind mounts, or `docker` group membership

#### Scenario: API remains free of Docker access
- **WHEN** the production API and workspace publisher run
- **THEN** neither has Docker socket path access and neither obtains Docker data or privileges through its configuration

#### Scenario: Collector receives only bridge read access
- **WHEN** production Docker monitoring is enabled through the dedicated bridge
- **THEN** the collector receives read-only access through the dedicated Docker bridge group and never Docker socket or `docker` group access

### Requirement: Docker privilege risks documented
Documentation SHALL state that Docker daemon socket access is effectively root-equivalent on the host, that application-level API allowlists do not reduce that operating-system privilege, that the Docker socket must not be mounted into the DevContainer or API/collector/workspace publisher services, and that repository automation never enables Docker access.

#### Scenario: Operator understands privilege risk
- **WHEN** an operator reads Docker deployment documentation
- **THEN** they find the root-equivalent privilege implications, explicit approval requirement, prohibition on socket mounts for API/collector/workspace publisher/DevContainer, and statement that no repository automation enables Docker monitoring or grants Docker group membership

### Requirement: Separately isolated integration evaluated before approval
Any optional Docker metrics integration SHALL use a dedicated, explicitly allowlisted Docker metadata publisher running under its own service account with restricted socket access and a one-way snapshot bridge, never granting API, collector, or workspace publisher Docker privileges and never exposing a generic Docker API gateway. Evaluation SHALL cover privilege boundary, data minimization, failure isolation, and update surface, and production activation SHALL require explicit operator approval.

#### Scenario: Optional integration is evaluated and deferred
- **WHEN** the deployment design documentation is reviewed
- **THEN** it describes the dedicated Docker metadata publisher and restricted bridge approach, the remaining root-equivalent privilege risk, rejected generic proxy/gateway alternatives, and that activation requires explicit separate operator approval

#### Scenario: No unsanctioned Docker integration is installed
- **WHEN** production deployment assets are inspected in their default state
- **THEN** no Docker publisher service is active or enabled, no Docker socket is mounted or granted to API/collector/workspace publisher, and no Docker bridge is configured for the collector

### Requirement: Dedicated Docker metadata publisher is sole socket holder
The dedicated Docker metadata publisher service account SHALL be the only production identity with Docker socket access. The publisher SHALL have no access to workspace repositories, home data, `/srv/pi`, the collector socket, or the workspace metadata bridge, and SHALL communicate Docker metadata only by writing its restricted snapshot bridge.

#### Scenario: Publisher privilege is bounded to Docker metadata publication
- **WHEN** the production Docker metadata publisher runs
- **THEN** it has Docker socket access under its dedicated service account plus write access to its own restricted runtime bridge, and lacks API, collector, workspace bridge, home, repository, Pi, tmux, SSH-agent, shell, and network access

#### Scenario: Collector and API never hold socket access
- **WHEN** production Docker monitoring is enabled
- **THEN** only the Docker metadata publisher service account has Docker socket access while the API and collector receive no Docker socket, bind mount, or group membership

### Requirement: Residual risk and alternatives documented
Documentation SHALL explicitly state that Docker socket access remains root-equivalent even with systemd sandboxing and fixed read-only API operations, that publisher compromise can still threaten the host Docker daemon and host, and SHALL evaluate alternatives including keeping Docker disabled, direct inspection without integration, and generic Docker socket proxies or gateways.

#### Scenario: Residual risk is explained to the operator
- **WHEN** an operator reviews approval documentation for production Docker activation
- **THEN** it explains that application allowlists reduce requested data and actions but do not reduce OS-level root-equivalent socket privilege, describes impact of publisher compromise, and requires explicit risk acceptance by the operator

#### Scenario: Alternatives are documented
- **WHEN** the deployment design is reviewed
- **THEN** it records why keeping monitoring disabled, granting socket access to API/collector/workspace publisher, or exposing a generic Docker API proxy/gateway were rejected in favor of the dedicated fixed-operation publisher and one-way snapshot bridge

### Requirement: Explicit operator approval before production activation
Production Docker monitoring SHALL remain disabled until an operator explicitly invokes documented deployment configuration that activates the dedicated publisher unit and collector bridge. Default install, upgrade, package, test, status, verification, and repository automation SHALL NOT activate Docker monitoring, grant Docker group membership, or enable the Docker socket.

#### Scenario: Default operations do not enable Docker monitoring
- **WHEN** an operator installs, upgrades, validates, or runs repository automation without explicit Docker activation approval
- **THEN** Docker monitoring remains disabled, the publisher service is not enabled or started, and no service account receives Docker group access

#### Scenario: Explicit activation is auditable and reversible
- **WHEN** an operator with approval explicitly enables production Docker monitoring and later disables it
- **THEN** activation and disablement are documented manual actions that start/stop and enable/disable only the Docker publisher and collector bridge configuration without granting broader Docker access

### Requirement: No generic Docker API proxy or remotely callable gateway
The Docker integration SHALL NOT provide a generic Docker API proxy, forwarding endpoint, HTTP/TCP listener, remote gateway, or arbitrary operation interface. Only fixed publisher collection operations and the validated one-way snapshot bridge SHALL exist, with no externally callable Docker control surface.

#### Scenario: No proxy or gateway surface exists
- **WHEN** deployment units, binaries, protocol handlers, and API routes are inspected
- **THEN** there is no Docker API proxy, TCP Docker endpoint, generic request forwarder, or remote gateway listening or callable by clients

#### Scenario: Clients cannot invoke arbitrary Docker operations
- **WHEN** an API or UI client requests container data
- **THEN** it can only read allowlisted cached snapshot fields and cannot supply Docker API paths, methods, queries, container commands, or proxy requests

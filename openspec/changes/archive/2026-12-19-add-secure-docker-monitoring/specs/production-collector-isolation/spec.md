# Spec Delta

## MODIFIED Requirements

### Requirement: Isolated production collector profile
Production SHALL run the collector with `ProtectHome=yes`, no direct project-root configuration, no raw Pi status/configuration access, and no Docker socket or `docker` group access. Workspace metadata SHALL come only from the validated publisher bridge outside home, optional Docker metadata SHALL come only from the validated Docker bridge, and native host system monitoring and provenance shall remain available.

#### Scenario: Production collector has no direct workspace access
- **WHEN** the production collector service runs with the workspace bridge configured
- **THEN** it cannot read `/home/moto/projects`, repository Git metadata, OpenSpec source files, Pi configuration, Pi sessions, or Pi raw status files directly

#### Scenario: Workspace bridge configuration preserves home isolation
- **WHEN** an operator configures the production workspace bridge
- **THEN** no `/home` permission change, bind mount, or per-repository ACL is added and `ProtectHome=yes` remains in the collector unit

#### Scenario: Docker remains disabled
- **WHEN** the production collector starts with default deployment configuration
- **THEN** Docker monitoring remains disabled with no Docker socket, Docker group, or Docker bridge configured

#### Scenario: Optional Docker metadata is bridge-only
- **WHEN** an operator explicitly enables production Docker monitoring
- **THEN** the collector reads only the validated Docker metadata bridge with read-only group access and still has no Docker socket or `docker` group access

### Requirement: System monitoring remains independent
Native host system metrics, collector status, workspace metadata, and Docker metadata status SHALL remain independent of each other's publisher or bridge availability, preserving host provenance and existing freshness/disconnection semantics without fabricating zero values.

#### Scenario: Publisher outage does not break host metrics
- **WHEN** the workspace publisher is stopped or the workspace bridge snapshot is invalid while the collector is running
- **THEN** host system metrics, collector status, and Docker bridge status continue serving independently with host provenance

#### Scenario: Docker publisher outage does not break other domains
- **WHEN** the Docker publisher is stopped or the Docker bridge snapshot is missing, malformed, stale, or unavailable
- **THEN** host system metrics, collector status, and workspace project/OpenSpec/agent responses continue serving with their existing freshness behavior

#### Scenario: Collector disconnect behavior remains truthful
- **WHEN** the production collector stops or becomes unreachable
- **THEN** the API remains available and retains cached system, workspace, and Docker snapshots with existing disconnected/stale semantics rather than fabricating zero data

## ADDED Requirements

### Requirement: Collector never acquires Docker socket access in production
The production collector unit, account, and environment SHALL NOT receive Docker socket access, Docker group membership, Docker socket bind mounts, or direct collector Docker enablement. Direct `MOTO_DOCKER_ENABLED=true` SHALL be prohibited by production deployment validation regardless of bridge configuration.

#### Scenario: Production validation rejects direct Docker opt-in
- **WHEN** production deployment validation or verification inspects collector configuration
- **THEN** it fails if direct Docker enablement is true, the collector is in the `docker` group, or the collector can read the Docker socket

#### Scenario: Optional Docker bridge does not grant socket access
- **WHEN** the Docker metadata bridge is configured for the collector
- **THEN** the collector unit grants only read access to the dedicated bridge directory through the Docker bridge group and retains `ProtectHome=yes`, `ProtectSystem=strict`, and no Docker socket access

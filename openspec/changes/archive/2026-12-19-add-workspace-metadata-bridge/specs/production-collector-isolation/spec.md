# Spec Delta

## REMOVED Requirements

### Requirement: System-monitoring-only production profile
**Reason**: Production now enables unified workspace monitoring through the restricted publisher bridge while keeping the collector isolated from repositories and home directories.
**Migration**: Replace the system-only profile with the isolated workspace-aware production collector profile; existing unconfigured installations continue report project/agent discovery disabled until the publisher bridge is configured by an operator.

### Requirement: Workspace metadata integration deferred
**Reason**: `add-workspace-metadata-bridge` now implements the deferred workspace metadata publication and collector bridge consumption design.
**Migration**: Use the dedicated workspace metadata publisher bridge requirements; direct repository/home collector access and per-repository ACLs remain prohibited.

## ADDED Requirements

### Requirement: Isolated production collector profile
Production SHALL run the collector with `ProtectHome=yes`, no direct project-root configuration, no raw Pi status/configuration access, and Docker monitoring disabled. Workspace metadata SHALL come only from the validated publisher bridge outside the user's home, while native host system monitoring and provenance reporting remain available.

#### Scenario: Production collector has no direct workspace access
- **WHEN** the production collector service runs with the workspace bridge configured
- **THEN** it cannot read `/home/moto/projects`, repository Git metadata, OpenSpec source files, Pi configuration, Pi sessions, or Pi raw status files directly

#### Scenario: Workspace bridge configuration preserves home isolation
- **WHEN** an operator configures the production workspace bridge
- **THEN** no `/home` permission change, bind mount, or per-repository ACL is added and `ProtectHome=yes` remains in the collector unit

#### Scenario: Docker remains disabled
- **WHEN** the production collector starts with workspace bridge enabled
- **THEN** Docker monitoring remains disabled with no Docker socket or group access

### Requirement: Production collector reads only validated publisher snapshots
In production bridge mode the collector SHALL source projects, OpenSpec progress, and agent metadata exclusively from a validated publisher snapshot in the configured bridge directory. It MUST NOT scan configured project roots, read raw Pi metadata directories, or follow snapshot paths into repositories or home directories.

#### Scenario: Collector serves published workspace metadata
- **WHEN** a client requests projects, OpenSpec, or agents from the production collector and a valid fresh snapshot exists
- **THEN** the collector returns metadata from that snapshot with preserved host provenance and does not touch repository or home paths

#### Scenario: Raw collector source settings remain unconfigured
- **WHEN** production deployment configuration is installed or upgraded
- **THEN** `MOTO_PROJECT_ROOTS` and `MOTO_AGENT_STATUS_DIR` remain blank for the collector while the publisher owns configured project roots and optional Pi metadata input

#### Scenario: Publisher bridge unavailable does not fall back to direct access
- **WHEN** the production bridge snapshot is missing, stale, malformed, or rejected
- **THEN** the collector reports the publisher state truthfully and never falls back to scanning repositories, home directories, or raw Pi status files

### Requirement: System monitoring remains independent
Native host system metrics, collector status, and container-disabled reporting SHALL remain independent of workspace publisher availability and SHALL preserve native host provenance and existing freshness/disconnection semantics.

#### Scenario: Publisher outage does not break host metrics
- **WHEN** the workspace publisher is stopped or the bridge snapshot is invalid while the collector is running
- **THEN** host system metrics and collector status continue serving with host provenance and existing truthfulness behavior

#### Scenario: Collector disconnect behavior remains truthful
- **WHEN** the production collector stops or becomes unreachable
- **THEN** the API remains available and retains cached system/workspace snapshots with existing disconnected/stale semantics rather than fabricating zero data

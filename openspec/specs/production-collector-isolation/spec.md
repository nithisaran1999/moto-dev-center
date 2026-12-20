# production-collector-isolation Specification

## Purpose

Defines the system-monitoring-only isolation boundary of the production collector, the prohibition on direct repository/workspace access in this change, and the deferred requirements handed to the separate workspace metadata bridge change.

## Requirements

### Requirement: No direct repository access in secure deployment
The production collector SHALL NOT receive direct access to source repositories, `.git` metadata, OpenSpec working files, agent transcripts, or per-repository ACL provisioning as part of this change. Deployment helpers SHALL NOT be documented or enabled as an approved production path for direct workspace metadata collection.

#### Scenario: Repository and agent sources remain inaccessible
- **WHEN** the production collector service runs under the secure deployment
- **THEN** it cannot read repository source files, `.git` metadata, Pi credentials/transcripts, or arbitrary home paths through deployment-provisioned access

#### Scenario: Per-repository ACLs are not provisioned
- **WHEN** operators follow the secure deployment procedures for this change
- **THEN** no POSIX ACL or bind mount is added for project repositories or agent workspace directories

### Requirement: Read-only system monitoring and freshness preserved
The system-monitoring-only production collector SHALL remain read-only and SHALL continue reporting native host metrics with collection timestamps, independent metric availability, and API freshness/disconnection/staleness behavior without fabricating data when the collector is unavailable.

#### Scenario: Collector disconnect retains truthful system status
- **WHEN** the production collector stops or becomes unreachable
- **THEN** the API remains available, marks collector connectivity false, and retains last system snapshot with stale/unavailable freshness semantics

#### Scenario: Host provenance is preserved
- **WHEN** system metrics are collected natively on the Arch host
- **THEN** snapshots and API status report host provenance and never present container data as host data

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

### Requirement: Collector never acquires Docker socket access in production
The production collector unit, account, and environment SHALL NOT receive Docker socket access, Docker group membership, Docker socket bind mounts, or direct collector Docker enablement. Direct `MOTO_DOCKER_ENABLED=true` SHALL be prohibited by production deployment validation regardless of bridge configuration.

#### Scenario: Production validation rejects direct Docker opt-in
- **WHEN** production deployment validation or verification inspects collector configuration
- **THEN** it fails if direct Docker enablement is true, the collector is in the `docker` group, or the collector can read the Docker socket

#### Scenario: Optional Docker bridge does not grant socket access
- **WHEN** the Docker metadata bridge is configured for the collector
- **THEN** the collector unit grants only read access to the dedicated bridge directory through the Docker bridge group and retains `ProtectHome=yes`, `ProtectSystem=strict`, and no Docker socket access

### Requirement: Dedicated AI usage data is bridge-only for the collector
In production the collector SHALL source AI usage exclusively from a validated snapshot in the dedicated `/run/moto-dev-center-ai-usage/` bridge directory. It MUST NOT read provider credentials/auth files, isolated Codex home, raw provider responses, raw Pi usage/session directories, home directories, or transcripts, and deployment MUST NOT grant new home mounts, ACLs, or raw input/credential groups to the collector.

#### Scenario: Collector bridge access matches exact enabled scopes at runtime
- **WHEN** workspace, Docker, and/or AI usage bridges are independently enabled or disabled
- **THEN** verification resolves the live collector MainPID, compares actual `/proc/<PID>/status` UID/GID/supplementary GIDs against the exact expected runtime group set while allowing the legitimate primary GID and systemd-only groups without permanent account assignment, separately rejects forbidden account-level credential/local-input/docker groups, validates exact unit `SupplementaryGroups`/`ReadOnlyPaths`, and runs structured access probes inside the collector mount namespace using actual runtime credentials, failing closed on missing/malformed procfs, namespace errors, unexpected/missing groups, or probe failures

#### Scenario: Collector serves usage from validated dedicated bridge only
- **WHEN** the production collector receives a `get_ai_usage` request with a valid fresh dedicated usage bridge snapshot
- **THEN** it returns that sanitized snapshot with preserved provenance while `ProtectHome=yes` remains and no credential/raw provider/Pi/home path is readable

#### Scenario: Raw provider and Pi inputs are withheld from collector
- **WHEN** production deployment configures provider adapters or local Pi usage input
- **THEN** the collector environment/sandbox does not receive provider credential paths, isolated Codex home, raw Pi usage or session paths, repository paths, or home permission changes

#### Scenario: Usage bridge failure does not fall back to raw data
- **WHEN** the dedicated usage bridge snapshot is missing, stale, malformed, or rejected
- **THEN** the collector reports usage unavailable/stale truthfully and never scans provider files, credentials, repositories, home, or Pi session files

#### Scenario: Existing isolation and Docker policy preserved
- **WHEN** AI usage monitoring is enabled alongside existing workspace, Pi, system, and optional Docker configurations
- **THEN** collector `ProtectHome=yes`, socket/group isolation, workspace bridge isolation, and Docker disabled/approved-publisher boundaries remain unchanged

# docker-metadata-bridge Specification

## Purpose

Defines the restricted one-way bridge between the dedicated Docker metadata publisher and the production collector, including directory/group isolation, strict snapshot validation, collector bridge-source behavior, freshness and failure states, provenance preservation, and coexistence with the workspace and Pi bridges.

## Requirements

### Requirement: Dedicated one-way Docker metadata bridge
The deployment SHALL provision a dedicated out-of-home, non-symlink bridge directory `/run/moto-dev-center-docker` owned by the Docker metadata publisher service user and a dedicated Docker bridge group with mode `0750`, and snapshot files SHALL be regular non-symlink `0640` files of that owner and group. Development mode SHALL use an owner-only `0700` directory and `0600` files. The publisher SHALL be the only writer and the collector SHALL have read-only access through the dedicated group.

#### Scenario: Production bridge permissions are restrictive
- **WHEN** the production Docker bridge is configured
- **THEN** only the publisher can write the directory or snapshot, the collector can read but not create, modify, delete, chmod, or chown snapshot files, and unrelated users cannot traverse or read the bridge

#### Scenario: Unsafe bridge directory or file is reported unavailable
- **WHEN** the bridge directory or snapshot is world-accessible, a symlink, hard-linked, wrong type, wrong owner, wrong group, or wrong mode
- **THEN** the collector reads no snapshot data and reports Docker metadata unavailable with a sanitized reason

#### Scenario: Bridge is separate from workspace and Pi bridges
- **WHEN** the Docker metadata bridge is enabled
- **THEN** its directory, group, service user, and unit are distinct from the workspace metadata bridge, collector socket, agent status bridge, and workspace publisher, and none of those services gains Docker socket or Docker bridge access beyond the documented collector read group

### Requirement: Strict snapshot schema validation
The collector SHALL reject a Docker snapshot that is missing, a symlink, hard-linked, not a regular file, oversized, owned by an unexpected user, of an unexpected group or mode, malformed JSON, of an unsupported schema version, missing required fields, containing unknown fields, or having invalid timestamps, counts, ports, metrics, or paths. Rejection SHALL produce an unavailable status rather than panicking or fabricating empty data.

#### Scenario: Malformed or unknown schema is rejected
- **WHEN** the snapshot contains malformed JSON, an unsupported schema version, missing required fields, unknown fields, invalid counts, or invalid timestamps
- **THEN** the collector reports Docker metadata unavailable and returns no fabricated containers or zero counts

#### Scenario: Oversized snapshot is rejected without unbounded read
- **WHEN** the snapshot file size exceeds the configured maximum
- **THEN** the collector rejects it without reading unbounded contents and reports unavailable

#### Scenario: Concurrent replacement is safe
- **WHEN** the publisher atomically replaces the snapshot while the collector reads it
- **THEN** the collector observes a complete old or new snapshot or a sanitized unavailable result without reading a partial file or panicking

### Requirement: Collector bridge-source configuration
The collector SHALL support an explicitly configured Docker metadata bridge directory. When bridge mode is configured, container requests SHALL be served only from the validated bridge snapshot and the collector MUST NOT open the Docker socket or fall back to direct Docker access. Configuration SHALL reject combining bridge mode with direct collector Docker enablement as ambiguous.

#### Scenario: Bridge mode never opens the Docker socket
- **WHEN** the collector is configured with the Docker metadata bridge
- **THEN** container snapshots come from the validated bridge snapshot and no Docker socket connection is attempted even if direct Docker opt-in is also requested

#### Scenario: Conflicting direct and bridge configuration is rejected
- **WHEN** Docker bridge mode is configured together with direct collector Docker enablement
- **THEN** collector startup fails with a clear configuration error rather than choosing an ambiguous source

#### Scenario: Existing development direct mode is preserved
- **WHEN** Docker bridge mode is unset and the existing explicit native-host development Docker opt-in is used
- **THEN** the collector retains its existing direct development behavior while production deployment continues to prohibit that mode

### Requirement: Bridge freshness, partial failures, and recovery
The collector SHALL preserve Docker availability, per-container metric availability, truncation, and partial-failure state from the validated bridge snapshot. Freshness SHALL be derived from publisher publication/collection timestamps and the configured stale threshold, distinguishing fresh, stale, unavailable, and Docker daemon unavailable states. Recovery SHALL occur on the next valid snapshot without collector restart.

#### Scenario: Fresh bridge snapshot is served
- **WHEN** a valid snapshot with current publication time and Docker available is present
- **THEN** the collector returns Docker available with the snapshot inventory, counts, partial/truncated markers, and fresh bridge status

#### Scenario: Publisher stops and snapshot becomes stale
- **WHEN** a valid snapshot remains readable but its age exceeds the configured stale threshold
- **THEN** the collector preserves the last validated inventory while reporting Docker metadata stale and its age, and the data is not presented as live

#### Scenario: Daemon unavailable or partial failure is preserved
- **WHEN** the published snapshot reports Docker daemon unavailable or one container's optional metrics failed
- **THEN** the collector preserves that unavailable or partial state and sanitized reason rather than converting it to an empty healthy inventory or zero metrics

#### Scenario: Publisher restarts and publishes a new snapshot
- **WHEN** the publisher writes a new valid fresh snapshot after an unavailable, stale, or daemon-unavailable state
- **THEN** subsequent container requests report fresh Docker metadata and the new content without collector restart

### Requirement: Provenance preservation across Docker bridge
The collector and API SHALL preserve the native-host provenance recorded by the Docker publisher and MUST NOT relabel bridged Docker data using container collector provenance or claim native host data for a container publisher.

#### Scenario: Native host Docker snapshot remains host provenance
- **WHEN** the publisher runs natively on the host and publishes a host-provenance Docker snapshot
- **THEN** collector and API container responses report host provenance

#### Scenario: Container test publisher stays labeled container
- **WHEN** a container-provenance test publisher writes fixture snapshots
- **THEN** responses preserve container provenance and never present the data as native host Docker data

### Requirement: Isolation from existing bridges
Docker bridge reads and failures SHALL be isolated to container snapshots so host system, collector status, workspace projects, OpenSpec, and agent responses continue serving. The existing workspace metadata bridge and project-scoped Pi status bridge SHALL retain their existing directories, groups, permissions, freshness, and validation behavior without receiving Docker data or Docker privileges.

#### Scenario: Docker bridge failure does not break other domains
- **WHEN** the Docker bridge snapshot is missing, malformed, stale, or unavailable while the collector runs
- **THEN** host system and workspace metadata responses continue normally and Docker reports its own sanitized degraded state

#### Scenario: Workspace bridge and Pi monitoring are preserved
- **WHEN** the Docker metadata bridge is enabled or disabled
- **THEN** workspace publisher collection, workspace bridge validation, and opted-in Pi agent lifecycle monitoring continue with unchanged behavior and isolation

### Requirement: Bridge integration test fixtures
Automated tests SHALL use temporary restricted bridge directories, temporary collector sockets, mock Docker Unix sockets, and fixture snapshots to cover fresh, stale, missing, malformed, unknown-field, oversized, symlinked, hard-linked, wrong-permission, partial, truncated, concurrent-replacement, recovery, provenance, direct-mode compatibility, and cross-bridge isolation cases without host production data or a real Docker daemon.

#### Scenario: Fixture suite covers bridge failure and recovery states
- **WHEN** the collector Docker bridge test suite runs
- **THEN** it verifies every required validation, permission, freshness, partial-failure, recovery, provenance, and isolation case using temporary fixtures

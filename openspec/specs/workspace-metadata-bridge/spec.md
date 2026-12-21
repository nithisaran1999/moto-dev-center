# workspace-metadata-bridge Specification

## Purpose

Defines the dedicated restricted metadata bridge between the workspace publisher and production collector, including directory and group permissions, strict snapshot validation, collector bridge-source consumption, freshness/staleness/partial reporting, and preservation of provenance without false zero values.

## Requirements

### Requirement: Dedicated out-of-home bridge directory and group
The bridge SHALL use a dedicated directory outside the user's home directory and a dedicated restricted communication group. In production the directory SHALL be a real non-symlink directory owned by the workspace owner and bridge group with mode `0750`, and published snapshot files SHALL be regular non-symlink files with mode `0640` and that group. Development owner-only mode SHALL use a real owner-only `0700` directory and `0600` files and MUST NOT be world-accessible.

#### Scenario: Production bridge permissions are restrictive
- **WHEN** the production bridge is configured
- **THEN** the dedicated directory has owner write and bridge-group/owner read access only, snapshot files have owner write and bridge-group read access only, and unrelated users cannot traverse or read the bridge

#### Scenario: Unsafe bridge directory is reported unavailable
- **WHEN** the directory has world permissions, a symlink, wrong ownership, or a group other than the configured bridge group
- **THEN** the collector reports publisher metadata unavailable and reads no snapshot data

#### Scenario: Development owner-only mode remains available
- **WHEN** no production bridge group is configured
- **THEN** the bridge accepts only a real owner-only `0700` directory with owner-only `0600` snapshot files

### Requirement: Publisher-write collector-read boundary
The publisher SHALL be the only process that writes or replaces bridge snapshots, while the collector SHALL have only read access to the bridge directory and snapshot. The collector MUST NOT be able to create, modify, delete, chmod, or chown bridge files, and MUST NOT gain access to source repositories or the user's home through bridge configuration.

#### Scenario: Collector reads validated snapshot without write access
- **WHEN** the collector service runs in production bridge mode
- **THEN** it can read the validated snapshot as a bridge-group reader and cannot write the directory, create temporary files, or modify the snapshot

#### Scenario: Bridge access does not expose repositories or home
- **WHEN** the collector service reads the bridge
- **THEN** its service permissions still do not permit reading `/home/moto/projects`, repository Git metadata, Pi configuration, or Pi sessions

### Requirement: Strict snapshot file validation
The collector SHALL reject a snapshot that is missing, a symlink, hard-linked, not a regular file, oversized, owned by an unexpected user, of an unexpected group or mode, malformed JSON, of an unsupported schema version, missing required fields, containing unknown fields, or having invalid timestamps or paths. Rejection SHALL produce an unavailable status with a sanitized reason rather than panicking or returning empty data.

#### Scenario: Malformed or unknown schema is rejected
- **WHEN** the snapshot contains malformed JSON, an unsupported schema version, missing required fields, or unknown fields
- **THEN** the collector treats publisher metadata as unavailable and returns no fabricated projects, agents, or OpenSpec changes

#### Scenario: Oversized snapshot is rejected without unbounded read
- **WHEN** the snapshot file size exceeds the configured maximum
- **THEN** the collector rejects it without reading unbounded contents and reports unavailable

#### Scenario: Unsafe file type or ownership is rejected
- **WHEN** the snapshot is a symlink, hard link, non-regular file, or has mismatched owner, group, or mode
- **THEN** the collector does not read it as a snapshot and reports unavailable

### Requirement: Collector bridge-source configuration
The collector SHALL support an explicitly configured bridge directory for publisher snapshots. When bridge mode is configured, projects, OpenSpec, and agent snapshot requests SHALL be served only from the validated published snapshot and the collector MUST NOT consult direct project-root or raw Pi status-directory settings. When bridge mode is unset, the existing direct development collection configuration and behavior SHALL remain available.

#### Scenario: Bridge mode sources only published snapshots
- **WHEN** the collector is configured with a bridge directory and receives project, OpenSpec, or agent requests
- **THEN** it reads only the validated bridge snapshot and does not scan repositories or the raw Pi status directory

#### Scenario: Conflicting direct and bridge configuration is rejected
- **WHEN** bridge mode is configured together with non-empty direct project roots or direct agent status directory settings
- **THEN** collector startup fails with a clear configuration error rather than choosing an ambiguous source

#### Scenario: Existing direct development mode is preserved
- **WHEN** bridge mode is not configured and the existing direct roots or agent status directory settings are used
- **THEN** the collector preserves its existing development collection behavior

### Requirement: Publisher availability and freshness reporting
The collector SHALL report publisher metadata as disabled when bridge mode is unset, unavailable when the bridge or snapshot is missing or rejected or a publisher domain failed without data, fresh when a valid snapshot is within the configured publisher stale threshold, and stale when a valid snapshot age exceeds that threshold. The response SHALL include publisher status, sanitized error when applicable, publication timestamp/age when available, and truncation/partial state.

#### Scenario: Missing publisher snapshot reports unavailable
- **WHEN** bridge mode is configured but the snapshot file is missing
- **THEN** the collector reports publisher metadata unavailable rather than returning empty project, agent, or OpenSpec lists

#### Scenario: Publisher stops and snapshot becomes stale
- **WHEN** a previously valid snapshot remains readable after the publisher stops and its age exceeds the configured stale threshold
- **THEN** the collector reports publisher metadata stale with the snapshot age while preserving the last validated metadata identically

#### Scenario: Publisher restarts and freshness recovers
- **WHEN** the publisher writes a new valid snapshot after unavailability or staleness
- **THEN** subsequent collector requests report fresh publisher metadata and the new published content without requiring collector restart

### Requirement: Truncation and partial failures are explicit
The collector SHALL preserve and report per-domain truncation and partial-failure status from the publisher snapshot. A domain marked unavailable or partial MUST NOT be presented as a successful empty list, and a truncated domain MUST remain visibly marked truncated in collector responses.

#### Scenario: Partial domain failure is preserved
- **WHEN** the published snapshot marks one domain unavailable or partial with a sanitized reason while other domains are available
- **THEN** collector responses preserve that domain's failure/partial status and do not convert it to zero items

#### Scenario: Truncated domain remains marked
- **WHEN** the published project, OpenSpec, or agent snapshot reports `truncated: true`
- **THEN** the collector response preserves truncation for that domain

### Requirement: Provenance preservation across bridge
The collector SHALL preserve the publication environment provenance from the publisher snapshot, including `host` for a native-host publisher and `container` for a container publisher. It MUST NOT rewrite or relabel published data using the collector process environment.

#### Scenario: Native publisher data remains host-provenance
- **WHEN** the publisher runs natively on the host and publishes host-provenance snapshots
- **THEN** collector responses preserve host provenance for those published snapshots

#### Scenario: Container publisher test data stays labeled container
- **WHEN** the publisher runs inside the DevContainer and publishes container-provenance test snapshots
- **THEN** collector and API responses keep container provenance and never present the data as native host data

### Requirement: Bounded protocol behavior and isolation
Bridge snapshot reads SHALL be bounded and SHALL NOT panic on malformed, oversized, or concurrently replaced files. Bridge failures SHALL be isolated to workspace metadata requests so host system, collector status, and container requests continue serving, Docker monitoring remains disabled, and the collector performs no shell execution, network access, or repository writes.

#### Scenario: Bridge failure does not break system metrics
- **WHEN** the bridge snapshot is malformed or unavailable while the collector is running
- **THEN** host system and collector status endpoints still serve normally and Docker remains disabled

#### Scenario: Concurrent replacement is safe
- **WHEN** the publisher atomically replaces the snapshot while the collector reads it
- **THEN** the collector obtains either a complete valid old/new snapshot or a sanitized unavailable result without reading a partial file or panicking

### Requirement: Bridge integration test fixtures
Automated tests SHALL use temporary restricted bridge directories, temporary Unix domain sockets, and fixture snapshots to cover active, stale, unavailable, malformed, unknown-field, oversized, symlinked, wrong-permission, partial/truncated, concurrent-replacement, restart/recovery, direct-mode compatibility, and provenance cases without requiring host production data.

#### Scenario: Fixture suite covers bridge failure and recovery states
- **WHEN** the collector bridge test suite runs
- **THEN** it verifies every required validation, permission, freshness, truncation, partial-failure, restart/recovery, and isolation case using temporary fixtures

### Requirement: Strict additive lifecycle validation in bridge snapshots
The bridge reader SHALL accept schema-v1 snapshots with or without optional worktree lifecycle metadata, validate any present lifecycle fields for schema-bounded enums, counts, branch/ref names, timestamps, and sanitized reason length/control characters, and reject malformed, unknown-field, or oversized lifecycle structures as unavailable rather than empty. Validation MUST NOT relax existing file/directory/ownership/mode/hard-link/size/schema checks or publisher/collector isolation.

#### Scenario: Valid lifecycle metadata crosses bridge unchanged
- **WHEN** a schema-v1 publisher snapshot contains valid optional lifecycle metadata
- **THEN** the collector accepts the snapshot and preserves lifecycle fields, provenance, and domain status without altering them

#### Scenario: Legacy snapshot without lifecycle fields is accepted
- **WHEN** a schema-v1 publisher snapshot lacks optional lifecycle fields
- **THEN** the bridge accepts it and downstream lifecycle assessment reports unknown lifecycle state with an explicit missing-metadata reason

#### Scenario: Malformed lifecycle metadata fails closed
- **WHEN** lifecycle metadata contains an invalid enum, out-of-range count, control characters, overlong branch/reason text, unexpected fields, or exceeds bridge/snapshot bounds
- **THEN** the bridge rejects the snapshot as unavailable with a sanitized error and never exposes partial or fabricated lifecycle states

#### Scenario: Bridge isolation remains unchanged
- **WHEN** lifecycle-capable bridge validation runs
- **THEN** no new path, permission, network, shell, repository, or task-storage access is added and existing rejected-path and unsafe-file behavior remains unchanged

### Requirement: Bridge lifecycle compatibility tests
Bridge and collector tests SHALL cover legacy snapshots without lifecycle fields, valid extended schema-v1 snapshots, malformed/unknown-field lifecycle rejection, oversized/truncated snapshots, and isolation fixtures using temporary bridge directories and mock collector protocol responses.

#### Scenario: Bridge lifecycle fixture matrix passes
- **WHEN** bridge/collector lifecycle tests run
- **THEN** they verify backward compatibility, strict fail-closed rejection, provenance/domain preservation, and unchanged isolation without reading production bridge files

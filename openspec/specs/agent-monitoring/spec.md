# agent-monitoring Specification

## Purpose

Defines read-only collector collection of Pi agent status metadata from a restricted bridge directory, bounded parsing and staleness derivation, exact association with discovered projects and worktrees, and truthful unsupported/unknown reporting.

## Requirements

### Requirement: Explicit bridge configuration and disabled default
The collector SHALL read agent status metadata only when `MOTO_AGENT_STATUS_DIR` is explicitly configured as an absolute path. Unset or blank configuration SHALL disable agent monitoring without scanning any directory, and invalid syntax SHALL fail collector startup clearly. A configured but missing or unreadable bridge directory SHALL be reported as unavailable without failing other collector snapshots.

#### Scenario: Monitoring disabled by default
- **WHEN** `MOTO_AGENT_STATUS_DIR` is unset or blank
- **THEN** agent collection performs no directory scan, reports the Pi bridge integration as disabled, and returns no invented agents

#### Scenario: Invalid configuration fails startup
- **WHEN** `MOTO_AGENT_STATUS_DIR` is relative or contains NUL characters
- **THEN** collector startup fails with a clear configuration error

#### Scenario: Missing configured directory is unavailable
- **WHEN** the configured bridge directory does not exist or is not readable
- **THEN** the agent snapshot reports the Pi bridge integration as unavailable while host and project collection continue normally

### Requirement: Bounded read-only metadata collection
The collector SHALL inspect only direct regular files in the configured bridge directory, without recursion or symlink following, subject to bounded file size, record count, and total time limits. It MUST NOT execute shell commands or external programs, use the network, access Docker or tmux sockets, read repository files for status, or read Pi session transcripts or other conversation data.

#### Scenario: Symlinks and nested directories are ignored
- **WHEN** the bridge directory contains symlinked files or subdirectories claiming agent metadata
- **THEN** the collector does not follow or read them and continues collecting valid direct regular files

#### Scenario: Bounds truncate safely
- **WHEN** the bridge directory exceeds record count, file size, or time bounds
- **THEN** collection stops at the bound, returns a valid snapshot with `truncated: true`, and does not read unbounded data

#### Scenario: Malformed or oversized records are isolated
- **WHEN** one record is malformed JSON, exceeds the size bound, or has unexpected fields
- **THEN** that record is skipped without panicking, aborting other records, or forwarding unknown content

### Requirement: Status record validation and unknown handling
The collector SHALL validate metadata records against the versioned Pi bridge schema and deduplicate agents by agent type and session identifier using the newest valid heartbeat. Missing or unrecognized lifecycle states and unsupported agent integrations SHALL be reported as `unknown` rather than guessed as live states.

#### Scenario: Recognized record is collected
- **WHEN** a direct regular file contains a valid schema version 1 Pi metadata record
- **THEN** the collector reports its agent type, session identifier, workspace path, status timestamp, heartbeat timestamp, and mapped state

#### Scenario: Unrecognized or unsupported state becomes unknown
- **WHEN** a valid record has an unrecognized state value or identifies an unsupported integration
- **THEN** the agent is reported with state `unknown` and is not presented as working, idle, or completed

#### Scenario: Duplicate session records use newest heartbeat
- **WHEN** two valid records reference the same agent type and session identifier
- **THEN** the record with the newer valid heartbeat is used deterministically

### Requirement: Agent state and stale derivation
Agent snapshots SHALL represent states `working`, `idle`, `waiting`, `completed`, `error`, `stale`, and `unknown`. The collector SHALL derive `stale` for non-terminal active states whose heartbeat is older than `MOTO_AGENT_STALE_AFTER_SECS`, preserve terminal `completed` and `error` states until retention expiry, and omit records older than `MOTO_AGENT_RETENTION_SECS`.

#### Scenario: Active agent becomes stale
- **WHEN** a record reports `working`, `idle`, or `waiting` and its heartbeat is older than the configured stale threshold
- **THEN** the collector reports the effective state as `stale` while preserving the original reported state timestamps

#### Scenario: Terminal states are distinguished from stale
- **WHEN** a record reports `completed` or `error` with a recent terminal update
- **THEN** the collector preserves that terminal state until the retention threshold expires instead of converting it to stale

#### Scenario: Unknown remains unknown
- **WHEN** a record's state is `unknown`
- **THEN** the collector reports `unknown` rather than inferring another state

### Requirement: Exact workspace association
The collector SHALL associate each agent with a discovered project or linked worktree only when the record's canonical workspace path exactly matches a discovered project main path or linked worktree path. Associations SHALL include project name, project path, worktree path when applicable, and the corresponding branch or detached-HEAD state; unmatched paths SHALL remain unassociated without prefix or heuristic guessing.

#### Scenario: Multiple agents across projects and worktrees
- **WHEN** records reference two different discovered project main paths and linked worktree paths
- **THEN** each agent is associated with its exact project, branch, and worktree path without cross-project misassociation

#### Scenario: Unmatched workspace path is explicit
- **WHEN** an agent's canonical workspace path is not present in project discovery results
- **THEN** the agent is reported as unmatched with its workspace path and null project fields rather than attached to a nearby project

#### Scenario: Detached or unmatched branch is truthful
- **WHEN** an associated project or worktree is on a detached HEAD
- **THEN** the association reports no branch name rather than a guessed branch

### Requirement: Integration capability reporting
Agent snapshots SHALL report integration status for the Pi project status bridge and Workmux native status using explicit states such as active, disabled, unavailable, and unsupported. Workmux native status SHALL be reported as unsupported in the containerized architecture and MUST NOT produce fabricated live agent states.

#### Scenario: Workmux native status is unsupported
- **WHEN** an agent snapshot is produced for the containerized architecture
- **THEN** the Workmux native integration is reported as `unsupported` and no agent state is attributed to it

#### Scenario: Pi bridge availability is distinguishable
- **WHEN** the Pi bridge directory is active, disabled, or unavailable
- **THEN** the snapshot reports the corresponding integration state so consumers can distinguish no agents from unavailable or unsupported monitoring

### Requirement: Agent snapshot provenance and truncation
Agent snapshots SHALL include collection timestamp, host-or-container provenance, configured stale and retention semantics, integration statuses, agents sorted deterministically, and a truncation flag. Agent snapshot collection errors SHALL return structured protocol errors without affecting host snapshot or project discovery requests.

#### Scenario: Container provenance is preserved
- **WHEN** agent metadata is collected inside the DevContainer
- **THEN** the agent snapshot reports `environment: "container"` and is never presented as host data

#### Scenario: Collection failure is isolated
- **WHEN** agent collection fails unexpectedly during a `get_agents` request
- **THEN** the collector returns a structured error and remains able to serve host snapshot and project requests

### Requirement: Agent monitoring test fixtures
Collector tests SHALL use temporary bridge directories, metadata fixtures, and temporary Git repositories covering all states, stale derivation, retention, project/worktree association, duplicate records, malformed and oversized records, symlink rejection, configuration validation, and unsupported integration reporting without reading real host data.

#### Scenario: Fixture suite verifies agent monitoring behavior
- **WHEN** collector agent monitoring tests run
- **THEN** they exercise temporary metadata and repository fixtures for every required state and failure mode without touching host sessions or repositories

### Requirement: Production group-restricted bridge validation
The collector SHALL support an explicit production group-restricted bridge mode while preserving owner-only `0700`/`0600` validation by default. In production mode the configured bridge directory SHALL be a non-symlink `0750` directory with the configured restricted group, and accepted records SHALL be direct regular `0640` files in that group. Invalid group configuration SHALL fail startup; mismatched ownership, group, symlinks, or world permissions SHALL report unavailable or be skipped.

#### Scenario: Valid group-restricted bridge is active
- **WHEN** production group mode is configured and the directory and direct regular records match the restricted owner/group/mode policy
- **THEN** the collector reports the Pi bridge integration as active and returns only validated metadata records

#### Scenario: Unsafe bridge or records are rejected
- **WHEN** the directory or record has world permissions, a symlink, or a group other than the configured restricted group
- **THEN** the collector reports unavailable or skips the record without reading private Pi content

#### Scenario: Invalid bridge group configuration fails startup
- **WHEN** the configured production bridge group identifier is malformed or unresolvable
- **THEN** collector startup fails with a clear configuration error

#### Scenario: Development owner-only validation remains default
- **WHEN** no production bridge group is configured
- **THEN** group- or world-accessible bridge directories and files are rejected and the existing `0700`/`0600` behavior is preserved

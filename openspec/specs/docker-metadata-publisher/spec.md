# docker-metadata-publisher Specification

## Purpose

Defines the dedicated native-host Docker metadata publisher that alone accesses the local Docker daemon through fixed read-only operations and writes a minimized, bounded, versioned snapshot for the restricted bridge.

## Requirements

### Requirement: Dedicated publisher service and privilege boundary
The system SHALL provide a dedicated `moto-docker-publisher` executable and service account separate from root, the API, collector, workspace publisher, and workspace owner. The publisher SHALL be the only production service permitted Docker socket access and SHALL be disabled unless explicitly configured by an operator.

#### Scenario: Publisher is isolated to Docker metadata collection
- **WHEN** the Docker metadata publisher service runs in production
- **THEN** it runs under its dedicated non-root service account with access only to the fixed Docker socket, its dedicated runtime snapshot bridge, and required runtime files, and not to home directories, repositories, the workspace metadata bridge, the collector socket, or `/srv/pi`

#### Scenario: Publisher is disabled by default
- **WHEN** production deployment is installed or upgraded without explicit Docker monitoring activation
- **THEN** the publisher does not run, no Docker socket probe occurs, and container monitoring reports a disabled state

### Requirement: Fixed read-only Docker API allowlist
The publisher SHALL use only fixed Docker API v1.41 HTTP GET operations for ping, complete container listing, limited inspect state, and one-shot statistics over the fixed local `/var/run/docker.sock`. It MUST NOT use TCP or arbitrary sockets, invoke shell or Docker CLI commands, accept caller-provided paths, or perform mutations.

#### Scenario: Only approved operations are issued
- **WHEN** the publisher collects availability, inventory, state, and usage
- **THEN** every request is a bounded GET to one of the documented v1.41 endpoints and container IDs are validated before path insertion

#### Scenario: Mutation and proxy behavior are unavailable
- **WHEN** a container is running, stopped, unhealthy, or requested through any consumer
- **THEN** no start, stop, restart, exec, delete, log, image, volume, network, event, or arbitrary API operation exists and no generic Docker proxy or remotely callable gateway is exposed

### Requirement: Bounded collection frequency and resources
Publisher collection SHALL enforce a bounded positive publish interval, total collection deadline, response body size, maximum container count, request concurrency, and per-operation bounds. Cycles SHALL NOT overlap, and optional inspect or statistics work SHALL stop at the configured deadline.

#### Scenario: Collection frequency is bounded
- **WHEN** the publisher interval is configured outside the documented positive range or omitted
- **THEN** startup rejects the invalid value or uses the documented bounded default before contacting Docker

#### Scenario: Collection exceeds configured bounds
- **WHEN** Docker is slow, returns an oversized body, or inventories more containers than allowed
- **THEN** collection stops at the bound, returns a deterministic bounded result marked truncated or unavailable as applicable, and leaves no unbounded requests active

### Requirement: Minimized container data and statistics
The publisher SHALL emit only allowlisted container identifier, name, image, normalized state, health, creation and uptime timing, protocol/port mappings without bind addresses, DevContainer classification, exact configured shared-service classification, optional per-container CPU and memory metrics, and running/stopped counts. It MUST NOT emit environment variables, secrets, logs, arbitrary labels, mount paths or contents, or unrestricted inspect data.

#### Scenario: Rich Docker metadata is reduced
- **WHEN** Docker returns container environment, labels, mounts, mounts contents, or other rich inspect fields
- **THEN** only allowlisted fields and derived classifications appear in the snapshot and none of the sensitive values appear in snapshots or logs

#### Scenario: Ports and counts are reported safely
- **WHEN** Docker reports multiple port bindings and mixed running and stopped containers
- **THEN** the snapshot contains deduplicated bounded container port/protocol/published-host-port entries without host bind addresses and truthful running and stopped counts

#### Scenario: Individual statistics fail
- **WHEN** one container's statistics are missing, malformed, non-advancing, timed out, or not applicable to a stopped container
- **THEN** only that container's affected metrics are marked unavailable or not applicable with a sanitized reason while inventory and other containers remain intact

### Requirement: Strict versioned snapshot generation
The publisher SHALL build a strict schema-versioned Docker metadata snapshot containing publisher version, monotonic sequence, publication and collection timestamps, native host provenance, Docker availability, bounded containers, counts, truncation, and sanitized failure status. It SHALL validate the snapshot and enforce a maximum encoded size before publication.

#### Scenario: Valid snapshot is generated
- **WHEN** Docker collection succeeds
- **THEN** the generated snapshot validates against schema version 1 with host provenance, deterministic container ordering, counts, and bounded fields

#### Scenario: Snapshot exceeds the size bound
- **WHEN** serialized snapshot data exceeds the configured maximum
- **THEN** the publisher deterministically trims eligible containers, marks truncation, and publishes a schema-valid bounded snapshot rather than an oversized or malformed file

### Requirement: Atomic restricted publication
The publisher SHALL write snapshots only into an explicitly configured existing absolute bridge directory outside home and repositories. It SHALL refuse symlinks, unsafe ownership, group, or mode, create a same-directory temporary regular file with restrictive permissions, fsync, and atomically rename to the fixed snapshot filename so readers never observe partial data.

#### Scenario: Atomic replacement prevents partial reads
- **WHEN** the publisher replaces an existing snapshot while the collector reads concurrently
- **THEN** the reader observes either the complete previous snapshot or the complete new snapshot and never a partial file or temporary file

#### Scenario: Unsafe output directory is refused
- **WHEN** the configured bridge directory is missing, relative, a symlink, inside home or a repository, or has unexpected ownership, group, or permissions
- **THEN** the publisher fails without creating directories, repairing permissions, or writing outside the allowed bridge

### Requirement: Docker failures degrade independently and recover
Docker daemon absence, permission denial, protocol errors, malformed responses, timeouts, and unsupported versions SHALL produce a valid unavailable Docker snapshot with a sanitized reason without crashing the publisher. A later successful cycle SHALL replace the unavailable state without requiring consumer restart.

#### Scenario: Docker daemon is unavailable
- **WHEN** the Docker socket is missing, denied, unresponsive, or incompatible
- **THEN** the publisher publishes or retains a valid snapshot reporting Docker unavailable with a sanitized reason and no fabricated container inventory

#### Scenario: Docker recovers after an outage
- **WHEN** a later publisher cycle successfully reaches Docker after an unavailable cycle
- **THEN** the next published snapshot reports Docker available with fresh inventory and replaces the prior Docker error state

### Requirement: Publisher test fixtures and safety
Automated publisher tests SHALL use temporary directories and a mock Docker API Unix socket to verify allowlisted requests, bounded collection, statistics math, ports, counts, sanitization, atomic writes, permissions, failure states, recovery, and refusal cases without requiring a real Docker daemon or host access.

#### Scenario: Fixture suite verifies the security boundary
- **WHEN** the publisher test suite runs
- **THEN** the mock asserts only allowlisted GET operations, tests reject unsafe paths and directories, and serialized snapshots or logs contain no fixture secrets, environment, logs, mounts, or bind addresses

# docker-inventory Specification

## Purpose

Provides an explicitly enabled, read-only native-host Docker inventory with resource statistics and service classification while isolating Docker privilege and failures from the rest of the collector.

## Requirements

### Requirement: Docker monitoring is opt-in and native-host only
Docker monitoring SHALL be disabled by default and SHALL access the Docker socket only when explicitly enabled on a collector with native host provenance. Snapshots SHALL distinguish `disabled`, `available`, `unavailable`, and `unsupported` Docker states.

#### Scenario: Default configuration is disabled
- **WHEN** the collector starts without Docker enablement
- **THEN** container requests return a fresh snapshot with Docker `disabled`, an empty inventory, and no Docker socket connection attempt

#### Scenario: Container runtime does not acquire Docker access
- **WHEN** Docker enablement is requested for a collector running with container provenance
- **THEN** the snapshot reports Docker `unsupported`, no Docker socket is opened, and other collector operations continue

### Requirement: Fixed read-only Docker API boundary
Docker integration SHALL use only fixed, allowlisted read-only operations for availability checks, complete container listing, container state, and one-shot statistics over the configured local Docker API socket. It MUST NOT issue arbitrary API paths, use the general network, invoke shell commands, or perform container mutations.

#### Scenario: Inventory uses approved operations
- **WHEN** the collector gathers Docker availability, inventory, state, and usage
- **THEN** every request is a bounded HTTP GET for one of the documented allowlisted operations

#### Scenario: Mutation is never available
- **WHEN** a container is running, stopped, healthy, or unhealthy
- **THEN** the collector exposes no start, stop, restart, exec, deletion, log-retrieval, or other mutation operation

### Requirement: Docker privilege and data minimization
The collector SHALL treat Docker socket access as elevated host privilege and expose only allowlisted inventory and metric fields. It MUST NOT expose environment variables, credentials, secrets, logs, arbitrary labels, mount contents, or mount paths obtained from Docker metadata.

#### Scenario: Rich Docker response is reduced
- **WHEN** a Docker state response contains environment, mounts, labels, or other sensitive metadata
- **THEN** only the explicitly allowlisted state, health, timing, and derived classification fields can appear in snapshots or logs

#### Scenario: Sensitive values cannot cross the protocol
- **WHEN** a container snapshot is serialized or a Docker request outcome is logged
- **THEN** environment values, secrets, logs, mount details, and arbitrary Docker response payloads are absent

### Requirement: Complete container inventory
When Docker is available, the collector SHALL discover both running and non-running containers and report each container's stable identifier, display name, image reference, lifecycle state, health, creation time, and running uptime where determinable.

#### Scenario: Running and stopped containers are listed
- **WHEN** Docker returns a mixture of running, exited, paused, created, and other supported states
- **THEN** the inventory includes each container with a normalized state and does not reduce the list to running containers only

#### Scenario: Health or uptime is absent
- **WHEN** a container has no health check, has not started, or lacks a valid start timestamp
- **THEN** health is explicitly `none` or `unknown` and uptime is null rather than zero or a fabricated duration

### Requirement: Container CPU and memory statistics
For containers with usable one-shot statistics, the collector SHALL report CPU utilization and memory used, limit, and utilization derived from Docker counter and cgroup data. Statistics SHALL carry their own availability and sampling information and MUST NOT be confused with host metrics.

#### Scenario: Valid statistics produce usage
- **WHEN** current and previous CPU counters and valid memory statistics are present
- **THEN** container CPU and memory values are calculated using those deltas and cgroup limits and are labeled container-scoped

#### Scenario: Statistics are unsupported or fail individually
- **WHEN** one container's statistics are missing, malformed, non-advancing, time out, or have an invalid denominator
- **THEN** only that container's affected metrics are null with an availability reason and the remaining inventory is retained

### Requirement: DevContainer and shared-service classification
The collector SHALL identify DevContainers using recognized standard DevContainer metadata and identify configured shared services through exact configured container-name matches. Shared-service configuration SHALL support explicit `postgresql`, `redis`, and `other` kinds without exposing arbitrary labels.

#### Scenario: DevContainer metadata is present
- **WHEN** a listed container has a recognized DevContainer marker
- **THEN** its inventory record is classified as a DevContainer without exposing the marker's value

#### Scenario: Shared PostgreSQL and Redis are configured
- **WHEN** configured exact container names map to PostgreSQL and Redis service kinds
- **THEN** those records report the configured kinds and similarly named but non-matching containers remain unclassified

### Requirement: Docker failures degrade independently
Docker connection, permission, protocol, version, and timeout failures SHALL produce an explicit Docker availability state without failing host, project, agent, OpenSpec, or system collection. A successful collector exchange with Docker disabled or unavailable SHALL remain a successful container snapshot refresh.

#### Scenario: Docker socket is unavailable
- **WHEN** Docker is enabled but its socket is missing, denied, unresponsive, or incompatible
- **THEN** the container snapshot reports Docker `unavailable` with a sanitized reason and the collector continues serving every other method

#### Scenario: Docker recovers
- **WHEN** a later inventory request succeeds after Docker was unavailable
- **THEN** the new snapshot reports Docker `available` and replaces the prior Docker-level error state

### Requirement: Bounded container collection and protocol
Container collection SHALL enforce response-size, container-count, request-time, and per-operation bounds. The additive version 1 `get_containers` method SHALL return only its container snapshot, trim oversized inventories deterministically, and mark truncation without weakening existing protocol behavior.

#### Scenario: Inventory exceeds a bound
- **WHEN** the number or encoded size of containers exceeds configured or protocol limits
- **THEN** the snapshot contains a deterministic bounded prefix, sets `truncated`, and remains within the protocol response limit

#### Scenario: Statistics exceed the time budget
- **WHEN** optional statistics cannot complete within the collection deadline
- **THEN** completed inventory data is returned with affected metrics unavailable and no unbounded Docker reads remain active

### Requirement: Mock Docker integration tests
Docker behavior SHALL be tested using fixtures and a mock Docker API Unix socket, including disabled, unsupported, unavailable, mixed-state, health, statistics, classification, sensitive-data exclusion, timeout, malformed response, and truncation cases, without requiring a real Docker daemon.

#### Scenario: Mock verifies the security boundary
- **WHEN** the Docker integration test suite runs
- **THEN** the mock records only allowlisted GET requests and serialized snapshots contain the approved fields and no fixture secrets, environment, logs, or mounts

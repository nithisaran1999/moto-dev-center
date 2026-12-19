# docker-inventory Specification

## Purpose

Provides an explicitly enabled, read-only native-host Docker inventory with resource statistics and service classification while isolating Docker privilege and failures from the rest of the collector.

## Requirements

### Requirement: Docker monitoring is opt-in and native-host only
Docker monitoring SHALL be disabled by default. Direct Docker socket access SHALL occur only in an explicitly enabled native-host development collector; production collectors SHALL read validated Docker metadata bridge snapshots and MUST NOT open the Docker socket. Snapshots SHALL distinguish `disabled`, `available`, `unavailable`, and `unsupported` Docker states plus bridge source freshness where applicable.

#### Scenario: Default configuration is disabled
- **WHEN** the collector starts without Docker enablement or a Docker metadata bridge
- **THEN** container requests return a fresh snapshot with Docker `disabled`, an empty inventory, and no Docker socket connection attempt

#### Scenario: Container runtime does not acquire Docker access
- **WHEN** Docker enablement is requested for a collector running with container provenance
- **THEN** the snapshot reports Docker `unsupported`, no Docker socket is opened, and other collector operations continue

#### Scenario: Production bridge mode has no socket access
- **WHEN** the production collector is configured with the validated Docker metadata bridge
- **THEN** it serves Docker snapshots from the bridge without opening `/var/run/docker.sock` or joining the Docker group

### Requirement: Fixed read-only Docker API boundary
Docker API access SHALL be confined to the dedicated Docker metadata publisher, except for the existing explicit native-host development collector mode, and SHALL use only fixed read-only GET operations for availability checks, complete container listing, limited inspect state, and one-shot statistics over the local Docker API socket. It MUST NOT issue arbitrary API paths, use TCP or the general network, invoke shell commands, or perform container mutations.

#### Scenario: Inventory uses approved operations
- **WHEN** the Docker metadata publisher or development collector gathers Docker availability, inventory, state, and usage
- **THEN** every request is a bounded HTTP GET for one of the documented allowlisted v1.41 operations and container IDs are validated before path construction

#### Scenario: Mutation is never available
- **WHEN** a container is running, stopped, healthy, or unhealthy
- **THEN** no start, stop, restart, exec, deletion, log-retrieval, image, volume, network, event, or other mutation/proxy operation exists in any API, UI, collector, or publisher boundary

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

### Requirement: Container ports and running/stopped counts
Docker inventory snapshots SHALL include bounded, deduplicated port mappings limited to container port number, transport protocol, and optional published host port, and SHALL include explicit running and stopped container counts. Port bindings MUST NOT include host bind addresses, and counts from a truncated inventory SHALL remain marked with truncation rather than presented as complete totals.

#### Scenario: Port bindings are projected safely
- **WHEN** Docker reports container port bindings with host IP addresses, duplicate ports, and multiple protocols
- **THEN** snapshots contain bounded deduplicated port number/protocol/published-host-port entries and omit host bind addresses

#### Scenario: Running and stopped counts are explicit
- **WHEN** the inventory contains running, paused, exited, created, and other known states
- **THEN** the snapshot reports explicit running and stopped counts consistent with the bounded inventory and marks lower-bound counts when the inventory was truncated

### Requirement: Bounded Docker collection cadence and freshness metadata
Docker collection SHALL use a bounded positive refresh cadence and bounded per-collection statistics sampling, retain per-sample timestamps, and expose Docker metadata source and freshness age derived from publisher timestamps. Stale or unavailable bridge data SHALL NOT be reported as fresh live Docker data.

#### Scenario: Collection cadence is bounded
- **WHEN** the publisher interval or collector bridge stale threshold is configured outside its documented positive bounds
- **THEN** startup rejects the invalid configuration rather than polling Docker or reading snapshots without a bound

#### Scenario: Snapshot freshness is explicit
- **WHEN** a bridged Docker snapshot is older than the configured stale threshold
- **THEN** inventory is retained with an explicit stale freshness state and age rather than being mislabeled fresh based on collector read time

#### Scenario: Statistics sampling is bounded
- **WHEN** optional inspect or one-shot statistics work cannot finish within the collection deadline
- **THEN** completed inventory data is returned with affected metrics marked unavailable and no unbounded Docker reads remain active

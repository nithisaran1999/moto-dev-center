# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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

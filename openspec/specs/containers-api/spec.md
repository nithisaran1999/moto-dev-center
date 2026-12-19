# containers-api Specification

## Purpose

Exposes cached Docker inventory through a read-only API with independent freshness and a clear separation between collector connectivity and Docker availability.

## Requirements

### Requirement: Container collector client
The API SHALL request container snapshots with version 1 `get_containers` over the existing collector Unix socket using the configured request timeout and response-size limit. Client failures SHALL be structured and MUST NOT bypass the collector to access Docker directly. Decoded snapshots SHALL preserve only allowlisted inventory, ports, counts, classifications, usage, availability, additive bridge metadata status, provenance, and truncation.

#### Scenario: Container snapshot is fetched
- **WHEN** an extended collector answers a container refresh
- **THEN** the API decodes only the allowlisted inventory, ports, counts, classification, usage, availability, additive bridge metadata, provenance, and truncation fields

#### Scenario: Older collector lacks Docker inventory
- **WHEN** the collector answers `get_containers` with `unsupported_method`
- **THEN** the container refresh records the failure while other refresh domains and endpoints continue

#### Scenario: Older extended collector lacks additive bridge fields
- **WHEN** an older collector returns a valid container snapshot without ports, counts, or Docker bridge metadata status
- **THEN** the API remains compatible without inventing ports, counts, freshness, or bridge state

### Requirement: Container snapshot cache and freshness
The API SHALL maintain an independent in-memory container snapshot cache using the existing refresh cadence and stale threshold. Successful protocol refreshes SHALL update the cache even when Docker itself is disabled, unsupported, or unavailable; protocol failures SHALL retain the last successful snapshot.

#### Scenario: Docker unavailable is a successful collector refresh
- **WHEN** the collector returns a valid snapshot whose Docker state is `unavailable`
- **THEN** collector connectivity is true and freshness reflects the successful receive while the Docker-level state and reason remain visible

#### Scenario: Collector failure retains inventory
- **WHEN** a container protocol refresh fails after an earlier success
- **THEN** collector connectivity becomes false, the latest error is recorded, and the prior Docker state and inventory remain cached as they age

### Requirement: Containers endpoint contract
The API SHALL expose read-only `GET /api/containers`, returning HTTP 200 with collector connectivity, latest error, freshness, snapshot age, and the cached container snapshot or null fields. Snapshots SHALL preserve Docker state, collection time, provenance, containers, per-metric availability, and truncation.

#### Scenario: Available inventory is returned
- **WHEN** a fresh snapshot with running and stopped containers is cached
- **THEN** the endpoint returns HTTP 200 with the inventory, Docker `available`, connected true, freshness `fresh`, and snapshot age

#### Scenario: No container snapshot exists
- **WHEN** no container refresh has ever succeeded
- **THEN** the endpoint returns HTTP 200 with freshness `unavailable`, null snapshot, and null snapshot age

#### Scenario: Docker is disabled or unavailable
- **WHEN** a valid snapshot reports Docker `disabled`, `unsupported`, or `unavailable`
- **THEN** the endpoint returns that state explicitly and does not convert it to an empty healthy inventory

### Requirement: Docker response data remains minimized
The containers endpoint SHALL expose only approved inventory and usage fields and MUST NOT expose environment variables, secrets, logs, arbitrary labels, mount contents, mount paths, or container control operations.

#### Scenario: API serializes a container record
- **WHEN** a client receives a container with DevContainer or shared-service classification
- **THEN** the response contains only derived classification and approved metadata and offers no mutation endpoint or sensitive Docker metadata

### Requirement: Existing API behavior is isolated
Container refresh or handler behavior SHALL NOT change existing health, version, collector status, Projects, Agents, OpenSpec, or System endpoint contracts or availability during Docker or container refresh failures.

#### Scenario: Docker or container refresh fails
- **WHEN** Docker is unavailable, the container method is unsupported, or its collector request fails
- **THEN** all pre-existing endpoints and the system endpoint remain available with independent cache state

### Requirement: Containers API integration tests
The API SHALL test containers with temporary collector sockets and Docker fixture snapshots covering fresh, stale, disconnected, unavailable, disabled, unsupported, malformed, timeout, cached retention, sensitive-field exclusion, and existing-route preservation without a real Docker daemon.

#### Scenario: Container API failure matrix is verified
- **WHEN** the containers API tests run
- **THEN** they distinguish collector failures from Docker states and verify HTTP 200 degradation, freshness, and data minimization

### Requirement: Docker metadata source and freshness are additive
The containers endpoint SHALL expose additive Docker metadata source, freshness, publication timestamp/age, sequence, publisher version, partial/truncation state, and sanitized error while preserving existing collector connectivity and API cache freshness semantics. Valid bridge-sourced snapshots, including stale, partial, truncated, daemon-unavailable, or missing-snapshot states, SHALL remain successful collector refreshes with distinct Docker-level status.

#### Scenario: Bridge freshness is distinct from collector connectivity
- **WHEN** the collector returns a validated bridge snapshot that is stale or reports Docker daemon unavailable
- **THEN** the API returns HTTP 200 with collector connected true, API cache freshness according to receive time, and additive Docker metadata showing stale or daemon-unavailable state separately

#### Scenario: Missing or rejected bridge snapshot
- **WHEN** the collector reports Docker metadata bridge unavailable because the snapshot is missing, malformed, or rejected
- **THEN** the API returns HTTP 200 with Docker unavailable and no fabricated inventory or counts while other endpoints remain available

### Requirement: Container ports, counts, and sensitive data minimization
The containers endpoint SHALL preserve allowlisted bounded container port number, protocol, and optional published host port, plus explicit running and stopped counts, and MUST NOT expose host bind addresses, environment variables, secrets, logs, arbitrary labels, mount contents, mount paths, or container control operations.

#### Scenario: API serializes bridged container data
- **WHEN** a client receives bridged containers with ports, counts, DevContainer or shared-service classification, and truncated state
- **THEN** the response contains only approved fields, omits host bind addresses and sensitive Docker metadata, and marks counts as truncated/lower-bound when applicable

#### Scenario: No container mutation surface is added
- **WHEN** a client uses any containers endpoint response
- **THEN** no start, stop, restart, exec, delete, log, environment, mount, or secret action or endpoint is offered

### Requirement: Bridge integration API tests
The API SHALL test bridge-sourced Docker snapshots with temporary collector sockets covering fresh, stale, partial, truncated, daemon unavailable, missing/malformed bridge, recovery, counts, ports, sensitive-field exclusion, older-collector compatibility, and existing-route preservation without a real Docker daemon.

#### Scenario: Bridge API failure matrix is verified
- **WHEN** the containers API tests run
- **THEN** they distinguish collector failures, API cache freshness, Docker daemon states, and additive bridge freshness while verifying HTTP 200 degradation and data minimization

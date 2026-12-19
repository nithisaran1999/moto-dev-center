# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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

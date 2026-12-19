# system-api Specification

## Purpose

Exposes cached system resource snapshots through a read-only API while preserving established collector connectivity, freshness, degradation, and compatibility behavior.

## Requirements

### Requirement: System collector client
The API SHALL request system snapshots with version 1 `get_system` over the existing collector Unix socket using the configured request timeout and response-size limit. Connection, timeout, protocol, unsupported-method, malformed-response, and collection errors SHALL remain structured refresh failures.

#### Scenario: System snapshot is fetched
- **WHEN** an extended collector answers a system refresh
- **THEN** the API decodes the system snapshot without changing any other collector request

#### Scenario: Older collector lacks system monitoring
- **WHEN** the collector answers `get_system` with `unsupported_method`
- **THEN** the system refresh records the failure without disrupting host, project, agent, OpenSpec, or container refreshes

### Requirement: System snapshot cache and freshness
The API SHALL maintain an independent in-memory system snapshot cache on the existing refresh cadence and stale threshold. Successful refreshes SHALL update receive and success timestamps; failed refreshes SHALL retain the last snapshot and record disconnection and the latest error.

#### Scenario: Failed refresh retains cached resources
- **WHEN** a system refresh fails after an earlier success
- **THEN** the cached system snapshot remains available with its collection and sampling timestamps while connectivity becomes false

#### Scenario: Freshness ages from last success
- **WHEN** the age since the last successful system receive crosses the configured stale threshold
- **THEN** system freshness changes from `fresh` to `stale`, or remains `unavailable` if no snapshot has ever succeeded

### Requirement: System endpoint contract
The API SHALL expose read-only `GET /api/system`, returning HTTP 200 with collector connectivity, latest error, freshness, snapshot age, and the cached system snapshot or null snapshot fields. The snapshot SHALL preserve identity, provenance, resource values, availability states, sample timing, configured disks, and truncation.

#### Scenario: Fresh system data is returned
- **WHEN** a fresh system snapshot is cached
- **THEN** the endpoint returns HTTP 200 with connected true, freshness `fresh`, snapshot age, and the collected resource metrics

#### Scenario: No system data is available
- **WHEN** no system snapshot has ever been cached
- **THEN** the endpoint returns HTTP 200 with freshness `unavailable`, null snapshot, and null snapshot age

#### Scenario: Disconnected system data is returned
- **WHEN** the collector is disconnected and a cached system snapshot exists
- **THEN** the endpoint returns HTTP 200 with connected false, the latest error, and the cached snapshot with its current freshness

### Requirement: System metrics retain scope and availability
The endpoint SHALL preserve host-or-container provenance and per-metric availability and MUST NOT convert missing values to zero or label container-scoped readings as native host measurements.

#### Scenario: Partial system snapshot is returned
- **WHEN** the cached snapshot has valid CPU and memory data but unsupported temperature and an unavailable disk
- **THEN** the JSON preserves those distinct availability states and null values for unavailable numeric metrics

#### Scenario: Container test snapshot is returned
- **WHEN** the system snapshot has `container` provenance
- **THEN** the endpoint preserves that provenance and sampling timestamps without presenting it as host data

### Requirement: Existing API behavior is isolated
System refresh or handler behavior SHALL NOT change existing health, version, collector status, Projects, Agents, OpenSpec, or Containers endpoint contracts or prevent them from serving during system failures.

#### Scenario: System monitoring fails
- **WHEN** system collection fails or an older collector rejects the method
- **THEN** all pre-existing endpoints continue returning their existing responses and retain their independent cache states

### Requirement: System API integration tests
The API SHALL test system endpoints with temporary Unix sockets and fixture snapshots covering fresh, stale, disconnected, unavailable, cached retention, timeout, malformed response, unsupported method, partial metrics, and coexistence with existing routes without external services.

#### Scenario: System failure matrix is verified
- **WHEN** the system API tests run
- **THEN** they validate response status and freshness across the failure matrix and verify existing endpoints remain operational

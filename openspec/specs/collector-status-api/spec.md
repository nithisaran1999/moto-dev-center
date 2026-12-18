# collector-status-api Specification

## Purpose

Defines the API-side collector client, in-memory snapshot cache, freshness tracking, `GET /api/collector/status` contract, and graceful behavior when the collector is disconnected or snapshots are stale.

## Requirements

### Requirement: Collector client over Unix domain socket
The API SHALL include a collector client that sends version 1 protocol snapshot requests over the configured Unix domain socket with a bounded request timeout and response size limit, and surfaces connection, timeout, protocol, and collection errors as structured failures rather than panics.

#### Scenario: Client connects to running collector
- **WHEN** the API refreshes while the collector is listening on the configured socket
- **THEN** the client receives a valid version 1 snapshot response

#### Scenario: Client handles request timeout
- **WHEN** the collector accepts a connection but does not respond within the configured timeout
- **THEN** the client aborts that attempt with a timeout error and records the collector as disconnected

### Requirement: In-memory snapshot cache
The API SHALL maintain an in-memory snapshot cache refreshed at a configurable interval. Each successful refresh SHALL store the snapshot, its collection timestamp, and the API receive timestamp; a failed refresh MUST retain the last successful snapshot and record connectivity state and the latest error.

#### Scenario: Successful refresh updates cache
- **WHEN** a refresh receives a snapshot from the collector
- **THEN** the cache stores the snapshot and updates connectivity to connected with the latest success and attempt timestamps

#### Scenario: Failed refresh retains last snapshot
- **WHEN** a collector becomes unavailable after previously supplying a snapshot
- **THEN** the cache keeps the previous snapshot while marking the collector disconnected and recording the latest error

### Requirement: Snapshot freshness reporting
The API SHALL report freshness as `fresh`, `stale`, or `unavailable`. Freshness SHALL be `unavailable` when no snapshot has ever been cached, `fresh` when a cached snapshot's age since the last successful refresh is within the configured stale threshold, and `stale` when that age exceeds the threshold.

#### Scenario: Fresh snapshot is reported
- **WHEN** a snapshot was successfully refreshed within the configured stale threshold
- **THEN** status reports freshness `fresh` and the snapshot age in seconds

#### Scenario: Stale snapshot is reported
- **WHEN** the last successful snapshot is older than the configured stale threshold
- **THEN** status reports freshness `stale` while still returning the last snapshot information

#### Scenario: No snapshot is reported unavailable
- **WHEN** the API has never successfully refreshed a snapshot
- **THEN** status reports freshness `unavailable`, a null snapshot, and a null snapshot age

### Requirement: Collector status endpoint
The API SHALL expose `GET /api/collector/status`, returning HTTP 200 with a JSON body containing collector connectivity, latest error when disconnected, freshness, snapshot age, and the cached host snapshot including hostname, operating system, uptime, collection timestamp, and host-or-container provenance.

#### Scenario: Connected collector status is returned
- **WHEN** a client requests `GET /api/collector/status` while the collector is connected and the snapshot is fresh
- **THEN** the response is HTTP 200 with connected true, freshness `fresh`, non-null snapshot age, and host information from the snapshot

#### Scenario: Disconnected collector status is returned
- **WHEN** a client requests `GET /api/collector/status` while no collector is reachable
- **THEN** the response is HTTP 200 with connected false, a recorded error, and any previously cached snapshot and freshness information

### Requirement: API available when collector is disconnected
The API SHALL start successfully, continue serving all existing endpoints, and keep its collector refresh failures isolated when the collector is absent, crashes, or is disconnected.

#### Scenario: API starts without a collector
- **WHEN** the API starts with no collector process running
- **THEN** the API binds and serves `/api/health`, `/api/version`, and `/api/collector/status` successfully

#### Scenario: Collector disappears after connecting
- **WHEN** the collector stops while the API is running
- **THEN** the API remains available and later status requests report the collector as disconnected

### Requirement: API collector configuration
The API SHALL read collector socket path, refresh interval, request timeout, and stale threshold from environment configuration with documented defaults. Invalid values SHALL fail API startup with a clear configuration error, while existing API host and port configuration behavior is preserved.

#### Scenario: Collector configuration defaults are used
- **WHEN** the API starts without collector environment overrides
- **THEN** it uses the documented default socket path, refresh interval, request timeout, and stale threshold

#### Scenario: Invalid collector configuration fails startup
- **WHEN** the API starts with a non-numeric or non-positive interval, timeout, or stale threshold
- **THEN** startup fails with a clear configuration error and exits non-zero

### Requirement: API collector lifecycle and logging
The API SHALL emit structured logs for collector refresh successes, failures, and configuration, and SHALL stop its collector refresh task during graceful API shutdown without preventing the HTTP server from draining in-flight requests.

#### Scenario: Refresh failures are logged without crashing
- **WHEN** collector refresh attempts fail repeatedly
- **THEN** structured logs record the failure and the API continues serving requests

#### Scenario: API shutdown stops collector refresh
- **WHEN** the API receives SIGINT or SIGTERM
- **THEN** it stops refreshing the collector, drains HTTP requests, and exits cleanly

### Requirement: Collector API integration tests
The API SHALL include automated tests using real temporary Unix domain sockets that cover successful connection, disconnection, timeout, invalid protocol responses, freshness transitions, and the disconnected or unavailable status responses without requiring external services.

#### Scenario: API integration tests cover collector failures
- **WHEN** the API collector test suite runs
- **THEN** it verifies connected fresh status, disconnected status after collector loss, timeout handling, malformed or invalid responses, stale freshness, and unavailable status

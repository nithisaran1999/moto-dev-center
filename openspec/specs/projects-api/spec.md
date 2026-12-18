# projects-api Specification

## Purpose

Defines the API-side collector client, project snapshot cache, freshness and connectivity reporting, and the read-only `GET /api/projects` endpoint with graceful degraded states.

## Requirements

### Requirement: API project collector client
The API collector client SHALL send version 1 `get_projects` requests over the configured Unix domain socket with the existing bounded request timeout and response-size limit, and SHALL surface connection, timeout, protocol, unsupported-method, and collection errors as structured failures without panicking.

#### Scenario: Client fetches projects from collector
- **WHEN** the API requests projects while an extended collector is listening on the configured socket
- **THEN** the client receives and decodes a valid project snapshot response

#### Scenario: Client handles timeout and malformed response
- **WHEN** the collector does not respond within the configured timeout or responds with malformed JSON
- **THEN** that project refresh fails with a structured error and the API remains available

#### Scenario: Older collector lacks project method
- **WHEN** the collector returns an unsupported-method error for `get_projects`
- **THEN** the API records the project refresh failure without disrupting host snapshot refresh or existing endpoints

### Requirement: Project snapshot cache and refresh
The API SHALL maintain an in-memory project snapshot cache refreshed on the existing collector refresh cadence. A successful refresh SHALL store the project snapshot and API receive timestamp; a failed refresh MUST retain the last successful snapshot, mark project collector connectivity false, and record the latest error.

#### Scenario: Successful project refresh updates cache
- **WHEN** a project refresh receives a project snapshot from the collector
- **THEN** the cache stores the snapshot and updates connectivity, attempt timestamp, and success timestamp

#### Scenario: Failed project refresh retains last snapshot
- **WHEN** the collector becomes unavailable after previously supplying a project snapshot
- **THEN** the cache retains the last project snapshot while reporting disconnected connectivity and the latest error

### Requirement: Project freshness reporting
The API SHALL report project freshness as `fresh`, `stale`, or `unavailable` using the same freshness semantics as host snapshots: `unavailable` when no project snapshot has been cached, `fresh` within the configured stale threshold, and `stale` after the threshold.

#### Scenario: Fresh project snapshot reported
- **WHEN** a project snapshot was successfully refreshed within the configured stale threshold
- **THEN** the response reports freshness `fresh` and the snapshot age in seconds

#### Scenario: Stale project snapshot reported
- **WHEN** the last successful project snapshot is older than the configured stale threshold
- **THEN** the response reports freshness `stale` while still returning the last snapshot

#### Scenario: No project snapshot reported unavailable
- **WHEN** the API has never successfully refreshed a project snapshot
- **THEN** the response reports freshness `unavailable`, a null snapshot, and a null snapshot age

### Requirement: Projects endpoint contract
The API SHALL expose read-only `GET /api/projects` returning HTTP 200 with a JSON body containing collector connectivity, last error when disconnected, freshness, snapshot age, and the cached project snapshot when available. The snapshot SHALL preserve collection timestamp, host-or-container provenance, project and worktree metadata, sanitized remote information, and truncation state.

#### Scenario: Connected projects status is returned
- **WHEN** a client requests `GET /api/projects` while a fresh project snapshot is cached
- **THEN** the response is HTTP 200 with connected true, freshness `fresh`, snapshot age, and project data including provenance

#### Scenario: Disconnected projects status is returned
- **WHEN** a client requests `GET /api/projects` while the collector is unreachable
- **THEN** the response is HTTP 200 with connected false, the latest error, and any previously cached project snapshot with its freshness

#### Scenario: Unavailable projects status is returned
- **WHEN** a client requests `GET /api/projects` before any project snapshot has been cached
- **THEN** the response is HTTP 200 with freshness `unavailable` and null snapshot fields

### Requirement: Existing API behavior preserved
Adding project discovery SHALL NOT change the `GET /api/health`, `GET /api/version`, or `GET /api/collector/status` contracts or prevent those endpoints from serving when project discovery is unsupported or fails. Existing API host, port, collector socket, refresh, timeout, and staleness configuration SHALL continue to apply.

#### Scenario: Existing endpoints remain operational
- **WHEN** the projects refresh fails or an older collector does not support projects
- **THEN** health, version, and collector status endpoints continue returning their existing responses

#### Scenario: Existing collector configuration still applies
- **WHEN** collector socket, refresh interval, request timeout, or stale threshold overrides are configured
- **THEN** project refresh and freshness use those same values

### Requirement: Projects API integration tests
The API SHALL include automated tests using temporary Unix domain sockets and fixtures covering fresh, stale, disconnected, unavailable, timeout, malformed, unsupported-method, and cached-retention project states without external services.

#### Scenario: Projects API failure modes are covered
- **WHEN** the API project test suite runs
- **THEN** it verifies the projects endpoint contract across connected, stale, disconnected, unavailable, timeout, and invalid-response cases

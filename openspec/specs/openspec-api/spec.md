# openspec-api Specification

## Purpose

Defines the API-side collector client extension, OpenSpec snapshot cache and freshness reporting, read-only `GET /api/openspec` contract, degraded collector states, and preservation of existing API behavior.

## Requirements

### Requirement: API OpenSpec collector client
The API collector client SHALL send version 1 `get_openspec` requests over the configured Unix domain socket using the existing bounded request timeout and response-size limits. It SHALL decode OpenSpec snapshots and surface connection, timeout, malformed-response, oversized-response, unsupported-method, and collection errors as structured failures without panicking.

#### Scenario: Client fetches OpenSpec snapshot from collector
- **WHEN** the API requests OpenSpec data while an extended collector is listening on the configured socket
- **THEN** the client receives and decodes a valid OpenSpec snapshot

#### Scenario: Client handles timeout and malformed response
- **WHEN** the collector does not respond within the configured timeout or returns malformed JSON
- **THEN** the OpenSpec refresh fails with a structured error and the API remains available

#### Scenario: Older collector lacks OpenSpec method
- **WHEN** the collector returns an unsupported-method error for `get_openspec`
- **THEN** the API records the OpenSpec refresh failure without disrupting host, project, or agent refresh or existing endpoints

### Requirement: OpenSpec snapshot cache and refresh
The API SHALL maintain an in-memory OpenSpec snapshot cache refreshed on the existing configured collector refresh cadence. A successful refresh SHALL store the snapshot and API receive timestamp; a failed refresh MUST retain the last successful OpenSpec snapshot, mark OpenSpec collector connectivity false, and record the latest error.

#### Scenario: Successful OpenSpec refresh updates cache
- **WHEN** an OpenSpec refresh receives a snapshot from the collector
- **THEN** the cache stores the snapshot and updates connectivity, attempt timestamp, and success timestamp

#### Scenario: Failed OpenSpec refresh retains last snapshot
- **WHEN** the collector becomes unavailable after previously supplying an OpenSpec snapshot
- **THEN** the cache retains the last OpenSpec snapshot while reporting disconnected connectivity and the latest error

### Requirement: OpenSpec freshness reporting
The API SHALL report OpenSpec freshness as `fresh`, `stale`, or `unavailable` using the same semantics as host and project snapshots: `unavailable` when no OpenSpec snapshot has been cached, `fresh` within the configured stale threshold, and `stale` after that threshold.

#### Scenario: Fresh OpenSpec snapshot reported
- **WHEN** an OpenSpec snapshot was successfully refreshed within the configured stale threshold
- **THEN** the response reports freshness `fresh` and the snapshot age in seconds

#### Scenario: Stale OpenSpec snapshot reported
- **WHEN** the last successful OpenSpec snapshot is older than the configured stale threshold
- **THEN** the response reports freshness `stale` while still returning the cached snapshot

#### Scenario: No OpenSpec snapshot reported unavailable
- **WHEN** the API has never successfully refreshed an OpenSpec snapshot
- **THEN** the response reports freshness `unavailable`, a null snapshot, and a null snapshot age

### Requirement: OpenSpec endpoint contract
The API SHALL expose read-only `GET /api/openspec` returning HTTP 200 with collector connectivity, latest error when disconnected, freshness, snapshot age, and the cached OpenSpec snapshot when available. The response SHALL preserve collection timestamp, host-or-container provenance, change metadata, project/worktree associations, deduplication results, and truncation state, and MUST NOT add task descriptions, specification contents, credentials, or other private document contents.

#### Scenario: Connected OpenSpec status is returned
- **WHEN** a client requests `GET /api/openspec` while a fresh OpenSpec snapshot is cached
- **THEN** the response is HTTP 200 with connected true, freshness `fresh`, snapshot age, and OpenSpec changes including provenance

#### Scenario: Disconnected OpenSpec status is returned
- **WHEN** a client requests `GET /api/openspec` while the collector is unreachable
- **THEN** the response is HTTP 200 with connected false, the latest error, and any previously cached OpenSpec snapshot with its freshness

#### Scenario: Unavailable OpenSpec status is returned
- **WHEN** a client requests `GET /api/openspec` before any OpenSpec snapshot has been cached
- **THEN** the response is HTTP 200 with freshness `unavailable` and null snapshot fields

#### Scenario: API response excludes private contents
- **WHEN** cached OpenSpec changes contain task or specification text in collector-side source files
- **THEN** `GET /api/openspec` returns only metadata fields and does not expose those descriptions or contents

### Requirement: Existing API behavior preserved
Adding OpenSpec tracking SHALL NOT change the `GET /api/health`, `GET /api/version`, `GET /api/collector/status`, `GET /api/projects`, or `GET /api/agents` contracts or prevent those endpoints from serving when OpenSpec collection is unsupported or fails. Existing API host, port, collector socket, refresh interval, request timeout, and stale threshold configuration SHALL continue to apply.

#### Scenario: Existing endpoints remain operational
- **WHEN** OpenSpec refresh fails or an older collector does not support OpenSpec
- **THEN** health, version, collector status, projects, and agents endpoints continue returning their existing responses

#### Scenario: Existing collector configuration still applies
- **WHEN** collector socket, refresh interval, request timeout, or stale threshold overrides are configured
- **THEN** OpenSpec refresh and freshness use those same values

### Requirement: OpenSpec API integration tests
The API SHALL include automated tests using temporary Unix domain sockets and OpenSpec fixtures covering fresh, stale, disconnected, unavailable, timeout, malformed-response, oversized-response, unsupported-method, and cached-retention OpenSpec states without requiring external services or the OpenSpec CLI.

#### Scenario: OpenSpec API failure modes are covered
- **WHEN** the API OpenSpec test suite runs
- **THEN** it verifies the endpoint contract across connected, stale, disconnected, unavailable, timeout, invalid-response, and unsupported-method cases

# agents-api Specification

## Purpose

Defines the API-side collector client, agent snapshot cache and freshness reporting, and the read-only `GET /api/agents` endpoint with graceful disconnected, stale, unavailable, and unsupported states.

## Requirements

### Requirement: API agent collector client
The API collector client SHALL send version 1 `get_agents` requests over the configured Unix domain socket using the existing bounded request timeout and response-size limits, decoding agent snapshots and surfacing connection, timeout, malformed-response, unsupported-method, and collection errors as structured failures without panicking.

#### Scenario: Client fetches agents from collector
- **WHEN** the API requests agents while an extended collector listens on the configured socket
- **THEN** the client receives and decodes a valid agent monitoring snapshot

#### Scenario: Client handles timeout and malformed response
- **WHEN** the collector does not respond within the configured timeout or returns malformed JSON
- **THEN** the agent refresh fails with a structured error and the API remains available

#### Scenario: Older collector lacks agent method
- **WHEN** the collector returns an unsupported-method error for `get_agents`
- **THEN** the API records the agent refresh failure without disrupting host snapshot or project refresh and existing endpoints

### Requirement: Agent snapshot cache and refresh
The API SHALL maintain an in-memory agent snapshot cache refreshed on the configured collector refresh cadence. A successful refresh SHALL store the agent snapshot and API receive timestamp; a failed refresh MUST retain the last successful agent snapshot, mark agent collector connectivity false, and record the latest error.

#### Scenario: Successful agent refresh updates cache
- **WHEN** an agent refresh receives a snapshot from the collector
- **THEN** the cache stores the snapshot and updates connectivity, attempt timestamp, and success timestamp

#### Scenario: Failed agent refresh retains last snapshot
- **WHEN** the collector becomes unavailable after previously supplying an agent snapshot
- **THEN** the cache retains the last agent snapshot while reporting disconnected connectivity and the latest error

### Requirement: Agent freshness reporting
The API SHALL report agent snapshot freshness as `fresh`, `stale`, or `unavailable` using the existing freshness semantics: `unavailable` when no agent snapshot has been cached, `fresh` within the configured stale threshold, and `stale` after the threshold.

#### Scenario: Fresh agent snapshot reported
- **WHEN** an agent snapshot was successfully refreshed within the configured stale threshold
- **THEN** the response reports freshness `fresh` and the snapshot age in seconds

#### Scenario: Stale agent snapshot reported
- **WHEN** the last successful agent snapshot is older than the configured stale threshold
- **THEN** the response reports freshness `stale` while still returning the last snapshot

#### Scenario: No agent snapshot reported unavailable
- **WHEN** the API has never successfully refreshed an agent snapshot
- **THEN** the response reports freshness `unavailable`, a null snapshot, and a null snapshot age

### Requirement: Agents endpoint contract
The API SHALL expose read-only `GET /api/agents` returning HTTP 200 with collector connectivity, latest error when disconnected, freshness, snapshot age, and the cached agent monitoring snapshot when available. The snapshot SHALL preserve collection timestamp, host-or-container provenance, integration statuses, agent states, workspace associations, and truncation state.

#### Scenario: Connected agents status is returned
- **WHEN** a client requests `GET /api/agents` while a fresh agent snapshot is cached
- **THEN** the response is HTTP 200 with connected true, freshness `fresh`, snapshot age, and agent data including provenance and integration status

#### Scenario: Disconnected agents status is returned
- **WHEN** a client requests `GET /api/agents` while the collector is unreachable
- **THEN** the response is HTTP 200 with connected false, the latest error, and any previously cached agent snapshot with its freshness

#### Scenario: Unavailable agents status is returned
- **WHEN** a client requests `GET /api/agents` before any agent snapshot has been cached
- **THEN** the response is HTTP 200 with freshness `unavailable` and null snapshot fields

#### Scenario: Unsupported integration is preserved
- **WHEN** the cached snapshot reports an unsupported integration or unknown agent state
- **THEN** `GET /api/agents` preserves that state without synthesizing live or idle agent data

### Requirement: Existing API behavior preserved
Adding agent monitoring SHALL NOT change the `GET /api/health`, `GET /api/version`, `GET /api/collector/status`, or `GET /api/projects` contracts or prevent those endpoints from serving when agent collection is unsupported or fails. Existing API host, port, collector socket, refresh, timeout, and staleness configuration SHALL continue to apply.

#### Scenario: Existing endpoints remain operational
- **WHEN** agent refresh fails or an older collector does not support agents
- **THEN** health, version, collector status, and projects endpoints continue returning their existing responses

#### Scenario: Existing collector configuration still applies
- **WHEN** collector socket, refresh interval, request timeout, or stale threshold overrides are configured
- **THEN** agent refresh and freshness use those same values

### Requirement: Agents API integration tests
The API SHALL include automated tests using temporary Unix domain sockets and fixtures covering fresh, stale, disconnected, unavailable, timeout, malformed, unsupported-method, and cached-retention agent states without external services.

#### Scenario: Agents API failure modes are covered
- **WHEN** the API agent test suite runs
- **THEN** it verifies the agents endpoint contract across connected, stale, disconnected, unavailable, timeout, invalid-response, and unsupported-method cases

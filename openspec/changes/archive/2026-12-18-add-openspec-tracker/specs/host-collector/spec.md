# Spec Delta

## MODIFIED Requirements

### Requirement: Read-only basic host information collection
The collector SHALL use only read-only local reads confined to fixed system paths, explicitly configured project roots, discovered workspace OpenSpec files, and the explicitly configured agent bridge directory. It MUST NOT execute the OpenSpec CLI, shell commands, or external programs, use the network, modify repositories or OpenSpec files, access Docker or host tmux sockets, query Workmux/tmux, or read Pi session transcripts, prompts, credentials, or model output.

#### Scenario: Snapshot contains basic host information
- **WHEN** the collector serves a snapshot request on a supported Linux environment
- **THEN** the snapshot contains non-empty hostname, OS name, optional OS version, uptime seconds, and a collection timestamp

#### Scenario: Collection failure is reported safely
- **WHEN** a required local system source cannot be read
- **THEN** the collector returns a structured protocol error without panicking or executing a fallback command

#### Scenario: Agent metadata reads stay confined
- **WHEN** the collector serves an agent request
- **THEN** it reads only direct regular metadata files under the configured bridge directory, never session files, repository contents, or external command output

#### Scenario: OpenSpec reads stay confined
- **WHEN** the collector serves an OpenSpec request
- **THEN** it reads only bounded metadata from known OpenSpec paths inside discovered authorized workspaces, never arbitrary files, task descriptions, specification contents, or external command output

### Requirement: Host and container provenance
Every host, project, agent, and OpenSpec snapshot SHALL include provenance identifying whether collection ran in `host` or `container` context. Container execution SHALL be detected from standard container markers so development and test data inside the DevContainer is clearly distinguishable from real host data.

#### Scenario: Container data is marked as container
- **WHEN** the collector runs inside the DevContainer
- **THEN** snapshots report container provenance and API status exposes that provenance

#### Scenario: Host data is marked as host
- **WHEN** the collector runs natively on a host without container markers
- **THEN** snapshots report host provenance

### Requirement: Versioned JSON protocol
The collector and API SHALL communicate using version 1 of a versioned JSON protocol over a Unix domain socket. Requests SHALL include protocol version, request id, and method; responses SHALL include protocol version, matching request id when parseable, and a payload or structured error. The protocol SHALL support `get_snapshot` plus additive `get_projects`, `get_agents`, and `get_openspec`, preserving `get_snapshot` compatibility and omitting payload fields that were not requested.

#### Scenario: Valid snapshot request succeeds
- **WHEN** a client sends a well-formed version 1 snapshot request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and a snapshot

#### Scenario: Valid projects request succeeds
- **WHEN** a client sends a well-formed version 1 projects request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and a project snapshot

#### Scenario: Valid agents request succeeds
- **WHEN** a client sends a well-formed version 1 agents request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and an agent monitoring snapshot

#### Scenario: Valid OpenSpec request succeeds
- **WHEN** a client sends a well-formed version 1 OpenSpec request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and an OpenSpec snapshot

#### Scenario: Unsupported protocol version is rejected
- **WHEN** a client sends a request with a protocol version other than 1
- **THEN** the collector responds with a structured unsupported-version error and does not return a snapshot

### Requirement: Protocol size limits
The protocol SHALL define a maximum request size and maximum response size. The collector SHALL reject requests exceeding the maximum request size without unbounded reading, and clients SHALL reject responses exceeding the maximum response size. Oversized project, agent, or OpenSpec snapshots SHALL be deterministically trimmed and marked truncated so valid partial data fits the response limit.

#### Scenario: Oversized request is rejected
- **WHEN** a client sends a request larger than the configured protocol maximum
- **THEN** the collector returns a structured request-too-large or invalid-request error and closes the connection

#### Scenario: Oversized agent snapshot is trimmed
- **WHEN** an agent snapshot exceeds the protocol response size limit
- **THEN** the collector returns a valid snapshot with trailing agents removed and `truncated: true`

#### Scenario: Oversized OpenSpec snapshot is trimmed
- **WHEN** an OpenSpec snapshot exceeds the protocol response size limit
- **THEN** the collector returns a valid snapshot with trailing changes removed and `truncated: true`

### Requirement: Collector integration tests
The collector crate SHALL include automated integration tests using real Unix domain sockets in temporary directories and temporary Git repository fixtures covering successful host, project, agent, and OpenSpec requests, compatibility, client disconnection, server or client timeout behavior, and invalid requests.

#### Scenario: Collector integration tests cover failure modes
- **WHEN** the collector integration test suite runs
- **THEN** it verifies successful host, project, agent, and OpenSpec exchanges plus disconnection, timeout, malformed request, unsupported version, unknown method, and oversized request handling

## ADDED Requirements

### Requirement: OpenSpec shared snapshot contracts
The collector and API SHALL share OpenSpec snapshot, change metadata, task progress, lifecycle state, project/worktree association, and OpenSpec status response contracts from `crates/core` rather than duplicating them per crate. OpenSpec change records MUST contain only metadata and counts, never task or specification text.

#### Scenario: OpenSpec contracts round trip
- **WHEN** the collector serializes an OpenSpec snapshot and the API deserializes it
- **THEN** both use the shared types from `crates/core` and the round trip preserves all fields

#### Scenario: OpenSpec contracts exclude private contents
- **WHEN** an OpenSpec snapshot is serialized
- **THEN** it includes metadata, counts, state, provenance, and associations without task descriptions or specification contents

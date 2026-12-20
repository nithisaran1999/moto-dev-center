# host-collector Specification

## Purpose

Defines the read-only host collector process, its shared contracts, versioned Unix domain socket protocol, host information snapshot, provenance labeling, and operational safety boundaries.

## Requirements

### Requirement: Independent collector executable
The workspace SHALL provide a separate `moto-collector` executable built from the existing collector crate that runs independently of the API process and serves requests over a Unix domain socket.

#### Scenario: Collector runs as an independent process
- **WHEN** the collector executable is started without the API process
- **THEN** it binds its configured Unix domain socket and serves valid protocol requests

#### Scenario: API process is not required by the collector
- **WHEN** the collector runs while the API is stopped
- **THEN** the collector continues accepting and answering protocol requests

### Requirement: Shared snapshot and protocol models
Shared snapshot, status, protocol request/response, provenance, and error models, including project discovery snapshots, projects, linked worktrees, remote providers, project status responses, agent monitoring snapshots, agent records, agent states, integration statuses, workspace associations, and agent status responses, SHALL live in `crates/core` and be used by both the collector and the API rather than duplicated per crate.

#### Scenario: Both processes share contracts
- **WHEN** the collector serializes a host, project, or agent snapshot and the API deserializes it
- **THEN** both use the shared types from `crates/core` and the round trip preserves all fields

### Requirement: Read-only basic host information collection
The collector SHALL use only read-only fixed system paths, configured mount/project roots, discovered OpenSpec metadata, the configured agent bridge, and explicitly enabled native-host allowlisted Docker GETs. It MUST NOT execute external programs, use general network access, mutate repositories/OpenSpec/Docker, access tmux, or read Pi private content. Docker MUST be disabled by default and forbidden with container provenance outside test-injected mocks.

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

#### Scenario: Docker reads stay confined
- **WHEN** the collector serves a container request with native-host Docker monitoring enabled
- **THEN** it uses only allowlisted read-only Docker API operations and never exposes sensitive metadata or performs container control

### Requirement: Host and container provenance
Every host, project, agent, OpenSpec, system, and container snapshot SHALL include provenance identifying whether collection ran in `host` or `container` context. Container execution SHALL be detected from standard container markers so development and test data inside the DevContainer is clearly distinguishable from real host data.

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
The protocol SHALL define a maximum request size and maximum response size. The collector SHALL reject requests exceeding the maximum request size without unbounded reading, and clients SHALL reject responses exceeding the maximum response size. Oversized project, agent, OpenSpec, system mount, or container snapshots SHALL be deterministically trimmed and marked truncated so valid partial data fits the response limit.

#### Scenario: Oversized request is rejected
- **WHEN** a client sends a request larger than the configured protocol maximum
- **THEN** the collector returns a structured request-too-large or invalid-request error and closes the connection

#### Scenario: Oversized agent snapshot is trimmed
- **WHEN** an agent snapshot exceeds the protocol response size limit
- **THEN** the collector returns a valid snapshot with trailing agents removed and `truncated: true`

#### Scenario: Oversized OpenSpec snapshot is trimmed
- **WHEN** an OpenSpec snapshot exceeds the protocol response size limit
- **THEN** the collector returns a valid snapshot with trailing changes removed and `truncated: true`

#### Scenario: Oversized system or container snapshot is trimmed
- **WHEN** configured mounts or containers make a system or container response exceed the protocol size limit
- **THEN** the collector removes trailing entries deterministically, marks the snapshot truncated, and returns a valid bounded response

### Requirement: Protocol timeouts
The collector SHALL enforce bounded I/O timeouts for each connection, and the API client SHALL enforce a bounded request timeout. A connection that fails to complete a request within its timeout SHALL be closed without blocking other requests.

#### Scenario: Idle connection times out
- **WHEN** a client connects and sends no complete request within the configured timeout
- **THEN** the collector closes the connection and remains able to serve subsequent requests

### Requirement: Invalid request handling
The collector SHALL return structured errors for malformed JSON, missing or invalid required fields, unknown methods, oversized requests, and unsupported protocol versions without terminating the collector process.

#### Scenario: Malformed request returns error and server survives
- **WHEN** a client sends invalid JSON followed by a valid request in a new connection
- **THEN** the invalid request receives a structured error and the subsequent valid request succeeds

### Requirement: Unix domain socket configuration and lifecycle
The collector SHALL read its Unix domain socket path and optional production socket mode/group from environment configuration, retain user-only `0600` permissions by default, create production group sockets without any world-accessible window, safely handle a leftover socket at the configured path, and remove only the socket it created during graceful shutdown. It MUST reject unsafe production directory/mode/group settings and MUST NOT remove a regular non-socket file.

#### Scenario: Default socket is used
- **WHEN** the collector starts without a socket path or production group override
- **THEN** it listens on the documented default socket path with user-only `0600` permissions

#### Scenario: Custom socket path is used
- **WHEN** the collector starts with a valid socket path override
- **THEN** it listens on that path and does not listen on the default path

#### Scenario: Production restricted group socket is created
- **WHEN** the collector starts with explicit production socket group/mode configuration in a restricted `0750` runtime directory
- **THEN** it binds the socket owned by the collector user and restricted group with mode `0660`, without ever exposing world permissions

#### Scenario: Unsafe production socket configuration is rejected
- **WHEN** production socket group mode is configured with an unknown group, invalid mode, or missing/unsafe runtime directory
- **THEN** the collector fails startup before binding the socket or modifying the directory

#### Scenario: Graceful shutdown cleans up socket
- **WHEN** the collector receives SIGINT or SIGTERM
- **THEN** it stops accepting new connections, completes or times out in-flight work, removes the socket it created, and exits cleanly

### Requirement: Collector structured logging
The collector SHALL emit structured logs for startup configuration, socket binding, protocol requests and errors, collection failures, and shutdown, with verbosity controllable through standard log filtering.

#### Scenario: Collector lifecycle is logged
- **WHEN** the collector starts, serves a request, encounters an invalid request, and shuts down
- **THEN** structured logs record the startup, request outcome, error, and shutdown events

### Requirement: Collector integration tests
The collector crate SHALL include automated integration tests using real Unix domain sockets in temporary directories, temporary Git repository fixtures, fixed system-source fixtures, and a mock Docker API Unix socket covering successful host, project, agent, OpenSpec, system, and container requests, compatibility, client disconnection, server or client timeout behavior, and invalid requests.

#### Scenario: Collector integration tests cover failure modes
- **WHEN** the collector integration test suite runs
- **THEN** it verifies successful exchanges for every method plus disconnection, timeout, malformed request, unsupported version, unknown method, oversized request, partial metric availability, Docker-disabled/unavailable behavior, and sensitive-data exclusion without requiring a real Docker daemon

### Requirement: OpenSpec shared snapshot contracts
The collector and API SHALL share OpenSpec snapshot, change metadata, task progress, lifecycle state, project/worktree association, and OpenSpec status response contracts from `crates/core` rather than duplicating them per crate. OpenSpec change records MUST contain only metadata and counts, never task or specification text.

#### Scenario: OpenSpec contracts round trip
- **WHEN** the collector serializes an OpenSpec snapshot and the API deserializes it
- **THEN** both use the shared types from `crates/core` and the round trip preserves all fields

#### Scenario: OpenSpec contracts exclude private contents
- **WHEN** an OpenSpec snapshot is serialized
- **THEN** it includes metadata, counts, state, provenance, and associations without task descriptions or specification contents

### Requirement: Additive AI usage protocol method and shared contracts
The version-1 collector protocol SHALL add an additive `get_ai_usage` method, and hybrid AI usage contracts (bridge metadata/status, subscriptions, account-wide usage, local project usage, integrations, query/summary/breakdown types) SHALL live in `crates/core` and be shared by collector and API. Existing protocol methods, backward-compatible response shapes, provenance rules, and request/response size limits MUST remain unchanged.

#### Scenario: Usage method round-trips shared contracts
- **WHEN** the collector serializes an AI usage response and the API deserializes it
- **THEN** both use shared `crates/core` types and the round trip preserves scope separation, provider capability/status metadata, provenance, freshness, truncation, limits, cost, and local project fields

#### Scenario: Existing methods remain compatible
- **WHEN** clients send existing version-1 snapshot, project, agent, OpenSpec, system, container, or workspace bridge requests
- **THEN** responses remain compatible and do not require or include AI usage payloads

#### Scenario: Unsupported collector handled safely
- **WHEN** the API sends `get_ai_usage` to an older collector that does not support the method
- **THEN** the collector returns a structured unsupported-method error and API endpoints unrelated to AI usage continue serving

### Requirement: AI usage response size bounding
Oversized hybrid AI usage collector responses SHALL be deterministically trimmed to fit the version-1 protocol response limit by removing oldest non-limit history data first and setting explicit history truncation/partial flags. Trimming MUST preserve subscription limit/reset/status metadata and MUST NOT silently drop newer data or fabricate zeros.

#### Scenario: Oversized usage response is trimmed
- **WHEN** a valid dedicated usage snapshot would cause a `get_ai_usage` response to exceed `MAX_RESPONSE_BYTES`
- **THEN** the collector removes oldest usage history deterministically, marks history truncated/partial in API-visible metadata, and returns valid bounded JSON while preserving current subscription limits/statuses

#### Scenario: Minimal usage state still fits
- **WHEN** the usage metadata envelope itself exceeds a very small configured response limit
- **THEN** the collector returns a valid unavailable/truncated usage response rather than invalid JSON, an oversized response, or a panic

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
Shared snapshot, status, protocol request/response, provenance, and error models, including project discovery snapshots, projects, linked worktrees, remote providers, and project status responses, SHALL live in `crates/core` and be used by both the collector and the API rather than duplicated per crate.

#### Scenario: Both processes share contracts
- **WHEN** the collector serializes a host or project snapshot and the API deserializes it
- **THEN** both use the shared types from `crates/core` and the round trip preserves all fields

### Requirement: Read-only basic host information collection
The collector SHALL collect hostname, operating system name, operating system version when available, uptime, and collection timestamp using only fixed local system reads. Project discovery SHALL read only explicitly configured roots and read-only Git metadata and working-tree state. It MUST NOT execute shell commands, invoke external programs, use the network, modify repositories, access the Docker socket, access the host tmux socket, or query Workmux, Docker, or Pi.

#### Scenario: Snapshot contains basic host information
- **WHEN** the collector serves a snapshot request on a supported Linux environment
- **THEN** the snapshot contains non-empty hostname, operating system name, uptime seconds, and a collection timestamp

#### Scenario: Collection failure is reported safely
- **WHEN** a required local system source cannot be read
- **THEN** the collector returns a structured protocol error without panicking or executing a fallback command

### Requirement: Host and container provenance
Every host and project snapshot SHALL include provenance identifying whether collection ran in `host` or `container` context. Container execution SHALL be detected from standard container markers so development and test data inside the DevContainer is clearly distinguishable from real host data.

#### Scenario: Container data is marked as container
- **WHEN** the collector runs inside the DevContainer
- **THEN** snapshots report container provenance and API status exposes that provenance

#### Scenario: Host data is marked as host
- **WHEN** the collector runs natively on a host without container markers
- **THEN** snapshots report host provenance

### Requirement: Versioned JSON protocol
The collector and API SHALL communicate using version 1 of a versioned JSON protocol over a Unix domain socket. Requests SHALL include protocol version, request id, and method; responses SHALL include protocol version, matching request id when parseable, and a payload or structured error. The protocol SHALL support `get_snapshot` plus additive `get_projects`, preserving `get_snapshot` compatibility.

#### Scenario: Valid snapshot request succeeds
- **WHEN** a client sends a well-formed version 1 snapshot request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and a snapshot

#### Scenario: Valid projects request succeeds
- **WHEN** a client sends a well-formed version 1 projects request
- **THEN** the collector responds with a version 1 success response containing the matching request identifier and a project snapshot

#### Scenario: Unsupported protocol version is rejected
- **WHEN** a client sends a request with a protocol version other than 1
- **THEN** the collector responds with a structured unsupported-version error and does not return a snapshot

### Requirement: Protocol size limits
The protocol SHALL define a maximum request size and maximum response size. The collector SHALL reject requests exceeding the maximum request size without unbounded reading, and clients SHALL reject responses exceeding the maximum response size.

#### Scenario: Oversized request is rejected
- **WHEN** a client sends a request larger than the configured protocol maximum
- **THEN** the collector returns a structured request-too-large or invalid-request error and closes the connection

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
The collector SHALL read its Unix domain socket path from environment configuration with a documented default, create the socket with user-only permissions where supported, safely handle a leftover socket at the configured path, and remove the socket it created during graceful shutdown. A regular non-socket file at the configured path MUST NOT be removed.

#### Scenario: Default socket is used
- **WHEN** the collector starts without a socket path override
- **THEN** it listens on the documented default socket path

#### Scenario: Custom socket path is used
- **WHEN** the collector starts with a valid socket path override
- **THEN** it listens on that path and does not listen on the default path

#### Scenario: Graceful shutdown cleans up socket
- **WHEN** the collector receives SIGINT or SIGTERM
- **THEN** it stops accepting new connections, completes or times out in-flight work, removes the socket it created, and exits cleanly

### Requirement: Collector structured logging
The collector SHALL emit structured logs for startup configuration, socket binding, protocol requests and errors, collection failures, and shutdown, with verbosity controllable through standard log filtering.

#### Scenario: Collector lifecycle is logged
- **WHEN** the collector starts, serves a request, encounters an invalid request, and shuts down
- **THEN** structured logs record the startup, request outcome, error, and shutdown events

### Requirement: Collector integration tests
The collector crate SHALL include automated integration tests using real Unix domain sockets in temporary directories and temporary Git repository fixtures covering successful host and project requests, compatibility, client disconnection, server or client timeout behavior, and invalid requests.

#### Scenario: Collector integration tests cover failure modes
- **WHEN** the collector integration test suite runs
- **THEN** it verifies successful host and project exchanges plus disconnection, timeout, malformed request, unsupported version, unknown method, and oversized request handling

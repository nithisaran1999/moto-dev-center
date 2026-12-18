# Spec Delta

## MODIFIED Requirements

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

### Requirement: Collector integration tests
The collector crate SHALL include automated integration tests using real Unix domain sockets in temporary directories and temporary Git repository fixtures covering successful host and project requests, compatibility, client disconnection, server or client timeout behavior, and invalid requests.

#### Scenario: Collector integration tests cover failure modes
- **WHEN** the collector integration test suite runs
- **THEN** it verifies successful host and project exchanges plus disconnection, timeout, malformed request, unsupported version, unknown method, and oversized request handling

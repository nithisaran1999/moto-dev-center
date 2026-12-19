# Spec Delta

## MODIFIED Requirements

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

### Requirement: Collector integration tests
The collector crate SHALL include automated integration tests using real Unix domain sockets in temporary directories, temporary Git repository fixtures, fixed system-source fixtures, and a mock Docker API Unix socket covering successful host, project, agent, OpenSpec, system, and container requests, compatibility, client disconnection, server or client timeout behavior, and invalid requests.

#### Scenario: Collector integration tests cover failure modes
- **WHEN** the collector integration test suite runs
- **THEN** it verifies successful exchanges for every method plus disconnection, timeout, malformed request, unsupported version, unknown method, oversized request, partial metric availability, Docker-disabled/unavailable behavior, and sensitive-data exclusion without requiring a real Docker daemon

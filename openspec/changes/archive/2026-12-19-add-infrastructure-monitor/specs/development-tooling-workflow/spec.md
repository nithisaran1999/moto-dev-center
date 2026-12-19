# Spec Delta

## MODIFIED Requirements

### Requirement: Collector run and test recipes
The repository SHALL provide Just recipes to run the `moto-collector` executable and to run the automated collector and collector-status tests, including deterministic system-resource fixtures and mock Docker API coverage. Existing Just recipes and the behavior of `just check`, `just build`, and `just doctor` SHALL be preserved, and workspace checks and builds SHALL include the collector binary.

#### Scenario: Collector recipes are available
- **WHEN** a developer runs `just --list`
- **THEN** recipes for running the collector and testing collector behavior are listed alongside the existing recipes

#### Scenario: Collector tests can run independently
- **WHEN** a developer runs the collector test recipe
- **THEN** the collector protocol, system-resource, mock-Docker, API system/container, and existing collector integration tests execute and report their results without a real Docker daemon

#### Scenario: Existing quality gates include the collector
- **WHEN** a developer runs `just check` and `just build`
- **THEN** the collector crate and executable are linted, tested, and built successfully alongside the rest of the workspace

### Requirement: Collector architecture and provenance documented
`README.md`, `AGENTS.md`, and `docs/architecture.md` SHALL document collector protocol/configuration, system/container endpoints, safety boundaries, mock testing, and host/container provenance. They SHALL require native-host production collection and explicit Docker opt-in, warn that Docker socket access grants elevated privileges, and prohibit API/DevContainer Docker mounts, sensitive-data exposure, automatic host modification, and deployment.

#### Scenario: Contributor understands collector boundaries
- **WHEN** a new contributor or agent reads the project documentation
- **THEN** they can identify fixed system sources, configured mounts, the collector socket, protocol version, status/system/container endpoints, native-only allowlisted Docker reads, and prohibited shell, tmux, sensitive-data, and container-control capabilities

#### Scenario: Container test data is clearly distinguished
- **WHEN** a developer runs the collector inside the DevContainer
- **THEN** the documentation explains that reported system data is container test data labeled with container provenance, Docker integration is unsupported there outside test-injected mocks, and neither is actual native host Docker data

#### Scenario: Production host operation is described safely
- **WHEN** a developer reads the production deployment guidance
- **THEN** the documentation describes manually enabling the native collector and Docker access, warns that Docker socket access is highly privileged, prohibits API/DevContainer socket mounts and sensitive-data exposure, and performs no host package installation, infrastructure modification, or automatic deployment

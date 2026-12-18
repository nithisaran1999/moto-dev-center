# Spec Delta

## ADDED Requirements

### Requirement: Collector run and test recipes
The repository SHALL provide Just recipes to run the `moto-collector` executable and to run the automated collector and collector-status tests. Existing Just recipes and the behavior of `just check`, `just build`, and `just doctor` SHALL be preserved, and workspace checks and builds SHALL include the collector binary.

#### Scenario: Collector recipes are available
- **WHEN** a developer runs `just --list`
- **THEN** recipes for running the collector and testing collector behavior are listed alongside the existing recipes

#### Scenario: Collector tests can run independently
- **WHEN** a developer runs the collector test recipe
- **THEN** the collector protocol and API collector integration tests execute and report their results

#### Scenario: Existing quality gates include the collector
- **WHEN** a developer runs `just check` and `just build`
- **THEN** the collector crate and executable are linted, tested, and built successfully alongside the rest of the workspace

### Requirement: Collector architecture and provenance documented
`docs/architecture.md`, `README.md`, and `AGENTS.md` SHALL describe the collector process, Unix domain socket protocol, configuration variables, API status endpoint, safety boundaries, and the distinction between container test data and actual host data. They SHALL state that production collection is intended to run natively on the Arch host and that host prerequisites remain explicit manual steps.

#### Scenario: Contributor understands collector boundaries
- **WHEN** a new contributor or agent reads the project documentation
- **THEN** they can identify the collector process, socket configuration, protocol version, status endpoint, and prohibited capabilities such as shell execution and Docker or tmux socket access

#### Scenario: Container test data is clearly distinguished
- **WHEN** a developer runs the collector inside the DevContainer
- **THEN** the documentation explains that reported data is container test data labeled with container provenance and is not actual host data

#### Scenario: Production host operation is described safely
- **WHEN** a developer reads the production deployment guidance
- **THEN** the documentation describes running the collector natively on the Arch host as an explicit manual host prerequisite without installing host packages, modifying host infrastructure, or mounting forbidden sockets automatically

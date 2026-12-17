# Spec Delta

## Purpose

Defines the repeatable developer workflow for the repository: environment verification, setup, local development, quality gates, documentation, and safe tracking of project-level OpenSpec and agent assets.

## ADDED Requirements

### Requirement: Just command interface
The repository SHALL provide a `justfile` exposing `setup`, `doctor`, `dev`, `dev-api`, `dev-web`, `fmt`, `lint`, `test`, `check`, `build`, and `clean` recipes while preserving existing recipes and DevContainer behavior.

#### Scenario: Listing available recipes
- **WHEN** a developer runs `just --list` from the repository root
- **THEN** all required recipe names are listed alongside the preserved existing recipes

### Requirement: Environment doctor
`just doctor` SHALL report workspace, user, branch, and required tool versions and SHALL succeed when the development toolchain is available, failing with an actionable message when a required tool is missing.

#### Scenario: Toolchain is complete
- **WHEN** a developer runs `just doctor` in the configured development environment
- **THEN** the command reports tool versions and exits successfully

#### Scenario: Required tool is missing
- **WHEN** a required tool is not available on the path
- **THEN** `just doctor` exits non-zero and identifies the missing tool

### Requirement: Setup and dependency preparation
`just setup` SHALL prepare the local workspace dependencies within the repository, including frontend dependency installation, without installing system packages or modifying infrastructure outside the repository.

#### Scenario: Fresh workspace setup
- **WHEN** a developer runs `just setup` in a fresh checkout
- **THEN** workspace dependencies are prepared inside the repository and the command succeeds

### Requirement: Development servers
`just dev` SHALL start both the backend API and the frontend development server together, forwarding shutdown signals so both processes stop when development ends. `just dev-api` SHALL run only the backend and `just dev-web` SHALL run only the frontend.

#### Scenario: Starting the full development stack
- **WHEN** a developer runs `just dev`
- **THEN** the backend listens on its configured port, the frontend serves the dashboard, and interrupting the command stops both processes

#### Scenario: Running a single service
- **WHEN** a developer runs `just dev-api` or `just dev-web`
- **THEN** only the selected service starts

### Requirement: Formatting, linting, and testing
`just fmt` SHALL format Rust and frontend code, `just lint` SHALL run non-mutating static checks for both Rust and frontend, and `just test` SHALL run backend tests and frontend checks where applicable.

#### Scenario: Formatting repository code
- **WHEN** a developer runs `just fmt`
- **THEN** Rust and frontend sources are formatted using the configured formatters

#### Scenario: Linting detects problems without modifying files
- **WHEN** a developer runs `just lint`
- **THEN** Rust and frontend linters run in check-only mode and report any issues

### Requirement: Integrated check and production build
`just check` SHALL run the non-mutating quality gate covering formatting verification, linting, backend tests, and frontend checks. `just build` SHALL produce the backend release binary and the static production frontend build. `just clean` SHALL remove generated build artifacts within the repository.

#### Scenario: Repository passes the quality gate
- **WHEN** a developer runs `just check` on a clean implementation
- **THEN** formatting, lint, tests, and frontend checks all pass and the command exits zero

#### Scenario: Production build succeeds
- **WHEN** a developer runs `just build`
- **THEN** the Rust backend and static SvelteKit frontend build successfully

#### Scenario: Cleaning build outputs
- **WHEN** a developer runs `just clean`
- **THEN** generated backend and frontend build artifacts are removed without deleting source files or local configuration

### Requirement: Project documentation
The repository SHALL include `README.md`, `AGENTS.md`, and `docs/architecture.md` documenting setup, available commands, architecture and crate boundaries, safety constraints, and contribution workflow for humans and agents.

#### Scenario: Documentation covers onboarding and architecture
- **WHEN** a new contributor or agent reads the project documentation
- **THEN** they find setup instructions, workflow commands, the modular monolith architecture, safety constraints, and guidance for working with OpenSpec

### Requirement: Versioned OpenSpec and agent assets
Project-level OpenSpec skills and prompts SHALL be tracked by Git, while credentials, local environment files, and agent session or runtime data SHALL remain ignored.

#### Scenario: Reviewing tracked project assets
- **WHEN** the repository contents are inspected
- **THEN** project-level OpenSpec skills and prompts are present as tracked files and no credentials, secret files, or agent session data are tracked

### Requirement: Preserved environment scaffolding
The existing DevContainer configuration SHALL remain in place unless a change is necessary for the bootstrap, and the bootstrap SHALL NOT modify infrastructure outside the repository.

#### Scenario: DevContainer still functions
- **WHEN** the repository is opened in the configured DevContainer
- **THEN** the existing environment configuration remains valid and `just doctor` can run as the post-create step

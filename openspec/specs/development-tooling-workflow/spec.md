# development-tooling-workflow Specification

## Purpose

Defines the developer-facing Just commands and operational documentation for verifying container workspaces and Git worktrees, validating OpenSpec, installing frozen dependencies, smoke-testing development, and safely operating the host/container workflow.

## Requirements

### Requirement: Existing Just recipes preserved
The repository SHALL preserve the existing `default`, `doctor`, `setup`, `dev`, `dev-api`, `dev-web`, `fmt`, `lint`, `test`, `check`, `build`, and `clean` recipes and their documented behavior while adding new recipes. `just doctor`, `just check`, and `just build` SHALL continue to pass on the updated project.

#### Scenario: Existing recipes remain available
- **WHEN** a developer runs `just --list`
- **THEN** all previously available recipes are still listed alongside the new recipes

#### Scenario: Existing quality gates remain green
- **WHEN** a developer runs `just doctor`, `just check`, and `just build` after the tooling changes
- **THEN** all three commands succeed

### Requirement: Workspace verification recipe
The repository SHALL provide a non-mutating Just recipe for workspace verification that checks container path parity, required main and sibling worktree paths, shared Pi mount readability, permissions, Git metadata, and required SSH forwarding, with clear failures and no automatic repair.

#### Scenario: Workspace verification succeeds on a valid workspace
- **WHEN** the workspace verification recipe runs in a correctly configured main or linked workspace
- **THEN** it reports the validated paths and capabilities and exits successfully

#### Scenario: Workspace verification reports invalid configuration
- **WHEN** a required path is missing, wrong, unreadable, or unwritable or expected metadata cannot be resolved
- **THEN** the recipe exits non-zero with an actionable message and makes no filesystem or mount changes

### Requirement: Git worktree validation recipe
The repository SHALL provide a non-destructive Just recipe that validates Git repository and linked-worktree metadata, including worktree directory, common repository directory, and worktree listing, without creating, moving, or removing worktrees or changing refs.

#### Scenario: Main repository validation passes
- **WHEN** the worktree validation recipe runs from the main repository inside the container
- **THEN** it reports valid main-repository metadata and exits successfully

#### Scenario: Linked worktree validation passes
- **WHEN** the recipe runs from a linked worktree under the sibling worktree root inside the container
- **THEN** it resolves the shared repository metadata and exits successfully

#### Scenario: Broken worktree metadata fails validation
- **WHEN** the current directory's Git worktree pointer or common metadata cannot be resolved
- **THEN** the recipe exits non-zero with a diagnostic and does not attempt repair or cleanup

### Requirement: OpenSpec listing and validation recipes
The repository SHALL provide Just recipes to list active changes and specs and to validate either a named change or all active changes using strict OpenSpec validation.

#### Scenario: OpenSpec inventory is listed
- **WHEN** a developer runs the OpenSpec listing recipe
- **THEN** active changes and available specs are reported using the installed OpenSpec CLI

#### Scenario: OpenSpec validation fails on an invalid change
- **WHEN** the validation recipe runs against an invalid or incomplete change
- **THEN** strict validation reports the errors and the recipe exits non-zero

#### Scenario: OpenSpec validation succeeds for valid changes
- **WHEN** the validation recipe runs against a valid named change or all active changes
- **THEN** strict validation succeeds and the recipe exits zero

### Requirement: Frozen dependency installation recipe
The repository SHALL provide a Just recipe that installs project dependencies from lockfiles using Cargo locked fetching and Bun frozen-lockfile installation, local to the current worktree, without rewriting lockfiles or installing host packages.

#### Scenario: Frozen installation succeeds in a new worktree
- **WHEN** the frozen dependency recipe runs in a fresh linked worktree inside the container
- **THEN** dependencies are prepared for that worktree and no tracked files are modified

#### Scenario: Stale lockfile fails safely
- **WHEN** Cargo or Bun lockfile contents do not match a manifest
- **THEN** the frozen installation fails with a clear error and does not update the lockfile

### Requirement: Development workflow smoke-test recipe
The repository SHALL provide a Just recipe that starts the development workflow, waits for the API health endpoint to return HTTP 200 with `status` of `"ok"`, verifies the frontend is reachable, and terminates all processes it started even when a check fails.

#### Scenario: Smoke test passes
- **WHEN** the development smoke-test recipe runs in an environment with free configured ports
- **THEN** it starts the API and frontend, verifies the health response and frontend reachability, stops its child processes, and exits successfully

#### Scenario: Smoke test cleans up on failure
- **WHEN** either service fails to start or fails its health/readiness check
- **THEN** the recipe reports the failure, terminates its started processes, and exits non-zero

### Requirement: Host and container responsibilities documented
`README.md`, `AGENTS.md`, and `docs/architecture.md` SHALL document which responsibilities belong to the Arch host and which belong to the DevContainer, including that Workmux, tmux, Git worktree orchestration, Docker, and SSH agent live on the host while Rust, Bun, Just, OpenSpec, and Pi run in the container. They SHALL identify unverified host configuration as an explicit prerequisite and prohibit installing development tools on the host.

#### Scenario: Contributor can identify responsibility boundaries
- **WHEN** a new contributor or agent reads the project documentation
- **THEN** they can identify what must run on the host, what runs in the container, and which host prerequisites must already exist

### Requirement: Workspace lifecycle documented
The documentation SHALL describe creating a Workmux workspace, assigning a task to Pi Agent, reviewing and testing changes, pushing a branch manually, and opening a GitHub pull request. It MUST state that commits, pushes, merges, archives, and deployments are manual actions and are never performed automatically.

#### Scenario: Developer follows the workspace lifecycle
- **WHEN** a developer reads the workspace workflow documentation
- **THEN** they find documented steps for creating a workspace, starting Pi with a task, reviewing/testing the result, pushing with approval, and opening a pull request

#### Scenario: Manual Git and deployment boundaries are explicit
- **WHEN** the documentation describes push and pull-request steps
- **THEN** it clearly states that no commit, push, merge, archive, or deploy happens automatically

### Requirement: Safe cleanup and concurrent port limitations documented
The documentation SHALL describe safe worktree cleanup that requires a clean workspace, avoids destructive Git commands, and does not automatically remove branches. It SHALL also explain that workspaces in the single container share networking, so default API and frontend ports can collide, and document how to avoid or resolve conflicts.

#### Scenario: Safe cleanup is documented
- **WHEN** a developer needs to remove a finished workspace
- **THEN** the documentation describes verifying a clean state and using non-destructive worktree removal while leaving branch deletion to explicit manual action

#### Scenario: Concurrent port limitation is documented
- **WHEN** two workspaces try to run development servers at the same time
- **THEN** the documentation explains the shared-container port collision and the available manual port configuration or one-at-a-time workflow

### Requirement: Mount and permission recovery documented
The documentation SHALL provide recovery procedures for incorrect mounts, missing sibling worktrees, unreadable shared Pi configuration, wrong ownership or permissions, unavailable SSH forwarding, and container reuse with stale mounts, including validation commands and safe container restart or recreation steps without exposing forbidden sockets.

#### Scenario: Developer recovers from a mount or permission failure
- **WHEN** workspace verification reports a missing mount or permission problem
- **THEN** the documentation provides steps to inspect host paths, correct ownership or mount configuration on the host, restart or recreate the container if needed, and re-run verification without mounting the Docker or tmux socket

### Requirement: Secret, session, and runtime data hygiene
Tracked repository content SHALL NOT include credentials, tokens, private configuration, Pi sessions, worktree runtime data, or other secrets. Ignore rules and verification steps SHALL protect local Pi configuration and session/runtime paths while keeping project skills and prompts trackable.

#### Scenario: Sensitive runtime paths are ignored
- **WHEN** a developer creates local Pi credentials, settings, sessions, or workspace runtime data in the repository environment
- **THEN** Git ignores those files and they do not appear as tracked content

#### Scenario: Tracked assets contain no secrets or sessions
- **WHEN** the final change is reviewed before commit
- **THEN** no credentials, tokens, private configuration, session files, or runtime data are present among tracked project files

### Requirement: Automation safety boundaries
Repository scripts and recipes SHALL NOT mount the Docker socket, expose the host tmux socket, install host packages, modify global Workmux configuration, run destructive Git commands, or perform automatic commits, pushes, merges, archives, or deployments.

#### Scenario: Safety boundaries are preserved
- **WHEN** the new recipes, scripts, Workmux configuration, and DevContainer configuration are reviewed
- **THEN** none of them perform forbidden socket mounts, host installation, global Workmux edits, destructive Git operations, or automatic history/deployment actions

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

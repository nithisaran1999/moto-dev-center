# workmux-agent-workspaces Specification

## Purpose

Defines the host-side Workmux integration that creates isolated Git worktree workspaces from `main` and launches Pi inside the persistent project container at each workspace's exact path, while keeping host configuration explicit and non-destructive.

## Requirements

### Requirement: Project-level Workmux configuration
Worktree and agent orchestration settings SHALL live in a tracked project-level `.workmux.yaml` at the repository root. Applying or verifying the integration MUST NOT modify global Workmux configuration automatically.

#### Scenario: Project configuration is tracked
- **WHEN** the repository is inspected for Workmux integration
- **THEN** `.workmux.yaml` exists at the repository root and contains project-scoped settings

#### Scenario: Global configuration remains untouched
- **WHEN** the Workmux integration is applied or smoke-tested
- **THEN** no global or user-level Workmux configuration file is modified by repository automation

### Requirement: Default base branch main
The project Workmux configuration SHALL use `main` as the default base branch for newly created workspaces.

#### Scenario: New workspace starts from main
- **WHEN** a new workspace is created with the project Workmux configuration and no base-branch override
- **THEN** Workmux uses `main` as the base branch

### Requirement: Pi launches in the persistent container at the worktree path
The Workmux workspace command SHALL launch Pi inside the persistent `dev-moto-dev-center` container using the workspace's absolute worktree path as Pi's working directory, rather than using the main repository path or starting a separate container.

#### Scenario: Pi working directory matches the workspace
- **WHEN** Workmux opens a new linked worktree workspace and starts Pi
- **THEN** Pi runs inside `dev-moto-dev-center` with its working directory equal to that linked worktree's absolute host/container path

#### Scenario: Main repository path is not used for linked workspaces
- **WHEN** Pi starts in a linked worktree workspace
- **THEN** its working directory is not the main repository root

### Requirement: Concurrent agent workspaces
Multiple Workmux workspaces SHALL be able to run Pi concurrently inside the single persistent container, each with its own working directory, branch checkout, and workspace-scoped session storage.

#### Scenario: Two workspaces run concurrently
- **WHEN** two different linked worktrees are opened in separate tmux windows and both start Pi
- **THEN** both Pi processes run inside `dev-moto-dev-center` with their respective worktree paths and distinct session storage

### Requirement: Agent status tracking compatibility documented
The repository documentation SHALL record verified Workmux 0.1.286 and Pi 1.10.0 status compatibility, state that native Workmux tracking is unsupported in the containerized architecture, and describe the opt-in project-scoped Pi status bridge and manual restricted host-directory prerequisite. It MUST NOT claim live status support unless verified.

#### Scenario: Compatibility findings are documented
- **WHEN** a developer reads the development tooling documentation
- **THEN** it identifies the verified host Workmux and Pi versions, explains that Workmux native status requires host Workmux/tmux access unavailable in the container, and states that native status tracking is unsupported

#### Scenario: Unsupported status is not presented as live
- **WHEN** agent status tracking is not verified for the native Workmux and Pi combination
- **THEN** documentation and project automation describe it as unsupported or diagnostic rather than displaying a false live status

#### Scenario: Opt-in Pi status bridge is documented
- **WHEN** a developer wants to enable agent monitoring
- **THEN** the documentation describes the project-scoped opt-in Pi extension, the `MOTO_AGENT_STATUS_DIR` metadata bridge, the manually provisioned restricted runtime directory and bind mount, and the privacy and no-global-configuration boundaries

### Requirement: Safe dependency initialization for new worktrees
A new linked worktree SHALL have a documented, repo-local initialization method that installs dependencies from frozen lockfiles inside the container at that worktree path without changing tracked lockfiles or installing host packages.

#### Scenario: New worktree dependencies initialize safely
- **WHEN** the documented frozen dependency initialization runs in a fresh linked worktree inside the container
- **THEN** Cargo and Bun dependencies are prepared for that worktree, lockfile mismatches fail instead of rewriting lockfiles, and `git status` shows no tracked lockfile modifications

### Requirement: Explicit host prerequisites and failure behavior
The Workmux integration SHALL treat the installed Workmux and tmux versions, Docker/DevContainer orchestration, running persistent container, SSH agent, shared `/srv/pi` mount, sibling worktree root, and project Workmux schema compatibility as explicit prerequisites. If a prerequisite is missing or incompatible, the workflow SHALL fail clearly without installing host tools, editing global Workmux configuration, or silently starting a fallback container.

#### Scenario: Missing container prerequisite fails clearly
- **WHEN** a Workmux workspace launch is attempted while `dev-moto-dev-center` is not running or required host paths are unavailable
- **THEN** the launch fails with an actionable prerequisite message and does not start a replacement container or alter global Workmux configuration

#### Scenario: Workmux schema compatibility is checked
- **WHEN** the project `.workmux.yaml` is validated against the host Workmux version
- **THEN** unsupported keys or capabilities are reported explicitly and documented as prerequisites or blockers rather than guessed around

### Requirement: Workmux smoke-test workspace
A documented smoke-test procedure SHALL allow launching a temporary Workmux workspace from the project configuration and verifying that it opens in the persistent container at the correct worktree path with project OpenSpec skills available. The procedure MUST NOT automatically delete branches, remove worktrees destructively, or commit, push, or merge changes.

#### Scenario: Smoke-test workspace launches correctly
- **WHEN** a developer follows the documented Workmux smoke-test procedure on a host with the required prerequisites
- **THEN** the new workspace launches inside `dev-moto-dev-center` at its linked worktree path and confirms project skills and workspace identity are visible

#### Scenario: Smoke test cleanup is manual and safe
- **WHEN** the smoke-test procedure completes
- **THEN** it leaves cleanup to explicit user action and does not run destructive Git commands or automatic Git history operations

### Requirement: Manual CLI creation preserves owner Workmux and DevContainer workflow
Workspace creation SHALL be performed only by the explicit manual non-root owner CLI using canonical project/worktree-root paths and the Workmux branch-directory convention (`/` in branch replaced by `-`) under the explicitly selected worktree root. It SHALL NOT launch Workmux, tmux, Pi, containers, dependency installation, or agents, and SHALL NOT modify global Workmux/Pi/Git configuration or `.workmux.yaml`.

#### Scenario: Manual creation does not launch Workmux or Pi
- **WHEN** an operator confirms manual CLI creation
- **THEN** only the linked worktree and new branch are created and no Workmux pane, tmux session, Pi process, container, dependency install, or agent starts

#### Scenario: Created worktree remains usable by existing manual workflows
- **WHEN** the operator later chooses to use normal Git/Workmux/DevContainer/Pi workflows in the created worktree
- **THEN** it is a normal owner-owned Git-registered linked worktree at the expected path and existing project workflow remains compatible with no wildcard `safe.directory` or ACL grant

### Requirement: No automatic Workmux execution or dedicated executor assumptions
The system SHALL NOT invoke Workmux for creation or cleanup, SHALL NOT infer automatic agent launches, and SHALL NOT assume or claim dedicated-executor per-project grants/exact safe.directory provisioning in this change. Unsafe/missing explicit CLI paths are rejected rather than guessed from untrusted global state.

#### Scenario: Workmux is never executed by repository automation
- **WHEN** preview, creation, Dashboard, API, tests, or isolated preview run
- **THEN** no Workmux command is executed and global Workmux configuration remains unchanged

#### Scenario: Explicit canonical CLI paths are required
- **WHEN** project/worktree-root inputs are missing, relative, non-canonical, symlinked, overlapping, broad, unowned, or unsafe
- **THEN** the CLI rejects them without guessing alternative roots or modifying Workmux/Git configuration

### Requirement: Deferred dedicated identity does not alter manual workflow
Documentation and UI SHALL describe manual operator creation as outside any dedicated executor boundary and SHALL record that dedicated executor identity/grant/safe.directory automation and native compatibility proof are deferred future work.

#### Scenario: Manual workflow is not misrepresented as executor isolation
- **WHEN** documentation/UI describe the manual CLI
- **THEN** they state it runs as the workspace owner without service accounts/ACLs/chown/wildcard safe.directory and do not claim dedicated identity isolation or native verification passed

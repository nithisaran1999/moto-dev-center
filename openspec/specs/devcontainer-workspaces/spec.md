# devcontainer-workspaces Specification

## Purpose

Defines the persistent project DevContainer workspace model: one container per project supporting main and linked Git worktrees at preserved absolute paths, with validated permissions, SSH forwarding, shared Pi configuration, workspace-scoped sessions, project skills, and host-isolation boundaries.

## Requirements

### Requirement: Persistent per-project container
The project SHALL run in one persistent container named `dev-moto-dev-center` whose shutdown behavior leaves it available between workspace sessions. Linked-worktree sessions SHALL reuse this container instead of creating per-workspace containers.

#### Scenario: Linked workspaces reuse the project container
- **WHEN** a developer opens a second Workmux workspace while the main project container is running
- **THEN** the new workspace runs commands in `dev-moto-dev-center` rather than starting another project container

#### Scenario: Container remains available between sessions
- **WHEN** a tmux pane or editor session attached to the container exits
- **THEN** the persistent `dev-moto-dev-center` container is not torn down automatically

### Requirement: Main repository path preservation
The main repository SHALL be bind-mounted so that its absolute host path resolves to the identical absolute path inside the container.

#### Scenario: Main repository paths match
- **WHEN** a process runs inside the container in the main repository workspace
- **THEN** its working directory and Git top-level path equal the host repository absolute path

### Requirement: Sibling worktree root access
A dedicated sibling worktree root on the host SHALL be mounted into the container at the identical absolute path and SHALL be readable and writable by the container user.

#### Scenario: Linked worktree is visible inside the container
- **WHEN** a Git worktree exists under the host sibling worktree root
- **THEN** the same absolute worktree path exists inside the container and file reads and writes succeed with the container user's permissions

### Requirement: Git worktree metadata resolution
Git SHALL resolve worktree and common repository metadata correctly from the main repository and from every linked worktree under the sibling root, without rewriting worktree metadata.

#### Scenario: Git operations succeed in the main repository
- **WHEN** Git commands run inside the container from the main repository
- **THEN** `git rev-parse --git-dir`, `git rev-parse --git-common-dir`, and `git status` succeed against the expected repository

#### Scenario: Git operations succeed in a linked worktree
- **WHEN** Git commands run inside the container from a linked worktree under the sibling root
- **THEN** Git resolves the common repository metadata and `git status` succeeds without requiring path remapping or metadata edits

### Requirement: SSH agent forwarding preserved
The container SHALL preserve usable host SSH agent forwarding for container and Workmux-launched processes without copying or mounting private SSH keys.

#### Scenario: Forwarded agent is usable
- **WHEN** the host SSH agent is running and forwarding is configured for the container
- **THEN** a process inside the container can query the forwarded agent identities and use them for Git SSH operations

#### Scenario: No private keys are mounted
- **WHEN** the DevContainer configuration and runtime mounts are reviewed
- **THEN** no host private SSH key directory or private key file is mounted into the container

### Requirement: Shared Pi configuration integration
The host shared Pi configuration at `/srv/pi` SHALL be mounted into the container at `/srv/pi` read-only. Pi and setup tooling MUST consume existing shared configuration and credentials without writing to, replacing, or modifying the host shared source.

#### Scenario: Pi reads shared configuration
- **WHEN** Pi starts in a project workspace with the shared mount present
- **THEN** its configured settings, credentials, and shared resources are available from `/srv/pi`

#### Scenario: Shared source remains unchanged
- **WHEN** Pi starts, runs, or initializes its local profile in a workspace
- **THEN** files and credentials under `/srv/pi` remain unmodified

### Requirement: Workspace-scoped Pi sessions
Pi session data SHALL be stored outside `/srv/pi` in a container-local location partitioned by canonical absolute workspace path so the main repository and each linked worktree have distinguishable session storage.

#### Scenario: Separate worktrees use separate session storage
- **WHEN** Pi runs in two different worktree paths inside the same container
- **THEN** each workspace resolves to a distinct session directory and session storage is not shared between them

#### Scenario: Session data stays out of shared configuration
- **WHEN** Pi saves a session from any workspace
- **THEN** the session file is stored in that workspace's session directory and not under `/srv/pi` or inside tracked repository files

### Requirement: Project OpenSpec skills remain available
Project-local OpenSpec skills and Pi prompt templates in `.agents/skills/` and `.pi/prompts/` SHALL remain discoverable from each main or linked worktree and MUST NOT be hidden or overwritten by shared Pi configuration.

#### Scenario: Project OpenSpec skills are discoverable in a linked worktree
- **WHEN** OpenSpec or Pi runs in a linked worktree
- **THEN** the project OpenSpec skills and prompt templates from that worktree are available alongside shared Pi configuration

### Requirement: Mount and permission validation
Workspace verification SHALL validate required paths, absolute path parity, read and write permissions, Git metadata, and required SSH agent forwarding before workspace use. Failures SHALL be clear, exit non-zero, and not mutate mounts or files.

#### Scenario: Valid workspace passes validation
- **WHEN** the main repository, sibling worktree root, shared Pi mount, and container permissions are correctly configured
- **THEN** workspace verification succeeds and reports the validated paths and capabilities

#### Scenario: Missing or invalid mount fails clearly
- **WHEN** a required path is absent, not mounted at the expected absolute path, unreadable, or unwritable by the container user
- **THEN** verification exits non-zero with an actionable error and does not attempt automatic ownership or mount repair

### Requirement: Existing toolchain preserved
The existing container toolchain and development behavior SHALL remain available, including Rust with rustfmt and clippy, Bun and Node, Just, Git, OpenSpec, Pi, SQLite, and the existing `just doctor`, `just check`, and `just build` workflows.

#### Scenario: Existing toolchain checks still pass
- **WHEN** the updated DevContainer is used to run `just doctor`, `just check`, and `just build`
- **THEN** all three commands continue to succeed

### Requirement: Container isolation boundaries
The container MUST NOT mount the host Docker socket or the host tmux socket and MUST NOT require Docker access inside the container.

#### Scenario: Forbidden sockets are absent
- **WHEN** the DevContainer configuration and runtime mounts inside the container are inspected
- **THEN** neither the Docker socket nor a host tmux socket is mounted or exposed

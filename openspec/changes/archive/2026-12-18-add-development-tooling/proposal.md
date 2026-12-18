# Proposal

## Why

The bootstrap established a working Rust/SvelteKit stack and DevContainer, but it does not yet connect that stack to the host-based Workmux, tmux, Git Worktree, and shared Pi workflow. Developers need to open multiple isolated agent workspaces on the Arch host while running the project toolchain and Pi inside one persistent container, without corrupting Git metadata, shared Pi configuration, credentials, or existing project workflows.

## What Changes

- Extend the persistent `dev-moto-dev-center` DevContainer to expose the main repository and a dedicated sibling worktree root at identical host/container absolute paths, preserve Git worktree metadata resolution and SSH agent forwarding, integrate shared Pi configuration from `/srv/pi` read-only, separate Pi sessions by workspace, keep project-local OpenSpec skills available, and validate mounts and permissions before use.
- Preserve the existing container toolchain and forbid mounting the Docker socket or host tmux socket into the container.
- Add a project-level `.workmux.yaml` that defaults new workspaces to `main`, launches Pi inside `dev-moto-dev-center` at the correct worktree working directory, supports concurrent workspaces in the same container, documents agent status-tracking compatibility, and pairs with a safe frozen dependency initialization step.
- Add Just recipes for workspace verification, Git worktree validation, OpenSpec listing and strict validation, frozen dependency installation, and development-stack smoke testing while preserving every existing recipe and behavior.
- Update `README.md`, `AGENTS.md`, and `docs/architecture.md` with host/container responsibilities, workspace creation and Pi task assignment, review/testing, manual branch push and GitHub pull request workflow, safe worktree cleanup, concurrent development-server port limits, recovery from incorrect mounts or permissions, and explicit host prerequisites.
- Keep credentials, sessions, tokens, private configuration, and runtime data untracked; never modify global Workmux configuration automatically, install development tools on the host, execute destructive Git commands, or perform automatic commits, pushes, merges, archives, or deployments.

## Capabilities

### New Capabilities

- `devcontainer-workspaces`: Persistent per-project DevContainer behavior for identical host/container paths, sibling worktree access, Git worktree metadata, SSH agent forwarding, shared Pi configuration, workspace-scoped sessions, project OpenSpec skills, mount/permission validation, and container isolation boundaries.
- `workmux-agent-workspaces`: Project-level Workmux configuration and host-side orchestration for creating worktrees from `main`, launching Pi in the persistent container at the correct workspace path, running concurrent agent workspaces, investigating/documented status tracking, safe dependency initialization, and explicit host prerequisites.
- `development-tooling-workflow`: Just command interface and operational documentation for workspace and worktree verification, OpenSpec listing/validation, frozen dependency installation, development smoke testing, host/container responsibilities, manual review/push/PR flow, safe cleanup, port limitations, recovery procedures, and security/secret hygiene.

### Modified Capabilities

- None. No archived main capability exists yet; this change preserves the bootstrap recipes and behavior while adding new tooling capabilities.

## Impact

- Affects `.devcontainer/` configuration, a new project-level `.workmux.yaml`, `justfile`, and any small repository-local helper scripts required for workspace validation, Pi launch/session handling, or smoke testing.
- Updates `README.md`, `AGENTS.md`, and `docs/architecture.md`; does not change the Rust API, frontend SPA, or existing OpenSpec contracts.
- Requires existing host prerequisites on Arch Linux: Workmux, tmux, Git, Docker/DevContainer orchestration, SSH agent, a readable host `/srv/pi` shared Pi configuration path, a dedicated sibling worktree root, and the persistent `dev-moto-dev-center` container. These are documented prerequisites and are not installed or modified automatically.
- Adds no new runtime service, database, Docker socket mount, tmux socket mount, or global Workmux configuration change. No commit, push, merge, archive, or deployment is performed automatically.

# Design

## Context

See `proposal.md` for motivation and the three new capability specs for behavioral requirements.

The current repository has a working bootstrap toolchain inside a DevContainer: Rust with rustfmt/clippy, Bun/Node, Just, Git, OpenSpec, Pi, and SQLite. `.devcontainer/devcontainer.json` already uses `remoteUser: vscode`, `updateRemoteUserUID: true`, `shutdownAction: none`, a `dev-${localWorkspaceFolderBasename}` container name, a bind mount from `${localWorkspaceFolder}` to the same absolute path, and `postCreateCommand: just doctor`. Ports 3000 and 5173 are forwarded.

The host is Arch Linux and already owns Workmux, tmux, Git, Docker/DevContainer orchestration, and the SSH agent. The current running container does not contain Workmux, tmux, or Docker, and it has no `/srv/pi` mount yet. VS Code currently injects `SSH_AUTH_SOCK` into terminal processes rather than into the container's permanent process environment, which is insufficient for host `docker exec` panes. Pi supports `PI_CODING_AGENT_DIR` and `PI_CODING_AGENT_SESSION_DIR`/`--session-dir`, stores sessions by working directory by default, and reads project `.agents/skills` and `.pi/prompts` after project trust. The host configuration and installed Workmux schema are unverified prerequisites and must not be guessed.

## Goals / Non-Goals

**Goals:**

- Reuse one persistent `dev-moto-dev-center` container for the main repository and every linked worktree, preserving exact absolute host/container paths.
- Make linked-worktree Git metadata and SSH-based Git operations work inside the container without rewriting repository metadata or copying private keys.
- Integrate read-only shared Pi configuration at `/srv/pi` while keeping sessions workspace-local and outside shared configuration and Git.
- Provide project-level Workmux orchestration, safe frozen dependency initialization, verification recipes, a development smoke test, and complete operational documentation.
- Fail clearly when host prerequisites or mounts are wrong; never auto-repair, install host tools, edit global Workmux configuration, or perform destructive Git/history actions.

**Non-Goals:**

- Creating per-worktree containers, Docker-in-Docker, or mounting the host Docker or tmux socket.
- Installing or upgrading Workmux, tmux, Docker, SSH tooling, or other development tools on the host.
- Automatic port allocation or running multiple `just dev` stacks in the shared container network namespace.
- Automatic worktree creation/removal, branch deletion, commits, pushes, merges, archives, or deployments by repository automation.
- Integrating the current control-plane API/dashboard with host collectors or container management; this change is developer tooling and documentation only.

## Decisions

### 1. One persistent container, host-driven orchestration

Keep one persistent project container and make its name deterministic as `dev-moto-dev-center` (`--name=dev-moto-dev-center`) so the project Workmux configuration can target it without guessing the checkout basename. Keep `shutdownAction: none`, the existing remote user, UID update behavior, init process, and `postCreateCommand: just doctor`.

Workmux, tmux, worktree creation, Docker control, and SSH agent ownership remain on the host. A Workmux pane invokes `docker exec` into the already running `dev-moto-dev-center` container with the worktree's absolute path as `-w` working directory. The workspace path is identical on host and container, so the pane can use the host workspace path directly. If the container is not running or the path is not mounted, the launch command fails with a prerequisite error; it does not start another container.

Alternative considered: use `devcontainer exec` or a Workmux container per workspace. `devcontainer exec` adds another host-side tool assumption and may behave differently from the persistent VS Code-managed container; per-workspace containers violate the single persistent container requirement and would duplicate toolchains and state.

### 2. Same-path mounts and least-privilege sibling access

Keep the main repository's existing same-path bind mount (`${localWorkspaceFolder}` to `${localWorkspaceFolder}`). Add a dedicated sibling worktree root next to the repository, named `moto-dev-center-worktrees`, and mount `${localWorkspaceFolder}/../moto-dev-center-worktrees` to the same absolute path. Configure Workmux's project worktree directory to use this root using keys supported by the installed host Workmux version.

The host must create the sibling root and `/srv/pi` as owned, accessible paths before the container is created; missing bind sources fail container creation rather than being auto-created or silently replaced. Do not mount the entire parent projects directory because that exposes unrelated repositories.

Git worktrees rely on absolute paths in `.git` files and `gitdir` metadata. Because both the main repository and sibling root keep the same absolute paths in host and container, and because the container user maps to the host UID via the existing DevContainer setting, Git resolves common metadata without rewriting pointers. Validation checks `git rev-parse --git-dir`, `git rev-parse --git-common-dir`, `git status`, and `git worktree list --porcelain` from main and linked workspaces. Ownership mismatches are reported for host-side correction and container restart/recreation, never chowned automatically inside the container.

Alternative considered: mount `${localWorkspaceFolder}/..` or place worktrees inside the repository. Parent mounting is broader than needed; in-repo worktrees pollute repository discovery, tooling scans, and accidental Git operations.

### 3. Durable SSH agent forwarding without private keys

Do not copy or mount `~/.ssh` or private keys. To make forwarding available to both VS Code and host `docker exec` panes, bind-mount the host agent socket from `${localEnv:SSH_AUTH_SOCK}` to a fixed container path (for example `/tmp/ssh-auth.sock`) and set container environment `SSH_AUTH_SOCK` to that fixed path. `docker exec` inherits the container environment, so Workmux-launched Pi and Git commands can use the forwarded agent.

The host SSH agent is an explicit prerequisite and must be running before container creation. If the agent starts later, recovery documentation instructs restarting/recreating the container rather than mounting key material. The forwarded socket mount is not marked read-only because agent communication is bidirectional. Validation checks that `SSH_AUTH_SOCK` points to an accessible socket and can list identities without modifying agent state.

Alternative considered: rely only on VS Code's per-terminal socket injection. It works for VS Code terminals but does not guarantee `SSH_AUTH_SOCK` exists in container-level environment inherited by `docker exec`, so it does not satisfy Workmux-launched panes.

### 4. Read-only shared Pi config and container-local workspace sessions

Mount host `/srv/pi` to `/srv/pi` read-only. Treat it as the host-owned shared Pi configuration source; repository tooling never writes to it. During container initialization, materialize a container-local writable Pi agent profile from `/srv/pi` without touching the source, preserving file modes, and point Pi at that profile with `PI_CODING_AGENT_DIR` (or the equivalent flag). The local profile lives under the container user's home, outside the repository and outside `/srv/pi`. If local Pi configuration already exists, initialization must not overwrite host shared files or tracked files; container recreation refreshes from the shared source.

A small tracked Pi workspace launcher resolves the canonical absolute working directory, derives a deterministic workspace key from that path, and supplies a container-local session directory such as `$HOME/.pi/workspaces/<workspace-key>/sessions` via `PI_CODING_AGENT_SESSION_DIR` or `--session-dir`. This keeps main and every linked worktree distinguishable even when branch names collide, and keeps sessions out of `/srv/pi` and the Git working tree. The launcher does not disable project skill discovery, so `.agents/skills/` and `.pi/prompts/` in each worktree remain available; shared configuration must not overwrite project-local `.pi` assets.

Alternative considered: point `PI_CODING_AGENT_DIR` directly at read-only `/srv/pi` and only override sessions. Pi may need writable state such as trust decisions, model catalog state, or local settings, and a read-only agent directory can cause runtime errors. A writable container-local profile derived without mutating the shared source is safer. Mounting `/srv/pi` read-write was rejected because Pi operations could overwrite shared configuration or credentials.

### 5. Project-level Workmux integration and honest status reporting

Add only a tracked `.workmux.yaml` at repository root. Configure `main` as the default base branch, the sibling worktree root as the worktree location, and a workspace launch command that runs the Pi workspace launcher inside `dev-moto-dev-center` with the current worktree path. Repositories scripts never invoke commands that edit global Workmux configuration.

Before finalizing the file, inspect the installed host Workmux version's supported project schema and document the prerequisite. If the installed version cannot express a required setting (for example a project-level worktree root or container launch command), report the incompatibility and document the minimal host prerequisite instead of editing global configuration or guessing keys.

Investigate Workmux agent status tracking against the installed host Workmux version and Pi's available status mechanism. Pi exposes program status (OSC 7501) and can be told to report it, but tmux does not forward it by default and Workmux may use a different detection mechanism or hook. Documentation records the tested versions, whether status tracking works directly, needs optional non-global configuration, or is unsupported. Unsupported or unverified status is never presented as live status.

Concurrent workspaces are just multiple tmux panes/windows executing into the same container at different same-path worktree directories. No shared mutable session or checkout state is introduced; the only expected contention is host shared resources such as ports and CPU.

### 6. Safe dependency initialization, verification recipes, and smoke testing

Keep every existing Just recipe and behavior unchanged. Add focused recipes backed by small tracked shell helpers only where validation or launch logic would otherwise be duplicated:

- `workspace-verify`: checks workspace/Git paths, sibling root visibility and permissions, `/srv/pi` readability without writing, `SSH_AUTH_SOCK` socket/agent accessibility, and expected path parity evidence available inside the container. It uses non-mutating checks and reports actionable failures.
- `worktree-check`: checks whether the current directory is a valid main or linked worktree using `git rev-parse --git-dir`, `git rev-parse --git-common-dir`, and `git worktree list --porcelain`; it never creates, prunes, moves, or removes worktrees or refs.
- `openspec-list` and `openspec-validate`: wrap `openspec list`/`openspec list --specs` and strict validation for a named change or all active changes (`openspec validate --changes --strict`), preserving project skill tracking.
- `setup-frozen`: runs `cargo fetch --locked` and, in `web/`, `bun install --frozen-lockfile` inside the current worktree. It does not modify lockfiles or host packages and is the documented dependency initialization step for new workspaces.
- `smoke-dev`: launches the development stack, waits for `GET /api/health` to return HTTP 200 with `status: "ok"`, verifies the frontend responds, and always terminates the child process group with a timeout/trap. It checks that configured ports are available or fails clearly, reflecting the shared-container port limitation rather than silently stealing ports.

Workmux creation does not automatically run dependency installation; the documented workspace procedure tells the developer to run `just setup-frozen` in the new workspace once, which avoids unexpected network work during workspace creation and keeps initialization explicit and auditable.

### 7. Documentation as the operational contract

Update the three existing documents rather than introducing a parallel runbook:

- `README.md`: host prerequisites (including unverified configuration), host versus container responsibilities, workspace creation with Workmux, assigning a task to Pi, reviewing/testing, manual push and GitHub pull-request flow, concurrent port limitations, cleanup, recovery summary, and new Just commands.
- `AGENTS.md`: safety boundaries, host/container separation, prohibition on global Workmux edits/host installs/forbidden socket mounts/destructive Git/automatic history or deploy actions, shared Pi config and session hygiene, and pre-work validation commands.
- `docs/architecture.md`: container/mount topology, identical absolute paths, Git worktree metadata, SSH forwarding, Pi config/session flow, Workmux/tmux launch path, validation boundaries, port model, and recovery details.

The Workmux smoke-test procedure is documented as a manual host action: launch a temporary workspace from project config, verify container name, exact worktree cwd, project OpenSpec skill availability, and workspace-specific session path, then leave cleanup to explicit non-destructive user steps. Documentation explicitly states that push and PR creation are manual after review and tests.

### 8. Security and failure behavior

DevContainer mounts include only the main repository, dedicated sibling worktree root, shared Pi configuration, and SSH agent socket. The Docker socket and host tmux socket are never mounted. Host tools are prerequisites, not installation targets. Repository automation performs no global Workmux edits, destructive Git operations, automatic worktree removal, or automatic commit/push/merge/archive/deploy. Verification and launch helpers fail closed with diagnostic messages and never auto-repair permissions or mounts.

## Risks / Trade-offs

- **Host-specific paths and missing sources** → Document `/srv/pi`, sibling worktree root, and host prerequisites explicitly; bind failures and validation errors are clear; recovery docs cover creating/fixing host paths and recreating the container.
- **Read-only shared Pi profile can become stale or duplicate credentials in the container** → Treat `/srv/pi` as read-only source, materialize only a container-local writable profile outside Git with preserved private file modes, never write back, and document recreation/refresh when host shared configuration changes.
- **SSH socket bind depends on agent timing and socket support** → Require a running host agent before container creation, validate the socket and agent inside the container, and document restarting/recreating the container if the agent was unavailable or restarted.
- **Workmux schema and status behavior vary by installed version** → Investigate and document the installed host version before finalizing `.workmux.yaml`; fail explicitly for unsupported keys/capabilities and document status as unsupported unless verified.
- **Shared container network causes port collisions** → Document that API/frontend defaults collide across workspaces; smoke recipe checks port availability or fails clearly; users manually stop one stack or override documented port settings.
- **UID/ownership mismatch on host mounts** → Preserve `remoteUser`, `updateRemoteUserUID`, and host-user ownership; validation detects failures and recovery instructs host-side ownership correction plus container restart rather than root writes in the container.
- **Smoke-test process cleanup can orphan servers** → Launch children in a process group, wait with bounded readiness checks, and trap termination on success, failure, and interruption; verify no listeners remain.
- **Feature-branch smoke test before merge** → Workmux defaults to `main`; verify the host schema/status investigation first and run the smoke procedure using the documented one-off base override or after the change is available on `main`, without changing global config or automating branch/worktree deletion.

## Migration Plan

1. Verify host prerequisites and record the installed Workmux version/schema and compatibility findings; create missing host paths (`/srv/pi`, sibling worktree root) only as documented manual host prerequisites.
2. Update `.devcontainer/devcontainer.json`, add tracked helper scripts, and add `.workmux.yaml` using only project-level configuration.
3. Add/preserve Just recipes and update `README.md`, `AGENTS.md`, and `docs/architecture.md`.
4. On the host, recreate the persistent `dev-moto-dev-center` container when convenient so new mounts and forwarded environment take effect; existing repositories and worktrees remain in place because host paths are unchanged.
5. Run `just doctor`, `just check`, `just build`, `just workspace-verify`, `just worktree-check`, OpenSpec listing/validation, frozen setup in a new worktree, the development smoke test, and the manual Workmux smoke-test procedure. No Git history operation or deployment is part of migration.
6. Rollback: revert the changed configuration/scripts/docs, recreate the container to drop the added mounts, and leave host paths and shared Pi configuration as they were; no repository data migration is involved.

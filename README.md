# Moto Dev Center

Private, self-hosted Developer Control Plane for managing projects, Git worktrees, Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources.

This repository provides a Rust/Axum API, a read-only host collector over a Unix domain socket, a SvelteKit static SPA dashboard shell, a repeatable Just-based development workflow, and a persistent DevContainer wired for host-side Workmux and Git worktrees. The collector gathers basic host information (hostname, OS, uptime, timestamp, and host/container provenance) and read-only Git project discovery from explicitly configured roots. Workmux, Docker, Pi monitoring, and other control-plane integrations are not implemented yet.

## Tech stack

- Rust + Axum + Tokio, Cargo workspace
- Serde, tracing
- SQLx + SQLite is the designated future persistence stack (not wired up in bootstrap)
- SvelteKit + Svelte 5 + TypeScript, Bun
- Tailwind CSS + shadcn-svelte + Lucide icons
- Just, OpenSpec, Workmux, tmux, Git, Pi Agent, GitHub

## Host and container responsibilities

The project runs inside one persistent DevContainer named `dev-moto-dev-center` on an Arch Linux host. Workmux, tmux, Git worktree orchestration, Docker/DevContainer orchestration, the SSH agent, and the shared Pi configuration source live on the **host**. Rust, Bun, Node, Just, OpenSpec, Pi, and SQLite live in the **container**.

- **Host responsibilities**: create and manage Git worktrees with Workmux, open tmux windows/panes, launch the project container through Docker/DevContainer orchestration, forward the SSH agent, provide `/srv/pi` and the sibling worktree root, and (as an explicit manual production prerequisite) run the native host collector when desired.
- **Container responsibilities**: run the Rust and frontend toolchains, `just`, `openspec`, and `pi`; access the main repository and linked worktrees at identical absolute paths; read shared Pi configuration read-only; keep Pi sessions workspace-local. Running the collector inside the container produces container-labeled test data, not actual host data.
- **Persistent workspace**: the main repository is mounted at `/home/moto/projects/moto-dev-center`, which resolves to the same absolute path inside the container. A dedicated sibling worktree root at `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees` in `.workmux.yaml`) is mounted at that same absolute path, so linked worktrees such as `/home/moto/projects/moto-dev-center-worktrees/<workspace>` are visible inside the same container.
- **SSH agent forwarding**: the host agent socket from `${localEnv:SSH_AUTH_SOCK}` is bind-mounted into the container at `/tmp/ssh-auth.sock`, and `containerEnv` sets `SSH_AUTH_SOCK=/tmp/ssh-auth.sock` so both VS Code and host `docker exec` panes inherit forwarding. Private keys and `~/.ssh` are not mounted.
- **Pi integration**: `/srv/pi` is mounted read-only. A container-local writable Pi profile is initialized from it without modifying the shared source, and each canonical workspace path gets its own session directory under `$HOME/.pi/workspaces/`.
- **Isolation**: the container does not mount the Docker socket or the host tmux socket and does not require Docker access inside the container.

### Host prerequisites (explicit; verified versions recorded)

Repository automation does **not** install development tools on the host and does **not** modify global Workmux configuration. Treat the host configuration as an explicit prerequisite; repository automation cannot verify host state from inside the container.

Verified for this change: Workmux 0.1.286, tmux 3.8a, Docker 29.10.2, and Pi 1.10.0. Main and linked worktree verification, SSH forwarding and identities, missing-container/missing-worktree failure handling, frozen dependency installation, separate workspace-scoped Pi session directories, and absence of Docker or host tmux socket mounts all passed. Workmux recognizes the workspace from the project config, but live agent status tracking is not yet working.

Required host state on Arch Linux:

- Workmux 0.1.286, tmux 3.8a, Git, Docker 29.10.2 / DevContainer orchestration, and a running host SSH agent are installed and working. Pi 1.10.0 runs inside the container.
- The repository is checked out at `/home/moto/projects/moto-dev-center` and mounted at the same absolute path in the container.
- The sibling worktree root exists at `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees`) and is owned/accessible by the host user. It is mounted at `/home/moto/projects/moto-dev-center-worktrees` in the container, and Workmux creates linked worktrees such as `/home/moto/projects/moto-dev-center-worktrees/<workspace>`.
- The host SSH agent is running and `SSH_AUTH_SOCK` is set before container creation. The socket `${SSH_AUTH_SOCK}` is bind-mounted to `/tmp/ssh-auth.sock`, `SSH_AUTH_SOCK=/tmp/ssh-auth.sock` is set in the container environment, and `ssh-add -L` works inside the container.
- `/srv/pi` exists on the host with readable shared Pi configuration and credentials; it is mounted read-only at `/srv/pi`.
- The persistent container is named `dev-moto-dev-center`.
- Workmux 0.1.286 supports the project-level schema used by `.workmux.yaml` (`main_branch`, `base_branch`, `worktree_dir`, `agent`, `panes`) and recognizes the workspace. Verify the installed host version before relying on other capabilities; live agent status tracking is not yet working (see below).

Useful read-only host checks:

```bash
command -v workmux tmux git docker
workmux --version
tmux -V
docker --version
test -r /srv/pi && echo "/srv/pi readable"
test -d /home/moto/projects/moto-dev-center-worktrees && echo "sibling worktree root present"
test -S "${SSH_AUTH_SOCK:-}" && echo "SSH agent socket present"
ssh-add -L >/dev/null && echo "SSH agent identities available"
docker inspect -f '{{.State.Running}}' dev-moto-dev-center
```

If any prerequisite is missing or unverified, stop and correct it on the host before using the workflow. Do not install host tools or edit global Workmux configuration from repository automation.

## Prerequisites and environment check

Inside the DevContainer, the required toolchain is Rust (with rustfmt and clippy), Bun, Node/npm, Just, Git, pi, OpenSpec, and SQLite. Check it with:

```bash
just doctor
```

`just workspace-verify` additionally checks workspace paths, permissions, `/srv/pi`, Git metadata, project skills, and SSH forwarding. It fails clearly when host mounts are missing or incorrect and does not attempt automatic repair.

## Quick start

```bash
just setup       # fetch Cargo dependencies and install frontend dependencies
just setup-frozen # install from lockfiles without rewriting them (recommended for new worktrees)
just doctor      # verify required tools
just dev         # start API and web together
```

Local URLs while `just dev` is running:

- Dashboard: <http://localhost:5173>
- API health: <http://localhost:3000/api/health>
- API version: <http://localhost:3000/api/version>
- Collector status: <http://localhost:3000/api/collector/status>
- Projects API: <http://localhost:3000/api/projects>

The web dev server proxies `/api` to `http://127.0.0.1:3000`, so the browser can use same-origin requests during development. The dashboard displays a live backend connection indicator driven by `/api/health`.

## Commands

| Command | Purpose |
| --- | --- |
| `just setup` | Fetch Cargo dependencies and install frontend dependencies with Bun |
| `just setup-frozen` | Install dependencies from lockfiles with `cargo fetch --locked` and `bun install --frozen-lockfile`; safe for new worktrees |
| `just doctor` | Report workspace/branch and verify required tool versions |
| `just workspace-verify` | Non-mutating check of container paths, sibling root, `/srv/pi`, permissions, Git metadata, project skills, SSH forwarding, and forbidden Docker sockets |
| `just worktree-check` | Non-destructive validation of main or linked-worktree Git metadata and worktree listing |
| `just openspec-list` | List active OpenSpec changes and available specs |
| `just openspec-validate [change]` | Strictly validate a named change, or all active changes when omitted |
| `just dev` | Run the API and web dev server together, stopping both on Ctrl-C |
| `just dev-api` | Run only the Rust API (`crates/api`) |
| `just collector` | Run the read-only `moto-collector` process (inside the DevContainer this reports container test data) |
| `just test-collector` | Run collector protocol tests and API collector integration tests |
| `just dev-web` | Run only the SvelteKit web server (`web/`) |
| `just smoke-dev` | Start the development stack, verify API health and frontend reachability, and stop all started processes |
| `just fmt` | Format Rust and frontend code |
| `just lint` | Run clippy, Prettier check, ESLint, and svelte-check |
| `just test` | Run backend tests and frontend checks |
| `just check` | Non-mutating quality gate: format check, lint, and tests |
| `just build` | Build the Rust release binary and static frontend SPA |
| `just clean` | Remove generated Rust and frontend build artifacts |

## Workmux workspace workflow

The tracked `.workmux.yaml` uses `main` as the default base branch, creates worktrees under `/home/moto/projects/moto-dev-center-worktrees` (`worktree_dir: "../moto-dev-center-worktrees"`), and launches Pi inside `dev-moto-dev-center` at the exact worktree path through `scripts/container-pi` and `scripts/pi-workspace.sh`.

1. **Create a workspace (on the host):**

   ```bash
   workmux add feature/my-task
   ```

   Workmux creates a linked worktree at `/home/moto/projects/moto-dev-center-worktrees/<name>` and opens its tmux window. To start from `main`, omit a base override. While validating an unmerged change, use a one-off override instead of changing the default: `workmux add wm-smoke --base <branch>`.

2. **Initialize dependencies inside the workspace:**

   ```bash
   just setup-frozen
   ```

   This runs inside the linked worktree and container, uses the lockfiles without rewriting them, and does not install host packages.

3. **Assign a task to Pi Agent:**

   ```bash
   workmux add feature/my-task -p "Implement the requested change and run the checks"
   ```

   Workmux injects the prompt into the pane's `<agent>` command; the launcher enters `dev-moto-dev-center` with the worktree as Pi's working directory. You can also start Pi and type the task interactively. Pi uses the container-local profile derived from `/srv/pi` and a workspace-specific session directory.

4. **Review and test changes in the workspace:**

   ```bash
   just worktree-check
   just check
   just build
   just smoke-dev
   ```

   Inspect the diff and run the relevant checks before asking for commit or push approval.

5. **Push manually and open a GitHub pull request:**

   After review and explicit approval, commit and push from the workspace using the forwarded SSH agent:

   ```bash
   git status
   git add <files>
   git commit -m "<message>"
   git push -u origin <branch>
   ```

   Open the pull request through the GitHub web UI, or use a host `gh` installation only if it already exists. Do not install host tools automatically. **Commits, pushes, merges, archives, and deployments are manual actions and are never performed automatically.**

## Concurrent workspaces and port limitations

All workspaces share the single `dev-moto-dev-center` container and its network namespace. The default API port (`3000`) and frontend port (`5173`) therefore collide if two workspaces run development servers at the same time. Run one `just dev` stack at a time, or choose manual overrides, for example:

```bash
MOTO_DEV_CENTER_PORT=3001 \
MOTO_API_PROXY_TARGET=http://127.0.0.1:3001 \
MOTO_DEV_CENTER_WEB_PORT=5174 \
just dev
```

`just smoke-dev` checks that its configured ports are available and fails clearly instead of stealing a port from another workspace. Custom ports may also need corresponding host port forwarding for browser access.

## Safe worktree cleanup

Before removing a workspace, stop its Pi/tmux session and verify it is clean:

```bash
git status --porcelain
```

Only proceed when the output is empty. Prefer a non-destructive removal that keeps the branch for explicit review:

```bash
# From the main repository or host, keeping the branch:
workmux remove --keep-branch <name>
# Or directly, without --force:
git worktree remove /path/to/moto-dev-center-worktrees/<name>
```

Do not use `--force`, `git worktree remove --force`, `git reset --hard`, or `git clean -fdx`. Delete a branch only as an explicit manual decision after merge/review, for example `git branch -d <branch>` when it is fully merged. Repository automation never deletes branches or removes worktrees.

## Agent status tracking compatibility

Verified on this host with installed Workmux 0.1.286 and Pi 1.10.0: Workmux recognizes the project workspace from `.workmux.yaml`, but live agent status tracking is **not yet working**.

- Workmux's Pi status tracking requires a Pi extension in the agent directory that invokes `workmux register-agent` and `workmux set-window-status` from inside the Pi process. Workmux is a host tool; it is not installed in the container, and the host tmux socket is intentionally not exposed to the container.
- Pi's program-status/OSC 7501 reporting is not forwarded by tmux by default.
- No optional non-global Workmux or Pi configuration has been verified to bridge status reporting without exposing the host tmux socket or installing Workmux in the container.
- Therefore live Workmux agent status tracking remains **unsupported/not working in this containerized architecture as currently configured**. Project automation and documentation do not present unverified status as live.

## Workmux smoke-test procedure (manual host action)

Run this on the host after confirming the host prerequisites and that `dev-moto-dev-center` is running with current mounts. Do not run cleanup automatically.

1. From the main repository on the host, create a temporary workspace. Use the change branch as a one-off base if it is not yet on `main`:
   ```bash
   workmux add wm-smoke --base feat/development-tooling
   ```
   (After the change is on `main`, omit `--base`.)
2. Confirm the window runs in `dev-moto-dev-center` and Pi's working directory is the linked worktree path under `/home/moto/projects/moto-dev-center-worktrees/` (for example `/home/moto/projects/moto-dev-center-worktrees/wm-smoke`), not the main repository. Inside Pi, verify:
   ```text
   !pwd
   !git rev-parse --show-toplevel
   !just worktree-check
   !test -d .agents/skills/openspec && echo "project skills available"
   !printf '%s\n' "$PI_CODING_AGENT_SESSION_DIR"
   ```
   Confirm the session path is outside `/srv/pi` and the repository, and differs from the main workspace's session path.
3. Leave cleanup to explicit manual steps: stop Pi/tmux, confirm a clean worktree, then use the safe cleanup commands above with `--keep-branch` and delete the branch only by explicit decision. The procedure never commits, pushes, merges, removes worktrees, or deletes branches automatically.

## Host collector

The collector is a separate Rust executable (`moto-collector`) built from `crates/collector`. It reads fixed local system files for hostname, OS name/version, and uptime plus read-only Git project metadata from configured roots, then serves versioned JSON over a Unix domain socket. The API polls it into in-memory caches and exposes `GET /api/collector/status` and `GET /api/projects`; the API starts and serves all endpoints even when the collector is absent or disconnected.

Run the collector in a separate terminal while developing:

```bash
just collector
# then in another terminal:
just dev-api
curl http://127.0.0.1:3000/api/collector/status
```

Protocol and safety summary:

- Unix domain socket default `/tmp/moto-dev-center-collector.sock` (override with `MOTO_COLLECTOR_SOCKET` for both processes); socket permissions are user-only (`0600`). This is a **development/single-user limitation**: the API and collector currently run as the same user, and `0600` prevents a separately deployed API service user from connecting. Do not weaken it to world access; the required restricted group-based access for separate service users is deferred to a future secure deployment change (see below).
- Protocol version 1: one newline-delimited JSON request/response per connection, `get_snapshot` and additive `get_projects` methods, request limit 4096 bytes, response limit 65536 bytes (oversized project responses are trimmed with `truncated: true`), per-connection collector I/O timeout (2s default), and API request timeout (`MOTO_COLLECTOR_REQUEST_TIMEOUT_MS`, default 1000ms). `get_snapshot` responses remain compatible with older clients/collectors; an older collector returns `unsupported_method` for `get_projects`, which the API reports as unavailable projects while keeping host status working.
- Status freshness: `unavailable` when no snapshot has been cached, `fresh` when the snapshot age since the last successful refresh is within `MOTO_COLLECTOR_STALE_AFTER_SECS` (default 30s), and `stale` when older. Failed refreshes retain the last snapshot, mark `collector.connected = false`, and record `collector.last_error`.
- The collector does not execute shell commands, invoke external Git/helper programs, use the network, modify repositories or Git index data, run hooks/filters/textconv/fsmonitor/credential helpers, access the Docker or host tmux socket, or monitor Workmux, Docker, or Pi. It introduces no database or additional service.
- Invalid requests, disconnections, and timeouts are handled without crashing the collector or API.

### Project discovery (read-only)

Project discovery is disabled unless explicitly configured with `MOTO_PROJECT_ROOTS` (colon-separated absolute directories, for example `/home/moto/projects`). There is no implicit default root and the whole filesystem is never scanned. Discovery runs with bounded directory depth, visited entries, project count, and total time; symlinks are not followed and resolved repository/Git metadata paths must stay inside configured roots. Truncated results report `truncated: true`.

For each discovered repository the collector reports name, canonical path, branch or detached HEAD, full HEAD commit, bounded working-tree change counts (staged, unstaged, untracked), merge-conflict status, remote provider, sanitized remote URL, and linked worktrees attached to the owning project. Linked worktrees share the repository's common Git directory and are deduplicated so they are never counted as separate projects. Git inspection uses a pure-Rust read-only library with index refresh/writes and external filters/helpers disabled; invalid or inaccessible repositories are skipped without stopping discovery.

Remote providers are classified as `github`, `gitlab`, `other`, or `unknown`. GitHub and `gitlab.com` are recognized automatically; additional self-hosted GitLab hosts are configured with `MOTO_GITLAB_HOSTS` (comma-separated `host` or `host:port`). Remote URLs are sanitized by removing credentials, userinfo, query strings, and fragments, and local/missing remotes expose no URL. Project snapshots never include repository contents, environment files, or credentials.

The Projects dashboard page consumes `GET /api/projects` and renders real API data with distinct loading, empty, unavailable, disconnected, stale, truncated, and host/container provenance states. Linked worktrees are shown under their owning project; there is no demo project data. Container-collected discovery results are clearly labeled as container data and never presented as host data.

### Container test data versus actual host data

Every snapshot includes `environment` provenance: `host` or `container`. The collector marks execution as `container` when standard container markers are present (`/.dockerenv`, `/run/.containerenv`, or container-related cgroup entries), otherwise `host`; the API status response preserves this field. **Data collected inside the DevContainer is container test data and is never presented as actual host data.**

The production collector is intended to run natively on the Arch host. That remains an explicit manual host prerequisite: repository automation does not install host packages, modify host infrastructure, mount the host collector socket, or configure host services. An API running inside the DevContainer cannot reach a host-native collector socket unless host infrastructure explicitly shares that path later. Host prerequisites remain manual; see the recovery and host prerequisite sections above.

### Separate service users (future secure deployment)

A production deployment with **separate API and collector service users** is not implemented by this change. Because the collector currently creates its socket with `0600` permissions, a separate API service user cannot connect to it. A future secure deployment change must replace that single-user assumption with restricted group-based access rather than relaxing the socket to world-accessible permissions:

- Run the collector and API as distinct unprivileged service users and create a dedicated restricted group (for example `moto-dev-center-collector`) containing only the collector service user and the API service user.
- Place the socket in a non-world-accessible runtime directory (for example `/run/moto-dev-center`, mode `0750`, owned by the collector service user and restricted group) instead of shared `/tmp`.
- Make the socket owner the collector service user and group the restricted group with mode `0660`, giving only owner and group read/write access required to connect and exchange protocol messages. Never use world-readable/writable socket permissions.
- Apply restrictive umask and group ownership atomically or via a protected directory/service-manager setup so the socket is never briefly exposed, and manage group membership only through explicit host deployment configuration—not repository automation.

See `docs/architecture.md` for the full requirements. Keep the current `0600` behavior unchanged until that future deployment change is designed and approved.

## Configuration

Backend environment variables:

| Variable | Default | Description |
| --- | --- | --- |
| `MOTO_DEV_CENTER_HOST` | `127.0.0.1` | Host interface or hostname to bind |
| `MOTO_DEV_CENTER_PORT` | `3000` | TCP port to bind (validated as `u16`) |
| `MOTO_COLLECTOR_SOCKET` | `/tmp/moto-dev-center-collector.sock` | Collector Unix domain socket path (API and collector) |
| `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` | `5` | API snapshot refresh interval in seconds (must be positive) |
| `MOTO_COLLECTOR_STALE_AFTER_SECS` | `30` | API snapshot stale threshold in seconds (must be positive) |
| `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` | `1000` | API collector request timeout in milliseconds (must be positive) |
| `MOTO_PROJECT_ROOTS` | unset (discovery disabled) | Collector colon-separated absolute project roots (no implicit default) |
| `MOTO_GITLAB_HOSTS` | unset | Collector comma-separated self-hosted GitLab hosts (`host` or `host:port`) |
| `MOTO_PROJECT_DISCOVERY_MAX_DEPTH` | `4` | Collector maximum traversal depth below each root (positive integer) |
| `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` | `2000` | Collector maximum visited filesystem entries per discovery run (positive integer) |
| `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` | `100` | Collector maximum reported projects (positive integer) |
| `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` | `750` | Collector total discovery time budget in milliseconds (positive integer, below default API timeout) |
| `RUST_LOG` | `moto_dev_center_api=info,tower_http=info` | Log filter for structured tracing output (collector default `moto_dev_center_collector=info,moto_collector=info`) |

Frontend configuration:

| Variable | Default | Description |
| --- | --- | --- |
| `PUBLIC_API_BASE_URL` | empty (same origin) | Optional API base URL, inlined into the static SPA build when set before `just build` |
| `MOTO_API_PROXY_TARGET` | `http://127.0.0.1:3000` | Dev-server `/api` proxy target |
| `MOTO_DEV_CENTER_WEB_PORT` | `5173` | Optional frontend dev-server port for `just dev`, `just dev-web`, and `just smoke-dev` |

> When running the API inside a DevContainer and accessing it directly from the host, set `MOTO_DEV_CENTER_HOST=0.0.0.0` if needed. The default web dev workflow only needs port 5173 because `/api` is proxied inside the container.

## API endpoints

- `GET /api/health` → HTTP 200 with `{"status":"ok","service":"moto-dev-center"}`
- `GET /api/version` → HTTP 200 with `{"name":"moto-dev-center","version":"<version>"}`
- `GET /api/collector/status` → HTTP 200 with `collector` connectivity, `freshness` (`fresh`/`stale`/`unavailable`), `snapshot_age_seconds`, and the cached `snapshot` including `environment` provenance; returns HTTP 200 with `connected: false` and any cached snapshot when disconnected
- `GET /api/projects` → HTTP 200 with `collector` connectivity, `freshness`, `snapshot_age_seconds`, and cached project `snapshot` (environment provenance, projects, linked worktrees, sanitized remotes, `truncated`, collection timestamp); always returns HTTP 200 with `connected: false`, `freshness: unavailable`, and null snapshot fields before any successful project refresh

## Project layout

```text
.devcontainer/ # Persistent project DevContainer definition
scripts/       # Workspace verification, worktree validation, Pi launch/profile, smoke test, host launcher
crates/
  api/         # Axum router, configuration, logging, graceful shutdown, tests
  collector/   # Read-only host collector library and moto-collector executable
  core/        # Shared domain contracts and service metadata
web/           # SvelteKit + Svelte 5 + TypeScript static SPA dashboard
docs/          # Architecture documentation
openspec/      # OpenSpec project configuration, specs, and changes
.agents/       # Project-level OpenSpec skills tracked in Git
.pi/prompts/   # Project-level Pi prompt templates tracked in Git
.workmux.yaml  # Project-level Workmux configuration
```

## Recovery from incorrect mounts and permissions

Run `just workspace-verify` inside the container first; it reports actionable errors without repairing anything. Then correct the host state and restart/recreate the container as needed:

- **Missing or stale sibling worktree root**: on the host, create/check `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees`), ensure it is owned by the host user, and verify the DevContainer mount maps `${localWorkspaceFolder}/../moto-dev-center-worktrees` to `/home/moto/projects/moto-dev-center-worktrees`. Recreate `dev-moto-dev-center` on the host if mounts are stale.
- **Missing/unreadable or writable `/srv/pi`**: verify the host `/srv/pi` path is readable and mounted read-only at `/srv/pi`; recreate the container if the mount is missing. Never write to shared Pi configuration or credentials.
- **Ownership or permission errors**: check host directory ownership/UID mapping. Correct ownership on the host as the host user, then restart/recreate the container; do not chown files as root inside the container.
- **SSH forwarding unavailable**: ensure the host SSH agent is running and `SSH_AUTH_SOCK` is set before container creation, confirm `${localEnv:SSH_AUTH_SOCK}` is mounted at `/tmp/ssh-auth.sock` and container `SSH_AUTH_SOCK=/tmp/ssh-auth.sock`, then restart/recreate the container. Do not mount `~/.ssh` or private keys.
- **Wrong container or stale configuration**: ensure the persistent container is named `dev-moto-dev-center` and recreate it from the host after mount or environment changes, preserving repository files.
- **Forbidden socket workaround**: never add the Docker socket or host tmux socket to the container to work around failures.

## Static SPA hosting

`just build` writes the frontend static site to `web/build/`. Serve it from a static file server configured to fall back to `index.html` for client-side routes, and route `/api` to the backend on the same origin. If the API is hosted on a different origin, set `PUBLIC_API_BASE_URL` before running `just build` so it is inlined into the static assets. No Node.js runtime is required to serve production assets.

## Dashboard notes

- Navigation: Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, Settings.
- Themes: dark, light, and system (persisted and synced with OS preference).
- Backend status: driven by the real health endpoint; shows connected, checking, or unavailable.
- Projects page: reads the real `GET /api/projects` endpoint and shows loading, empty, unavailable, disconnected, stale-age, truncated, and host/container provenance states with linked worktrees nested under projects; no demo badge or placeholder projects.
- Other placeholder metrics and lists remain visibly marked as **Demo data** until real integrations exist.

## OpenSpec workflow

Project-level OpenSpec skills live in `.agents/skills/` and Pi prompt templates in `.pi/prompts/`. Skills and prompts are tracked in Git; credentials, local env files, and agent session data are ignored.

Typical workflow:

```bash
just openspec-list
just openspec-validate add-development-tooling
just openspec-validate
openspec status --change add-development-tooling
```

## Safety constraints

This project deliberately does **not**:

- mount the Docker socket or host tmux socket into the container
- install development tools on the host
- modify global Workmux configuration automatically
- execute destructive Git commands
- extend the collector with arbitrary shell execution, external Git/helper command invocation, network access, repository modification, Docker/tmux socket access, or Workmux/Docker/Pi monitoring
- implement extended host collectors beyond basic hostname/OS/uptime and configured-root project discovery, authentication, or production deployment
- introduce Redis or PostgreSQL
- modify infrastructure outside the repository

Do not commit secrets, credentials, tokens, private configuration, or agent session data. Do not commit, push, merge, archive, or deploy automatically unless explicitly requested.

## Documentation

- [Architecture](docs/architecture.md)
- [Agent guidance](AGENTS.md)

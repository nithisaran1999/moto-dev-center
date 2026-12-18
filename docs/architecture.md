# Architecture

## Overview

Moto Dev Center is a private, self-hosted Developer Control Plane delivered as a modular monolith. The current foundation establishes the workspace, process lifecycle, HTTP contract, static dashboard shell, developer workflow, host/container development tooling integration, and a read-only host collector connected over a Unix domain socket. Project and linked-worktree discovery is implemented through the same read-only collector boundary; future capabilities—Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources—extend the existing crate and route boundaries rather than introducing separate services.

## Repository layout

```text
.devcontainer/           # Persistent project DevContainer configuration
.workmux.yaml            # Project-level Workmux worktree/agent configuration
scripts/                 # Workspace verification, worktree validation, Pi launch/profile, smoke helpers
Cargo.toml               # Virtual Cargo workspace
crates/
  core/                  # Shared contracts and metadata
  collector/             # Read-only host collector executable and Unix socket server
  api/                   # HTTP interface and process lifecycle
web/                     # SvelteKit static SPA
docs/                    # Documentation
openspec/                # Specs, changes, project config
.agents/skills/          # Project-level OpenSpec skills (tracked)
.pi/prompts/             # Project-level Pi prompt templates (tracked)
```

### Crate responsibilities

- **`crates/core`** (`moto-dev-center-core`): Single source of truth for shared domain contracts. Exports service metadata and health/version payloads plus host snapshot, project discovery snapshot, project, linked worktree, remote provider, status, freshness, provenance, protocol v1 request/response/error models, and protocol constants (`PROTOCOL_VERSION = 1`, `MAX_REQUEST_BYTES = 4096`, `MAX_RESPONSE_BYTES = 65536`). Future domain models and DTOs shared by the API and collector belong here.
- **`crates/api`** (`moto-dev-center-api`): Exposes a library containing configuration, tracing initialization, the Axum router, collector client, host and project caches/refresh loops, and graceful shutdown handling, plus a thin binary entry point. Keeping router construction in the library allows in-process `tower::ServiceExt::oneshot` tests without binding sockets or requiring external services.
- **`crates/collector`** (`moto-dev-center-collector`): Read-only host collector library plus the separate `moto-collector` executable. It reads a fixed set of local system files and explicitly configured project roots (bounded read-only Git inspection), serves protocol v1 host and project snapshots over a Unix domain socket, and has no shell/external Git execution, network access, repository modification, Docker/tmux socket access, or Workmux/Docker/Pi monitoring.

### Frontend

`web/` is a SvelteKit + Svelte 5 + TypeScript application managed with Bun. It uses Tailwind CSS v4 via `@tailwindcss/vite`, shadcn-svelte components with CSS variable theme tokens, Lucide icons, `mode-watcher` for dark/light/system themes, and `@sveltejs/adapter-static` with `fallback: 'index.html'`. `ssr = false` and `prerender = false` make the production output a client-rendered static SPA in `web/build/`.

SvelteKit 3 uses `#lib` as the source alias and defines public environment variables in `web/src/env.ts` via `defineEnvVars`. `PUBLIC_API_BASE_URL` is consumed through `$app/env/public` and inlined into the static build when set before building; when empty, requests are same-origin (`/api/health`).

## Development tooling topology

Development runs across an Arch Linux host and one persistent DevContainer named `dev-moto-dev-center`. The container uses `shutdownAction: none` so it remains available across workspace sessions; linked worktrees reuse this container instead of creating per-workspace containers.

### Host versus container responsibilities

- **Host**: Workmux 0.1.286, tmux 3.8a, Git worktree orchestration, Docker 29.10.2 / DevContainer orchestration, SSH agent ownership, the shared `/srv/pi` configuration source, and the sibling worktree root. Host configuration is an explicit prerequisite (verified manually for this change, not by repository automation); repository automation never installs host packages or modifies global Workmux configuration.
- **Container**: Rust/rustfmt/clippy, Bun/Node, Just, Git CLI, OpenSpec, Pi 1.10.0, SQLite, and the project workspace. The container does not include Workmux, tmux, or Docker and does not mount the Docker socket or host tmux socket.

### Mount and path model

- The main repository uses a same-path bind mount: `${localWorkspaceFolder}` on the host maps to `${localWorkspaceFolder}` in the container. The verified main checkout path is `/home/moto/projects/moto-dev-center`.
- A dedicated sibling worktree root at `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees` in `.workmux.yaml`) is mounted at the same absolute host/container path: `source=${localWorkspaceFolder}/../moto-dev-center-worktrees,target=/home/moto/projects/moto-dev-center-worktrees`. Workmux creates linked worktrees such as `/home/moto/projects/moto-dev-center-worktrees/<workspace>`. Only this dedicated root is mounted, not the whole parent projects directory.
- `/srv/pi` is mounted read-only at `/srv/pi` from the host shared Pi configuration source.
- The host SSH agent socket `${localEnv:SSH_AUTH_SOCK}` is bind-mounted to `/tmp/ssh-auth.sock`, and `containerEnv` sets `SSH_AUTH_SOCK=/tmp/ssh-auth.sock` so both VS Code and host `docker exec` panes inherit forwarding. No private SSH keys or `~/.ssh` are mounted.
- Host paths and ownership must exist before container creation; missing bind sources or permission errors fail clearly rather than being auto-repaired.

Git worktrees store absolute repository metadata paths in their `.git` files and `gitdir` pointers. Because the main repository and sibling root keep identical absolute paths in host and container, and the container user maps to the host UID via the existing DevContainer settings, Git resolves common metadata without rewriting pointers. `just worktree-check` validates `git rev-parse --git-dir`, `git rev-parse --git-common-dir`, HEAD, status, and `git worktree list --porcelain` without mutating refs or worktrees.

### Workmux and Pi launch flow

1. On the host, Workmux 0.1.286 reads the tracked `.workmux.yaml` (`main_branch: main`, `base_branch: main`, `worktree_dir: "../moto-dev-center-worktrees"`), creates a linked worktree under `/home/moto/projects/moto-dev-center-worktrees/<workspace>`, and opens a tmux window with the project pane command. Workmux recognizes this project workspace configuration.
2. The pane resolves the configured agent `./scripts/container-pi`. That host-side wrapper verifies the Docker CLI, verifies `dev-moto-dev-center` is running, verifies the exact worktree path is visible inside the container, and fails with an actionable error if a prerequisite is missing. It never starts a fallback container.
3. The wrapper runs `docker exec -it -e TERM=... -w <worktree path> dev-moto-dev-center ./scripts/pi-workspace.sh`, preserving the same absolute worktree path as the working directory.
4. `scripts/pi-workspace.sh` initializes the container-local writable Pi profile from read-only `/srv/pi`, derives a deterministic workspace key from the canonical absolute working directory, sets `PI_CODING_AGENT_DIR` and `PI_CODING_AGENT_SESSION_DIR`, and executes `pi` with the provided arguments. Project `.agents/skills/` and `.pi/prompts/` in the worktree remain discoverable because the launcher does not disable project skill discovery and shared configuration is not copied over project `.pi` assets.
5. Multiple Workmux workspaces are multiple tmux windows running concurrent processes in the same container at different same-path worktrees. Each has its own checkout and session directory; the main shared constraint is the container network namespace.

### Shared Pi configuration and sessions

`/srv/pi` is treated as host-owned shared configuration and mounted read-only. `scripts/pi-profile-init.sh` copies missing entries into a container-local writable profile (default `$HOME/.pi/container-agent`) with `cp -a --no-clobber`, preserving private modes and never writing to `/srv/pi`. It refuses paths resolving inside `/srv/pi` or the tracked repository. Existing local profile files are preserved; recreating the container refreshes from the shared source. Pi sessions live under `$HOME/.pi/workspaces/<workspace-hash>/sessions`, outside `/srv/pi` and the repository.

### Agent status tracking compatibility

Verified on this host with Workmux 0.1.286 and Pi 1.10.0: Workmux recognizes the project workspace from `.workmux.yaml`, but live agent status tracking is **not yet working**. Workmux Pi status tracking requires a Pi extension in the agent directory that calls `workmux register-agent` and `workmux set-window-status` from inside the Pi process. In this architecture Pi runs inside `dev-moto-dev-center`, where Workmux is not installed, and the host tmux socket is intentionally not exposed. Pi program-status/OSC 7501 reporting is also not forwarded by tmux by default, and no optional non-global configuration has been verified to bridge this. Live Workmux agent status tracking is therefore **unsupported/not working in this containerized architecture as currently configured**; documentation and automation must not present unverified status as live.

### Concurrent development-server ports

All workspaces share the container network namespace, so the default API port (`3000`) and frontend port (`5173`) collide if two workspaces run development servers simultaneously. Run one stack at a time or override `MOTO_DEV_CENTER_PORT`, `MOTO_API_PROXY_TARGET`, and `MOTO_DEV_CENTER_WEB_PORT` manually. `just smoke-dev` checks configured port availability and fails clearly rather than stealing a port. Custom ports may need corresponding host port forwarding.

### Validation and recovery

`just workspace-verify` performs non-mutating checks for workspace path parity evidence inside the container, main/sibling paths, read/write permissions, Git metadata, `/srv/pi` readability and read-only status, project skills/prompts, forwarded SSH agent accessibility, and absence of forbidden Docker sockets. `just worktree-check` validates main or linked-worktree metadata without changing refs. Failures exit non-zero with diagnostics and never repair files or mounts.

Recovery is host-side:

- **Missing or stale sibling root**: create/check `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees`) on the host, ensure host-user ownership and the DevContainer mount from `${localWorkspaceFolder}/../moto-dev-center-worktrees` to `/home/moto/projects/moto-dev-center-worktrees`, then recreate `dev-moto-dev-center` if the mount is stale.
- **Missing, unreadable, or writable `/srv/pi`**: correct the host path and read-only mount; never write into shared configuration or credentials; recreate the container if needed.
- **Ownership or permission errors**: correct host ownership as the host user and restart/recreate the container; do not chown as root inside the container.
- **Unavailable SSH forwarding**: ensure the host SSH agent is running and `SSH_AUTH_SOCK` is set before container creation, confirm `${localEnv:SSH_AUTH_SOCK}` is mounted at `/tmp/ssh-auth.sock` with container `SSH_AUTH_SOCK=/tmp/ssh-auth.sock`, then restart/recreate the container; never mount `~/.ssh` or private keys.
- **Wrong container or stale environment**: confirm `dev-moto-dev-center` and recreate it from the host after configuration changes, preserving repository files.
- Never mount the Docker socket or host tmux socket as a workaround.

## Backend request lifecycle

1. `main` initializes structured tracing (`tracing-subscriber` + `EnvFilter`, default `moto_dev_center_api=info,tower_http=info`).
2. `Config::from_env()` reads `MOTO_DEV_CENTER_HOST` (default `127.0.0.1`), `MOTO_DEV_CENTER_PORT` (default `3000`, validated as `u16`), and the collector socket/refresh/staleness/timeout variables. Invalid values emit a configuration error and exit non-zero.
3. `run(config)` binds a `TcpListener`, creates the host and project caches plus the collector client, starts both background refresh tasks, logs the resolved address, service metadata, and collector configuration, and serves the router returned by `app_with_caches(cache, project_cache)`.
4. The router mounts `GET /api/health`, `GET /api/version`, `GET /api/collector/status`, and `GET /api/projects`, wrapping handlers with `tower-http` tracing that logs method, URI, latency, and status.
5. `shutdown_signal()` resolves on SIGINT or SIGTERM (Unix); `axum::serve(...).with_graceful_shutdown(...)` stops accepting connections and drains in-flight requests, then both collector refresh tasks are stopped before exit.

### Endpoints

- `GET /api/health` → `200` with `{"status":"ok","service":"moto-dev-center"}`
- `GET /api/version` → `200` with `{"name":"moto-dev-center","version":"<version>"}`
- `GET /api/collector/status` → `200` with collector connectivity, freshness, snapshot age, and the cached host snapshot (or null snapshot fields), including when the collector is disconnected
- `GET /api/projects` → `200` with collector connectivity, freshness, snapshot age, and the cached project discovery snapshot (or null snapshot fields), including when disconnected or unavailable; project data preserves collection timestamp, host/container provenance, linked worktrees, sanitized remote information, and truncation state

## Host collector architecture

The collector is an independent Rust process (`moto-collector`, built from `crates/collector`) that does not depend on the API process. The API remains available if the collector is absent, crashes, or is disconnected; refresh failures are recorded in the cache and structured logs instead of failing HTTP requests.

### Socket lifecycle and protocol v1

- Default socket path: `/tmp/moto-dev-center-collector.sock`, configurable with `MOTO_COLLECTOR_SOCKET` for both processes. The parent directory must already exist.
- On startup the collector binds a Unix domain socket with user-only permissions (`0600`), replaces a leftover path only when it is a Unix socket, refuses to delete a regular file or other non-socket path, and removes only the socket it created during graceful shutdown. `0600` is a **development/local single-user limitation**: both processes currently run as the same user, and a separately deployed API service user could not connect. Socket security must not be weakened to compensate; see the future deployment requirements below.
- Communication uses newline-delimited JSON over a fresh Unix domain socket connection per request. Each request includes `protocol_version: 1`, a `request_id`, and `method` (`get_snapshot` or additive `get_projects`); each response includes `protocol_version`, the matching `request_id` when parseable, and either `result.status = "ok"` with only the requested payload (`snapshot` or `projects`) or `result.status = "error"` with a stable error code and message. `get_snapshot` wire compatibility is preserved; older collectors return `unsupported_method` for `get_projects`, and older API clients ignore the new method.
- Limits: requests are capped at `MAX_REQUEST_BYTES = 4096` bytes and responses at `MAX_RESPONSE_BYTES = 65536` bytes. Oversized project responses are trimmed deterministically (removing linked worktrees/projects and setting `truncated: true`) to fit the limit. Error codes are `invalid_request`, `request_too_large`, `unsupported_protocol_version`, `unsupported_method`, `collection_failed`, and `internal_error`.
- Timeouts: the collector applies a per-connection I/O timeout (default 2 seconds, test-injectable) and handles connections concurrently; shutdown stops accepting, drains in-flight work for a bounded period, and aborts remaining tasks. The API client applies `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` (default 1000 ms) around connect, write, and read.
- Structured logs record collector startup, socket binding, request outcomes/errors, collection failures, and shutdown. Requests log identifiers and outcome metadata without dumping full payloads.

### Collection and provenance

Host collection only performs fixed local file reads: `/proc/sys/kernel/hostname` for hostname, `/etc/os-release` for OS name/version, and `/proc/uptime` for uptime, plus a collection timestamp. Missing required sources return a structured `collection_failed` error without panics or fallback command execution.

Project discovery is zero-config-disabled and scans only roots explicitly listed in `MOTO_PROJECT_ROOTS` (colon-separated absolute paths; no implicit default). It never scans the whole filesystem, never follows symlinks, and requires canonical repository and Git metadata paths to remain within configured roots. Traversal is bounded by depth, visited entries, project count, and total time (`MOTO_PROJECT_DISCOVERY_MAX_DEPTH` default 4, `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` default 2000, `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` default 100, `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` default 750ms). Git inspection uses a pure-Rust read-only library with repository-local isolated config, index refresh/writes and external filter/helper execution disabled; invalid or inaccessible repositories are skipped without aborting discovery. Repositories are deduplicated by canonical common Git directory and linked worktrees are nested under the owning project rather than reported as separate projects. Project fields include name, canonical path, branch/detached state, full HEAD commit, bounded working-tree staged/unstaged/untracked/conflict counts, remote provider (`github`, `gitlab`, `other`, `unknown` with configurable self-hosted GitLab hosts via `MOTO_GITLAB_HOSTS`), sanitized remote URL (credentials, userinfo, query, fragment removed; local/missing remotes expose no URL), and linked worktrees. Repository contents, environment files, and credentials are never included.

Every host and project snapshot carries `environment` provenance: `host` or `container`. The collector marks execution as `container` when standard markers are present (`/.dockerenv`, `/run/.containerenv`, or container-related entries in `/proc/1/cgroup` such as docker, containerd, kubepods, or lxc), otherwise `host`. Data collected while running inside the DevContainer is therefore container test data labeled `container`, never presented as actual host data. API status responses preserve the snapshot's provenance.

### API cache and freshness

The API keeps in-memory host and project snapshot caches refreshed immediately at startup and then every `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` (default 5 seconds) on separate refresh tasks so project failures (including `unsupported_method` from an older collector) do not disrupt host snapshots. A successful refresh stores the snapshot and API receive timestamp; a failed refresh retains the last successful snapshot while marking `collector.connected = false` and recording `collector.last_error`.

Freshness is computed from the API's last successful receive timestamp against `MOTO_COLLECTOR_STALE_AFTER_SECS` (default 30 seconds):

- `unavailable`: no snapshot has ever been cached (`snapshot` and `snapshot_age_seconds` are null).
- `fresh`: snapshot age is less than or equal to the stale threshold.
- `stale`: snapshot age exceeds the stale threshold; the last snapshot is still returned with its provenance and collection timestamp.

A disconnected collector with a recent cached snapshot reports `collector.connected: false` with `fresh` freshness until the threshold passes, then `stale`. `snapshot_age_seconds` is the floored age since the last successful refresh. The stale threshold should be larger than the refresh interval to avoid reporting stale between normal refreshes.

### Configuration

| Variable | Default | Used by | Description |
| --- | --- | --- | --- |
| `MOTO_COLLECTOR_SOCKET` | `/tmp/moto-dev-center-collector.sock` | collector, API | Unix domain socket path |
| `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` | `5` | API | Positive refresh interval in seconds |
| `MOTO_COLLECTOR_STALE_AFTER_SECS` | `30` | API | Positive stale threshold in seconds |
| `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` | `1000` | API | Positive per-request client timeout in milliseconds |
| `MOTO_PROJECT_ROOTS` | unset | collector | Colon-separated absolute project roots; empty/unset disables discovery |
| `MOTO_GITLAB_HOSTS` | unset | collector | Comma-separated self-hosted GitLab hosts (`host` or `host:port`) |
| `MOTO_PROJECT_DISCOVERY_MAX_DEPTH` | `4` | collector | Positive maximum scan depth below each root |
| `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` | `2000` | collector | Positive maximum visited filesystem entries |
| `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` | `100` | collector | Positive maximum reported projects |
| `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` | `750` | collector | Positive total discovery time budget in milliseconds |

Invalid collector configuration fails startup with a clear error, matching existing API configuration behavior.

### Production host operation caveat

The production collector is intended to run natively on the Arch host, while development and tests run inside the DevContainer. A Unix domain socket inside the DevContainer cannot reach a host-native collector unless host infrastructure explicitly shares that socket path later; this repository does not mount the host collector socket, modify mounts, install host packages, or configure host services automatically. Production host operation remains an explicit manual host prerequisite, and data collected inside the container remains labeled `container`.

### Separate service-user socket access (future secure deployment change)

The current `0600` socket mode is intentionally limited to development and single-user operation. The planned production architecture separates the API and collector into distinct service users; with `0600`, an API running as a different user cannot connect to a collector-owned socket. This repository does not implement production deployment or weaken socket permissions, and the following requirements are recorded for a future secure deployment change:

- Use a dedicated unprivileged collector service user and a dedicated restricted client group (for example `moto-dev-center-collector`) whose only non-collector member is the API service user. Do not grant access to all users or rely on shared login groups.
- Use a dedicated non-world-accessible runtime directory (for example `/run/moto-dev-center`, mode `0750`) owned by the collector service user and the restricted group, rather than the shared `/tmp` directory. The API user needs directory traverse permission to reach the socket.
- Own the socket by the collector service user and restricted group with mode `0660` (owner/group read-write) so only the collector and approved API user can connect and exchange protocol messages. Never use world-accessible socket permissions.
- Ensure the socket is created with restrictive umask and the correct group from the start (or through a protected directory/service-manager-managed runtime directory) so there is no window where the socket is broadly accessible. Managing service users, group membership, runtime directories, and socket group ownership is explicit host deployment work and must not be performed by repository automation.
- If the deployment cannot guarantee distinct service users and restricted group access, both services must continue to run as the same user with `0600` rather than weakening the socket.

These changes are deferred to a future secure deployment change; the current implementation and documentation must keep the `0600` default unchanged until that design is approved.

### Safety boundaries

The collector and API collector client do not execute shell commands or external Git/helper programs, do not use the network, do not modify repositories/indexes, do not access the Docker socket or host tmux socket, do not monitor Workmux, Docker, or Pi, and do not introduce databases or additional services. Project discovery uses temporary repository fixtures for tests and never reads real host repositories during tests. HTTP handlers never get direct filesystem, Git, host, Docker, or shell access; they only read API caches populated through the bounded collector protocol. Logs omit credentials and remote URLs.

## Frontend/backend boundary

During development, Vite runs on port `5173` by default and proxies `/api` to `http://127.0.0.1:3000` (overridable with `MOTO_API_PROXY_TARGET`). The browser makes same-origin requests, so no CORS configuration is needed in the bootstrap.

The dashboard layout owns the persistent desktop sidebar, mobile sheet navigation, header with backend connection badge, and theme switcher. The health client in `web/src/lib/health.svelte.ts` polls `/api/health` with a request timeout, exposing `checking`, `connected`, and `unavailable`; only HTTP 200 with `status: "ok"` produces `connected`. The projects client in `web/src/lib/projects.svelte.ts` polls `/api/projects` with timeout/abort and drives the Projects page's loading, empty, unavailable, disconnected, stale, truncated, and host/container provenance states; linked worktrees render under their owning project and no demo project content is shown. Container snapshots are explicitly labeled container data and never presented as host data.

Project discovery tests use temporary Git repositories/fixtures covering clean, dirty, staged, detached HEAD, conflicted, invalid, multi-root, duplicate, linked worktree, symlink-escape, and read-only index/filter cases; they never read host project directories.

Static SPA hosting expectations:

- Serve `web/build/` from a static file server with a fallback to `index.html` for client-side routes.
- Route `/api` to the backend on the same origin, or configure `PUBLIC_API_BASE_URL` when the API is hosted elsewhere.
- No Node.js runtime is required in production.

## Future integration seams

- **Persistence**: Add SQLx + SQLite in the backend when durable state is needed. Keep migrations and repositories behind `core`/`api` module boundaries; do not introduce Redis or PostgreSQL.
- **Collectors**: Extend the read-only collector with explicitly scoped data sources in `crates/collector` and expose them through explicit contracts in `crates/core`/`crates/api`. Workmux, Docker, and Pi monitoring are deliberately not implemented yet, and HTTP handlers must never get direct filesystem, Git, Docker socket, or shell access.
- **Control-plane features**: Project and linked-worktree discovery plus `GET /api/projects` and the Projects page are implemented. Future domain modules/routes cover OpenSpec changes, containers, server metrics, and AI usage; add matching SvelteKit routes under `web/src/routes/`.
- **Authentication and deployment**: Deliberately deferred. Any future authentication must be designed before exposing the API beyond a trusted local network.

## Explicit non-goals for bootstrap

- Extended host collectors beyond basic hostname/OS/uptime and configured-root read-only project discovery (Workmux, Docker, tmux, Pi monitoring, GitHub/GitLab API integration)
- Docker socket access or container control
- Arbitrary shell execution
- Authentication or authorization
- Production deployment, reverse-proxy, or service-manager configuration
- Redis or PostgreSQL
- Persistence, database schema, or migrations
- Automatic git commits, pushes, merges, archives, or deployments
- Installing host development tools or modifying global Workmux configuration automatically

# Architecture

## Overview

Moto Dev Center is a private, self-hosted Developer Control Plane delivered as a modular monolith. The current bootstrap establishes the workspace, process lifecycle, HTTP contract, static dashboard shell, developer workflow, and host/container development tooling integration. Future capabilities—projects, Git worktrees, Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources—extend the existing crate and route boundaries rather than introducing separate services.

## Repository layout

```text
.devcontainer/           # Persistent project DevContainer configuration
.workmux.yaml            # Project-level Workmux worktree/agent configuration
scripts/                 # Workspace verification, worktree validation, Pi launch/profile, smoke helpers
Cargo.toml               # Virtual Cargo workspace
crates/
  core/                  # Shared contracts and metadata
  collector/             # Future host data collection boundary
  api/                   # HTTP interface and process lifecycle
web/                     # SvelteKit static SPA
docs/                    # Documentation
openspec/                # Specs, changes, project config
.agents/skills/          # Project-level OpenSpec skills (tracked)
.pi/prompts/             # Project-level Pi prompt templates (tracked)
```

### Crate responsibilities

- **`crates/core`** (`moto-dev-center-core`): Single source of truth for shared domain contracts. Currently exports `SERVICE_NAME`, `SERVICE_VERSION`, `HealthResponse`, and `VersionResponse`. Future domain models and DTOs shared by the API and collector belong here.
- **`crates/api`** (`moto-dev-center-api`): Exposes a library containing configuration, tracing initialization, the Axum router, and graceful shutdown handling, plus a thin binary entry point. Keeping router construction in the library allows in-process `tower::ServiceExt::oneshot` tests without binding sockets or requiring external services.
- **`crates/collector`** (`moto-dev-center-collector`): Reserved boundary for future read-only host collection. It currently contains no runtime behavior and has no Docker socket or command-execution access.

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
2. `Config::from_env()` reads `MOTO_DEV_CENTER_HOST` (default `127.0.0.1`) and `MOTO_DEV_CENTER_PORT` (default `3000`, validated as `u16`). Invalid values emit a configuration error and exit non-zero.
3. `run(config)` binds a `TcpListener`, logs the resolved address and service metadata, and serves the router returned by `app()`.
4. The router mounts `GET /api/health` and `GET /api/version`, wrapping handlers with `tower-http` tracing that logs method, URI, latency, and status.
5. `shutdown_signal()` resolves on SIGINT or SIGTERM (Unix), and `axum::serve(...).with_graceful_shutdown(...)` stops accepting connections and drains in-flight requests before exit.

### Endpoints

- `GET /api/health` → `200` with `{"status":"ok","service":"moto-dev-center"}`
- `GET /api/version` → `200` with `{"name":"moto-dev-center","version":"<version>"}`

## Frontend/backend boundary

During development, Vite runs on port `5173` by default and proxies `/api` to `http://127.0.0.1:3000` (overridable with `MOTO_API_PROXY_TARGET`). The browser makes same-origin requests, so no CORS configuration is needed in the bootstrap.

The dashboard layout owns the persistent desktop sidebar, mobile sheet navigation, header with backend connection badge, and theme switcher. The health client in `web/src/lib/health.svelte.ts` polls `/api/health` with a request timeout, exposing `checking`, `connected`, and `unavailable`; only HTTP 200 with `status: "ok"` produces `connected`.

Static SPA hosting expectations:

- Serve `web/build/` from a static file server with a fallback to `index.html` for client-side routes.
- Route `/api` to the backend on the same origin, or configure `PUBLIC_API_BASE_URL` when the API is hosted elsewhere.
- No Node.js runtime is required in production.

## Future integration seams

- **Persistence**: Add SQLx + SQLite in the backend when durable state is needed. Keep migrations and repositories behind `core`/`api` module boundaries; do not introduce Redis or PostgreSQL.
- **Collectors**: Implement read-only collectors in `crates/collector` and expose them to `crates/api` through explicit service interfaces. Do not give HTTP handlers direct Docker socket or shell access.
- **Control-plane features**: Add domain modules and API routes for projects, worktrees, OpenSpec changes, containers, server metrics, and AI usage; add matching SvelteKit routes under `web/src/routes/`.
- **Authentication and deployment**: Deliberately deferred. Any future authentication must be designed before exposing the API beyond a trusted local network.

## Explicit non-goals for bootstrap

- Real host collectors or system metrics collection
- Docker socket access or container control
- Arbitrary shell execution
- Authentication or authorization
- Production deployment, reverse-proxy, or service-manager configuration
- Redis or PostgreSQL
- Persistence, database schema, or migrations
- Automatic git commits, pushes, merges, archives, or deployments
- Installing host development tools or modifying global Workmux configuration automatically

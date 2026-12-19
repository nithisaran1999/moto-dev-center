# Architecture

## Overview

Moto Dev Center is a private, self-hosted Developer Control Plane delivered as a modular monolith. The current foundation establishes the workspace, process lifecycle, HTTP contract, static dashboard shell, developer workflow, host/container development tooling integration, and a read-only host collector connected over a Unix domain socket. Project discovery, Pi agent metadata, OpenSpec progress, system resources, and opt-in native-host Docker inventory share that boundary; future Workmux/tmux and other capabilities extend the existing crate and route boundaries rather than introducing separate services.

## Repository layout

```text
.devcontainer/           # Persistent project DevContainer configuration
.workmux.yaml            # Project-level Workmux worktree/agent configuration
scripts/                 # Workspace verification, worktree validation, Pi launch/profile, smoke helpers
Cargo.toml               # Virtual Cargo workspace
crates/
  core/                  # Shared contracts and metadata
  collector/             # Read-only host collector executable and Unix socket server
  workspace/             # Shared read-only discovery/Git/OpenSpec/agent collection and bridge validation
  publisher/             # Unprivileged workspace owner metadata publisher binary
  api/                   # HTTP interface, optional static SPA serving, and process lifecycle
web/                     # SvelteKit static SPA
deploy/                  # Hardened systemd units, Tailscale policy, packaging/deployment/access scripts
docs/                    # Documentation
openspec/                # Specs, changes, project config
.agents/skills/          # Project-level OpenSpec skills (tracked)
.pi/prompts/             # Project-level Pi prompt templates (tracked)
```

### Crate responsibilities

- **`crates/core`** (`moto-dev-center-core`): Single source of truth for shared domain contracts. Exports service metadata plus host/project/agent/OpenSpec/system/container snapshots, metric availability, Docker inventory/statistics, status/freshness/provenance, protocol v1 models, and constants (`PROTOCOL_VERSION = 1`, `MAX_REQUEST_BYTES = 4096`, `MAX_RESPONSE_BYTES = 65536`). Future shared DTOs belong here.
- **`crates/api`** (`moto-dev-center-api`): Exposes configuration, tracing, Axum router, bounded collector client, six independent caches/refresh loops, and graceful shutdown plus a thin binary. Library router construction supports in-process `tower::ServiceExt::oneshot` tests without external services.
- **`crates/collector`** (`moto-dev-center-collector`): Read-only host collector library and `moto-collector` executable. It reads fixed identity/resource files, configured Git/OpenSpec/agent metadata, and an explicitly enabled native-host Docker GET allowlist. It serves protocol v1 host/project/agent/OpenSpec/system/container snapshots with no shell/external execution, general network access, mutations, host tmux access, or private Pi reads.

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

Verified on this host with Workmux 0.1.286 and Pi 1.10.0: Workmux recognizes the project workspace from `.workmux.yaml`, but native Workmux agent status tracking is **not working** in the containerized architecture. Workmux Pi status tracking requires a Pi extension in the agent directory that calls `workmux register-agent` and `workmux set-window-status` from inside the Pi process. Pi runs inside `dev-moto-dev-center`, where Workmux is not installed, and the host tmux socket is intentionally not exposed. Pi program-status/OSC 7501 reporting is also not forwarded by tmux by default, and no optional non-global configuration has been verified to bridge this. Native Workmux agent status tracking is therefore **unsupported in this architecture**; snapshots report the `workmux_native_status` integration as `unsupported` and never fabricate live states from it. Documentation and automation must not present unverified status as live.

#### Opt-in project-scoped Pi status bridge

The tracked project-local extension `.pi/extensions/moto-agent-status.ts` provides status metadata without global Pi or Workmux configuration changes. It loads only after Pi project trust and is inert unless `MOTO_AGENT_STATUS_DIR` names an existing dedicated restricted directory. The extension refuses missing/non-directory targets, paths inside `/srv/pi` or the repository, directories accessible to group/other, and never creates directories. It reads only Pi session identity (`ctx.sessionManager.getSessionId()`), the workspace working directory (`ctx.cwd`, canonicalized), and verified lifecycle event kinds. It MUST NOT read or write session JSONL files, transcripts, prompts, messages, tool payloads, credentials, environment secrets, or model output, and it executes no shell commands, external programs, or network requests.

Metadata schema v1 records contain only `schema_version`, `agent_type` (`pi`), `session_id`, canonical `workspace_path`, reported `state`, `status_updated_at_unix_ms`, and `heartbeat_unix_ms`. Records are written to hashed, session-scoped filenames using an atomic temporary-file replace with `0600` permissions. A 10-second heartbeat timer starts on `session_start` and is cleared on `session_shutdown`; clean shutdown records terminal `completed` while abrupt termination leaves the last heartbeat to expire into collector-derived `stale`.

Verified Pi 1.10.0 lifecycle mapping:

- `session_start` → `idle`
- `before_agent_start` / `agent_start` → `working`
- `ui_prompt_start` → `waiting`; `ui_prompt_end` → prior active or idle state
- `agent_settled` → `idle` (deliberately not `agent_end`, because Pi may retry, compact, or continue afterward)
- `session_shutdown` → `completed`
- explicit lifecycle failure → `error`; unmapped cases → `unknown`

Manual host/DevContainer prerequisite: create a dedicated restricted host directory (for example `~/.local/state/moto-dev-center/agent-status`, mode `0700`, owned by the project user), explicitly bind-mount it into `dev-moto-dev-center` at a dedicated path such as `/run/moto-dev-center/agent-status`, and set `MOTO_AGENT_STATUS_DIR` for Pi and the collector. Use neither `/srv/pi` nor the repository nor a world-accessible `/tmp` path. Repository automation does not create host directories, edit global Workmux/Pi configuration, or enable the bridge by default. The current single-user development model uses `0700`/`0600`; a future separate collector service user requires a restricted group-based runtime directory design and must never make the bridge world-accessible.

Manual live verification against the real restricted bridge directory and mounted project roots (no fixture or mock agent data) confirmed host status directory mode `0700`, metadata file mode `0600`, real Pi session detection by the dashboard via `GET /api/agents`, correct project and linked-worktree association, and live agent lifecycle status changes. The manually started collector, API, and frontend services were stopped afterwards.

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
2. `Config::from_env()` reads `MOTO_DEV_CENTER_HOST` (default `127.0.0.1`), `MOTO_DEV_CENTER_PORT` (default `3000`, validated as `u16`), optional `MOTO_DEV_CENTER_REQUIRE_LOOPBACK`, optional `MOTO_DEV_CENTER_STATIC_DIR` (absolute path, recursive symlink rejection and `index.html` validated before bind), and the collector socket/refresh/staleness/timeout variables. Invalid values emit a configuration error and exit non-zero.
3. `run(config)` validates the optional static SPA directory, binds a `TcpListener`, creates six domain caches plus the collector client, starts six independent refresh tasks, logs configuration (including static directory), and serves `app_with_infrastructure_caches_and_static_assets(...)`. Existing router helpers retain their signatures and supply empty newer caches.
4. The router mounts `GET /api/health`, `GET /api/version`, `GET /api/collector/status`, `GET /api/projects`, `GET /api/agents`, `GET /api/openspec`, `GET /api/system`, and `GET /api/containers`, wrapping handlers with `tower-http` tracing. When configured, the static SPA directory is served on the same origin with `index.html` fallback for client-side routes; `/api` routes take precedence and unknown `/api` paths return JSON 404 rather than SPA fallback. No Node.js runtime is needed in production.
5. `shutdown_signal()` resolves on SIGINT or SIGTERM (Unix); `axum::serve(...).with_graceful_shutdown(...)` stops accepting connections and drains in-flight requests, then all collector refresh tasks are stopped before exit.

### Endpoints

- `GET /api/health` → `200` with `{"status":"ok","service":"moto-dev-center"}`
- `GET /api/version` → `200` with `{"name":"moto-dev-center","version":"<version>"}`
- `GET /api/collector/status` → `200` with collector connectivity, freshness, snapshot age, and the cached host snapshot (or null snapshot fields), including when the collector is disconnected
- `GET /api/projects` → `200` with collector connectivity, freshness, snapshot age, and the cached project discovery snapshot (or null snapshot fields), including when disconnected or unavailable; project data preserves collection timestamp, host/container provenance, linked worktrees, sanitized remote information, and truncation state
- `GET /api/agents` → `200` with collector connectivity, freshness, snapshot age, and the cached agent monitoring snapshot (or null snapshot fields), including when disconnected, stale, unavailable, or unsupported; agent data preserves collection timestamp, host/container provenance, integration statuses (`pi_project_status_bridge`, `workmux_native_status`), agent states/reported states, heartbeat/status timestamps, exact workspace associations, and truncation state. An older collector returns `unsupported_method`, which sets agent connectivity false and leaves agents unavailable without affecting other endpoints.
- `GET /api/openspec` → `200` with collector connectivity, latest error, freshness, snapshot age, and the cached OpenSpec snapshot (or null snapshot fields), including when disconnected, stale, or unavailable. Change metadata preserves completion timestamp, host/container provenance, change names, task counts, progress, lifecycle state, artifact availability, project/worktree/branch association, archived deduplication, and truncation state, and contains no task descriptions, specification contents, credentials, or private documents. An older collector returns `unsupported_method`, which sets OpenSpec connectivity false and leaves OpenSpec unavailable without affecting host, project, or agent endpoints.
- `GET /api/system` → `200` with independent connectivity/freshness and cached host identity, sample timing, CPU/load/temperature, RAM/swap/mount metrics, availability, provenance, and truncation.
- `GET /api/containers` → `200` with independent connectivity/freshness and cached Docker status, running/stopped inventory, health/uptime, container-scoped usage, classifications, provenance, and truncation. Docker degraded states are successful refreshes; collector failures retain cached data with `connected: false`.

## Host collector architecture

The collector is an independent Rust process (`moto-collector`, built from `crates/collector`) that does not depend on the API process. The API remains available if the collector is absent, crashes, or is disconnected; refresh failures are recorded in the cache and structured logs instead of failing HTTP requests.

### Socket lifecycle and protocol v1

- Default socket path: `/tmp/moto-dev-center-collector.sock`, configurable with `MOTO_COLLECTOR_SOCKET` for both processes. The parent directory must already exist.
- On startup the collector binds a Unix domain socket with user-only permissions (`0600`) by default, replacing a leftover path only when it is a Unix socket, refusing to delete a regular file or other non-socket path, and removing only the socket it created during graceful shutdown.
- Production deployment can explicitly configure `MOTO_COLLECTOR_SOCKET_GROUP` and `MOTO_COLLECTOR_SOCKET_MODE=0660` for separate API/collector service users. In that mode startup validates a real runtime directory (for example `/run/moto-dev-center`, mode `0750`, owned by the collector service user and restricted collector group, with the process in that group) before binding. The socket is created under a restrictive umask (never world-accessible), then ownership/group and `0660` mode are applied and verified; unsafe directories/modes/groups/unknown groups fail startup before binding. Development defaults remain `0600` and are never weakened. See `docs/production-deployment.md`.
- Communication uses newline-delimited JSON over a fresh Unix domain socket connection per request. Requests include `protocol_version: 1`, `request_id`, and `method` (`get_snapshot`, additive `get_projects`, `get_agents`, `get_openspec`, `get_system`, or `get_containers`); successful responses include only the requested payload (`snapshot`, `projects`, `agents`, `openspec`, `system`, or `containers`). `get_snapshot` wire compatibility is preserved; older collectors return `unsupported_method` for newer methods.
- Limits: requests are capped at 4096 bytes and responses at 65536 bytes. Oversized project/agent/OpenSpec entries, system mounts, and containers are removed from the tail deterministically with `truncated: true`. Error codes remain `invalid_request`, `request_too_large`, `unsupported_protocol_version`, `unsupported_method`, `collection_failed`, and `internal_error`.
- Timeouts: the collector applies a per-connection I/O timeout (default 2 seconds, test-injectable) and handles connections concurrently; shutdown stops accepting, drains in-flight work for a bounded period, and aborts remaining tasks. The API client applies `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` (default 1000 ms) around connect, write, and read.
- Structured logs record collector startup, socket binding, request outcomes/errors, collection failures, and shutdown. Requests log identifiers and outcome metadata without dumping full payloads.

### Collection and provenance

Host collection performs fixed local reads: `/proc/sys/kernel/hostname`, `/etc/os-release`, and `/proc/uptime`; missing required identity sources return `collection_failed` without fallback commands. System resources add `/proc/stat`, `/proc/cpuinfo`, `/proc/loadavg`, `/proc/meminfo`, direct `statvfs` on configured absolute mounts, and bounded recognized CPU sensors below `/sys/class/thermal`. CPU percentage is the busy delta divided by total delta across two non-blocking counter reads, excluding guest fields to avoid double-counting. RAM used is total minus available; swap used is total minus free; disk values derive from checked `statvfs` byte arithmetic. Sample start/completion and final collection timestamps are distinct. Optional metrics fail independently with `available`/`unavailable`/`unsupported`/`not_applicable` and null values, never fabricated zeros. Container-provenance system metrics describe only the container's view.

Docker monitoring defaults to disabled and opens `/var/run/docker.sock` only when explicitly enabled with host provenance; container provenance returns `unsupported` without I/O. The fixed Docker v1.41 GET allowlist is ping, full container list, inspect state, and one-shot stats. Docker API compatibility: the collector uses v1.41; Docker 29.10.2 reports server API 1.57 with minimum supported API 1.40, so v1.41 is within the supported server range. No TCP/arbitrary socket override, shell command, mutation, logs, environment, secrets, arbitrary labels, mount paths, or mount contents crosses the boundary. List/inspect responses are reduced to ID/name/image/state/health/timing plus derived DevContainer and exact configured shared-service classifications. CPU uses Docker counter deltas and online CPUs (values above 100% are valid multi-core usage); memory uses guarded cgroup cache adjustment and positive limits. Collection is bounded by deadline, 100 containers, four concurrent requests, 1 MiB bodies, and protocol trimming. Disabled/unsupported/unavailable are fresh snapshots; optional inspect/stats failures and deadlines degrade per container without affecting other domains. Tests inject temporary mock Docker Unix sockets directly and never require a real daemon.

Manual live verification inside the DevContainer with the real collector, API, and frontend (no mock metrics) confirmed the Server and Containers pages render real API-backed data: `/api/system` returned fresh container-provenance CPU/load, RAM/swap, and root-mount usage with CPU temperature `unsupported`; `/api/containers` returned a fresh Docker `disabled` state with empty inventory, and no Docker socket was present or mounted. The manually started services were stopped afterwards. Native host metrics/dashboard including host provenance and CPU-temperature/availability were subsequently verified on the native host with project/Pi/Docker disabled; native-host Docker inventory remains disabled and is deferred to a separate approved future change.

Manual live verification of the Overview dashboard used real project roots (`/home/moto/projects`), the configured `/run/moto-dev-center/agent-status` Pi bridge, and Docker monitoring disabled inside the container. All six endpoints returned fresh connected data with container provenance (1 project with 7 linked worktrees, 4 agents with the Pi bridge active, 16 OpenSpec changes with 10 active, real system metrics, Docker `disabled`); dashboard aggregation produced the expected summary, five-item previews, incomplete-OpenSpec ordering, attention, and degraded/provenance states, and the frontend served HTTP 200. The manually started collector, API, and frontend were stopped afterwards.

Project discovery is zero-config-disabled and scans only roots explicitly listed in `MOTO_PROJECT_ROOTS` (colon-separated absolute paths; no implicit default). It never scans the whole filesystem, never follows symlinks, and requires canonical repository and Git metadata paths to remain within configured roots. Traversal is bounded by depth, visited entries, project count, and total time (`MOTO_PROJECT_DISCOVERY_MAX_DEPTH` default 4, `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` default 2000, `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` default 100, `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` default 750ms). Git inspection uses a pure-Rust read-only library with repository-local isolated config, index refresh/writes and external filter/helper execution disabled; invalid or inaccessible repositories are skipped without aborting discovery. Repositories are deduplicated by canonical common Git directory and linked worktrees are nested under the owning project rather than reported as separate projects. Project fields include name, canonical path, branch/detached state, full HEAD commit, bounded working-tree staged/unstaged/untracked/conflict counts, remote provider (`github`, `gitlab`, `other`, `unknown` with configurable self-hosted GitLab hosts via `MOTO_GITLAB_HOSTS`), sanitized remote URL (credentials, userinfo, query, fragment removed; local/missing remotes expose no URL), and linked worktrees. Repository contents, environment files, and credentials are never included.

Every host, project, agent, OpenSpec, system, and container snapshot carries `environment` provenance: `host` or `container`. The collector marks execution as `container` when standard markers are present (`/.dockerenv`, `/run/.containerenv`, or container-related entries in `/proc/1/cgroup` such as docker, containerd, kubepods, or lxc), otherwise `host`. Data collected while running inside the DevContainer is therefore container test data labeled `container`, never presented as actual host data. API status responses preserve the snapshot's provenance.

Agent monitoring is disabled by default and enabled only when `MOTO_AGENT_STATUS_DIR` names an existing restricted directory that is not a symlink. By default the directory must be owner-only (`0700`) and records `0600`; production can explicitly configure `MOTO_AGENT_STATUS_GROUP` (numeric GID) to require a `0750` directory and direct regular `0640` records in that restricted group. The collector reads only direct regular files in that directory (no recursion or symlink following), skips/rejects mismatched-group or wrong-mode records in production mode, enforces record count/file size/time bounds, validates strict schema version 1 records (rejecting malformed, oversized, or unknown-field records), and deduplicates by agent type + session id using the newest valid heartbeat. Integration status is always explicit: `disabled` when unset/blank, `unavailable` when configured but missing/not a directory/symlinked/group-or-world-accessible/unreadable, and `active` when readable; `workmux_native_status` is always `unsupported`.

Effective agent state derives `stale` for `working`/`idle`/`waiting` records whose heartbeat age exceeds `MOTO_AGENT_STALE_AFTER_SECS` (default 30s) while preserving `reported_state`; `completed`/`error` remain terminal while retained; `unknown` stays `unknown`; records older than `MOTO_AGENT_RETENTION_SECS` (default 3600s) are omitted. Association uses only exact equality between the record's canonical `workspace_path` and discovered project main paths or linked worktree paths, attaching project name/path, linked worktree path when applicable, and branch (null for detached HEAD); unmatched paths are explicit with null project fields and no prefix heuristics. Snapshots include collection timestamp, host/container provenance, thresholds, integration statuses, deterministically sorted agents, and `truncated`. Agent snapshots never include prompts, transcripts, credentials, or model output, and `get_agents` logs only counts/provenance/integration states/errors.

### OpenSpec progress (read-only)

OpenSpec discovery has no separate roots or configuration: it inspects only the main worktree and linked worktrees returned by project discovery for roots listed in `MOTO_PROJECT_ROOTS`. It rejects symlinks at the `openspec`, `changes`, `archive`, change, artifact-directory, and artifact-file components and verifies canonical containment inside the authorized workspace. Active changes are direct child directories of `openspec/changes` other than `archive`; archived changes are direct child directories of `openspec/changes/archive`. Hidden entries, files, symlinks, and unreadable or malformed entries are skipped without aborting other changes.

The collector probes proposal, design, specs, and tasks artifact availability and counts only Markdown list checkbox items in `tasks.md` (`[ ]`, `[x]`, or `[X]`, with optional indentation, unordered markers `-`/`*`/`+`, or ordered `1.`/`1)` markers). It reports total/completed task counts, integer progress percentage, and state: `archived` for archive entries, `planning` for active changes with no completed tasks or no tasks, `implementation` for partial completion, and `tasks_complete` when at least one task is checked complete. Completed tasks and archived state are progress metadata only and never imply a branch merge, deployment, or archive mutation. The collector never invokes the OpenSpec CLI, writes any OpenSpec or repository file, or reads proposal/design/specification text; responses expose no task descriptions, specification contents, credentials, or private documents.

Each change is associated with the discovered project name/path, canonical workspace path, main versus linked worktree kind, and branch or detached-HEAD state. Active changes are kept per workspace. Identical archived entries across worktrees of one project (same directory name and equivalent artifact/task metadata) are reported once preferring the main worktree, otherwise the lexicographically smallest canonical workspace path; archived entries with differing metadata remain separate. Changes are sorted deterministically and bounded by `MOTO_OPENSPEC_MAX_CHANGES` (default 200), `MOTO_OPENSPEC_MAX_FILE_BYTES` (default 32768 for `tasks.md`), and `MOTO_OPENSPEC_TIMEOUT_MS` (default 750ms including nested project discovery, with the nested discovery timeout clamped to the remaining deadline). Hitting a bound sets `truncated: true`. `get_openspec` logs only counts, provenance, truncation, and errors, never change names, paths, task text, or artifact contents.

### API cache and freshness

The API keeps in-memory host, project, agent, OpenSpec, system, and container caches refreshed immediately at startup and then every `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` (default 5 seconds) on separate refresh tasks so failures in one domain (including `unsupported_method` from an older collector) do not disrupt the other snapshots or endpoints. A successful refresh stores the snapshot and API receive timestamp; a failed refresh retains the last successful snapshot while marking `collector.connected = false` and recording `collector.last_error`. OpenSpec refresh reuses the existing collector socket, refresh interval, request timeout (`MOTO_COLLECTOR_REQUEST_TIMEOUT_MS`), and stale threshold (`MOTO_COLLECTOR_STALE_AFTER_SECS`) configuration; no separate API OpenSpec configuration is added. OpenSpec refresh logs only environment, change count, truncation, and error messages, never change names, paths, task text, or artifact contents.

Freshness is computed from the API's last successful receive timestamp against `MOTO_COLLECTOR_STALE_AFTER_SECS` (default 30 seconds):

- `unavailable`: no snapshot has ever been cached (`snapshot` and `snapshot_age_seconds` are null).
- `fresh`: snapshot age is less than or equal to the stale threshold.
- `stale`: snapshot age exceeds the stale threshold; the last snapshot is still returned with its provenance and collection timestamp.

A disconnected collector with a recent cached snapshot reports `collector.connected: false` with `fresh` freshness until the threshold passes, then `stale`. `snapshot_age_seconds` is the floored age since the last successful refresh. The stale threshold should be larger than the refresh interval to avoid reporting stale between normal refreshes.

### Configuration

| Variable | Default | Used by | Description |
| --- | --- | --- | --- |
| `MOTO_DEV_CENTER_REQUIRE_LOOPBACK` | `false` (production `true`) | API | Reject non-loopback bind hosts at startup when `true` |
| `MOTO_DEV_CENTER_STATIC_DIR` | unset | API | Optional absolute static SPA directory served with `index.html` fallback; symlinks/traversal rejected; unknown `/api` paths remain JSON 404 |
| `MOTO_COLLECTOR_SOCKET` | `/tmp/moto-dev-center-collector.sock` | collector, API | Unix domain socket path |
| `MOTO_COLLECTOR_SOCKET_GROUP` | unset (`0600`) | collector | Optional restricted production socket group name/GID |
| `MOTO_COLLECTOR_SOCKET_MODE` | `0660` with group / `0600` default | collector | Production socket mode; only `0660` accepted with a group |
| `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` | `5` | API | Positive refresh interval in seconds |
| `MOTO_COLLECTOR_STALE_AFTER_SECS` | `30` | API | Positive stale threshold in seconds |
| `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` | `1000` | API | Positive per-request client timeout in milliseconds |
| `MOTO_PROJECT_ROOTS` | unset | collector | Colon-separated absolute project roots; empty/unset disables discovery |
| `MOTO_GITLAB_HOSTS` | unset | collector | Comma-separated self-hosted GitLab hosts (`host` or `host:port`) |
| `MOTO_PROJECT_DISCOVERY_MAX_DEPTH` | `4` | collector | Positive maximum scan depth below each root |
| `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` | `2000` | collector | Positive maximum visited filesystem entries |
| `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` | `100` | collector | Positive maximum reported projects |
| `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` | `750` | collector | Positive total discovery time budget in milliseconds |
| `MOTO_AGENT_STATUS_DIR` | unset (disabled) | collector, Pi extension | Absolute path to restricted agent bridge directory (owner-only `0700` by default; never `/srv/pi` or repository) |
| `MOTO_AGENT_STATUS_GROUP` | unset (owner-only default) | collector, Pi extension | Optional restricted production bridge group GID (`0750` dir, `0640` records) |
| `MOTO_AGENT_STALE_AFTER_SECS` | `30` | collector | Positive heartbeat age threshold in seconds before active agents become stale |
| `MOTO_AGENT_RETENTION_SECS` | `3600` | collector | Positive record age threshold in seconds before records are omitted |
| `MOTO_AGENT_MAX_RECORDS` | `200` | collector | Positive maximum processed agent metadata files per request |
| `MOTO_AGENT_MAX_FILE_BYTES` | `4096` | collector | Positive maximum agent metadata file size in bytes |
| `MOTO_AGENT_TIMEOUT_MS` | `250` | collector | Positive agent collection time budget in milliseconds |
| `MOTO_OPENSPEC_MAX_CHANGES` | `200` | collector | Positive maximum processed OpenSpec changes per snapshot |
| `MOTO_OPENSPEC_MAX_FILE_BYTES` | `32768` | collector | Positive maximum bytes read from an OpenSpec task file |
| `MOTO_OPENSPEC_TIMEOUT_MS` | `750` | collector | Positive OpenSpec collection time budget in milliseconds, including nested project discovery |
| `MOTO_SYSTEM_MOUNTS` | `/` | collector | Colon-separated absolute disk mounts; blank disables; deduplicated in configured order |
| `MOTO_SYSTEM_SAMPLE_INTERVAL_MS` | `100` | collector | CPU counter interval, bounded 1–750ms |
| `MOTO_DOCKER_ENABLED` | `false` | collector | Strict native-host Docker opt-in; disabled performs no I/O |
| `MOTO_DOCKER_SHARED_SERVICES` | unset | collector | Exact `name=postgresql|redis|other` service mappings |
| `MOTO_DOCKER_TIMEOUT_MS` | `750` | collector | Total Docker deadline, bounded 1–1500ms |
| `MOTO_WORKSPACE_METADATA_DIR` | unset in dev (`/run/moto-dev-center-workspace` production) | publisher, collector | Absolute restricted bridge directory outside home/repositories; when set on collector, selects validated bridge mode |
| `MOTO_WORKSPACE_METADATA_GROUP` | unset (owner-only dev) | publisher, collector | Restricted bridge communication group name or numeric GID (`0750` directory/`0640` snapshot) |
| `MOTO_WORKSPACE_METADATA_OWNER_UID` | unset in dev | collector | Expected non-zero publisher UID in production group mode |
| `MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS` | `30` | collector | Publisher snapshot stale threshold derived from publisher collection/publication timestamp |
| `MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES` | `262144` | publisher, collector | Bounded snapshot size, max `1048576` |
| `MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS` | `5` | publisher | Positive bounded publisher refresh interval (1–300s) |
| `MOTO_PUBLISHER_PROJECT_ROOT` / `MOTO_PROJECT_ROOTS` | unset (`/home/<owner>/projects` production) | publisher | Explicitly configured project roots; publisher rejects bridge directory inside a root and production deploy validation requires the explicit production root |
| `MOTO_AGENT_STATUS_DIR` (publisher) | unset (disabled) | publisher, Pi extension | Optional manually provisioned owner-only metadata input for participating projects; collector production config keeps this blank |

Invalid collector configuration fails startup with a clear error, matching existing API configuration behavior.

### Production host operation (verified isolated workspace metadata deployment)

Production runs natively on the Arch host with hardened systemd API, collector, and workspace-publisher services, loopback-only API + Tailscale Serve HTTPS, restricted `/run/moto-dev-center` socket, root-owned versioned releases, and the out-of-home workspace metadata bridge. Release `0.1.0-586e48b` was upgraded successfully from retained `0.1.0-a4e1c45`; API, collector, and publisher are active and enabled. Real publisher discovery found 7 GitHub/GitLab projects and 15 linked worktrees under `/home/moto/projects`, with all workspace domains available, fresh, and not truncated. Publisher runtime isolation (UID `1000`, primary bridge GID `964`, empty supplementary groups, zero capability sets, `NoNewPrivs=1`) and Docker socket denial passed; `/run/moto-dev-center-workspace` is `0750` with `0640` snapshot files. Pi integration is active with two real agents and verified Idle -> Working -> Idle lifecycle with `0600` metadata; publisher stale at 32 seconds and automatic recovery passed. Collector isolation remains: `ProtectHome=yes`, direct project/raw Pi settings blank, read-only bridge group access, and Docker disabled. No `/home` permission/ACL or per-repository ACL changes were made. Prior native verification for release `0.1.0-a4e1c45` remains historical baseline (including legacy reboot verification); no new reboot test was claimed for `0.1.0-586e48b`. No independent external-network access test was performed or is claimed. Repository automation/quality gates never install packages, modify host permissions, mount sockets, configure Tailscale, or deploy automatically.

### Safety boundaries

The collector and API client do not execute external commands, use general network access, modify repositories/OpenSpec/Docker, access host tmux, monitor Workmux/tmux, or read Pi private content. Docker access is limited to the documented explicitly enabled native-host GET boundary and its elevated socket privilege is never delegated to the API or DevContainer. Agent monitoring reads only validated direct metadata files under the explicitly configured restricted bridge directory. OpenSpec collection reads only bounded metadata and task checkboxes from known paths inside discovered workspaces and never proposal, design, specification, or task text. It does not introduce databases or additional services. Project, OpenSpec, and agent tests use temporary fixtures and never read real host repositories, OpenSpec workspaces, or sessions. HTTP handlers never get direct filesystem, Git, host, Docker, or shell access; they only read API caches populated through the bounded collector protocol. Logs omit credentials, remote URLs, OpenSpec file contents/change names/paths, and agent record contents/workspace paths.

## Frontend/backend boundary

During development, Vite runs on port `5173` by default and proxies `/api` to `http://127.0.0.1:3000` (overridable with `MOTO_API_PROXY_TARGET`). The browser makes same-origin requests, so no CORS configuration is needed in the bootstrap.

The dashboard layout owns the persistent desktop sidebar, mobile sheet navigation, header with backend connection badge, and theme switcher. The health client in `web/src/lib/health.svelte.ts` polls `/api/health` with a request timeout, exposing `checking`, `connected`, and `unavailable`; only HTTP 200 with `status: "ok"` produces `connected`. The Overview page consumes the existing health, system, containers, projects, agents, and OpenSpec stores through the pure `web/src/lib/dashboard.ts` aggregation model and renders summary cards, Attention required immediately below the summary cards, active-development lists capped at five preview items with detail-page links and incomplete OpenSpec changes prioritized ahead of tasks-complete entries, real infrastructure metrics using the shared `UsageBar` component, and responsive independent-height card grids in a wider main container. It preserves independent loading/error/retry states, distinguishes unavailable/disabled/unsupported/not-applicable/truncated from genuine zeros, keeps working agents distinct from total agents, separates Docker states from container counts, labels container-scoped metrics and mixed provenance accurately, reuses existing in-flight guards with page-scoped start/stop polling, and exposes only navigation, Refresh all, and Retry actions without demo content. The projects client in `web/src/lib/projects.svelte.ts` polls `/api/projects` with timeout/abort and drives the Projects page's loading, empty, unavailable, disconnected, stale, truncated, and host/container provenance states; linked worktrees render under their owning project and no demo project content is shown. Container snapshots are explicitly labeled container data and never presented as host data.

The agents client in `web/src/lib/agents.svelte.ts` polls `/api/agents` with the same timeout/abort/polling and response validation approach. The Agents page is read-only and has no assignment, prompt, message, termination, or control actions. It renders loading, API failure/unavailable/retry, active-empty versus disabled/unavailable/unsupported-monitoring explanations, provenance, freshness, truncated notices, disconnected and stale banners, and an integration status panel for the Pi project status bridge and unsupported Workmux native status. Agent cards show type, session id, effective state badge (`working`/`idle`/`waiting`/`completed`/`error`/`stale`/`unknown`), reported state when stale, status timestamp, heartbeat timestamp/age, workspace path, and exact project/branch/worktree association or an explicit unassociated label. A fresh connected `idle` agent with a fresh heartbeat renders as idle; stale, disconnected, unsupported, and unknown conditions are never conflated with idle, and no demo badges or placeholder metrics are shown.

The OpenSpec client in `web/src/lib/openspec.svelte.ts` polls `/api/openspec` with the same timeout/abort/polling approach, validates response shapes, and reconstructs only the known metadata fields before exposing state to the UI. The OpenSpec page is read-only and renders loading, API failure/unavailable with retry, available-empty versus unavailable snapshot explanations, disconnected/stale/truncated notices, host/container provenance, freshness and snapshot age, and change cards with progress bars, distinct lifecycle states, artifact availability, task counts, owning project/workspace paths, main versus linked worktree kind, and branch or detached-HEAD state. `tasks_complete` is labeled as all tasks checked and not as a merged or deployed branch; archived entries are distinct; only Refresh/Retry controls are provided, with no creation, editing, task toggling, archival, merge, deployment, or demo content.

The system client in `web/src/lib/system.svelte.ts` and container client in `web/src/lib/containers.svelte.ts` use the same timeout/abort/polling pattern and strict known-field reconstruction. The Server page renders identity, CPU/load/temperature, RAM/swap and mount bars with actual values and availability. The Containers page distinguishes Docker degraded states from collector failures and renders running/stopped inventory, health, uptime, usage and classifications. Both expose provenance, collection/sample times, freshness, disconnection, staleness and truncation; only Refresh/Retry actions exist. Formatting/parser fixtures and Svelte static checks cover missing values, multi-core CPU, provenance, degraded states and read-only controls.

Project discovery, OpenSpec, agent, system, and Docker tests use temporary Git/metadata/source fixtures and mock Docker Unix sockets; they never read real host repositories, OpenSpec workspaces, Pi sessions, or a real Docker daemon.

Static SPA hosting expectations:

- Serve `web/build/` on the same origin as `/api`; the production API can serve it directly when `MOTO_DEV_CENTER_STATIC_DIR` is configured, with `index.html` fallback for client-side routes and JSON 404 for unknown `/api` paths. Alternatively a static server can serve `web/build/` and route `/api` to the backend, or configure `PUBLIC_API_BASE_URL` when hosted separately.
- Production deployment uses loopback-only API binding plus Tailscale Serve HTTPS and restricted tailnet policy; no public listener, Funnel, port forwarding, or Node.js runtime is used. See `docs/production-deployment.md`.

## Future integration seams

- **Persistence**: Add SQLx + SQLite in the backend when durable state is needed. Keep migrations and repositories behind `core`/`api` module boundaries; do not introduce Redis or PostgreSQL.
- **Collectors**: Extend the read-only collector only with explicitly scoped sources and contracts. Host/project/OpenSpec/agent/system data and native-host Docker inventory are implemented; Workmux/tmux monitoring, OpenSpec mutation, private Pi reads, and arbitrary shell/socket access remain prohibited. HTTP handlers never get direct filesystem, Git, Docker socket, or shell access.
- **Control-plane features**: Projects, Agents, OpenSpec, Server, and Containers are implemented with real read-only API-backed pages. Future domain modules/routes cover AI usage and other approved capabilities; add matching SvelteKit routes under `web/src/routes/`.
- **Authentication and deployment**: Application authentication remains deliberately deferred; production relies on loopback-only binding plus restricted Tailscale Serve/tailnet policy as the access boundary, and any exposure beyond a trusted tailnet requires authentication design first. Deployment assets under `deploy/` are explicit manual host procedures; automatic deployment remains out of scope.

## Explicit non-goals for bootstrap

- Workmux/tmux monitoring, private Pi content, GitHub/GitLab API integration, or unapproved collector sources
- Docker access outside the native-host read-only allowlist, Docker socket mounts into the API/DevContainer, or container control
- Arbitrary shell execution
- Authentication or authorization
- Automatic production deployment, reverse-proxy runtime, or host service configuration outside the explicit manual `deploy/` assets
- Redis or PostgreSQL
- Persistence, database schema, or migrations
- Automatic git commits, pushes, merges, archives, or deployments
- Installing host development tools or modifying global Workmux configuration automatically


## Workspace metadata publisher and restricted bridge

`moto-dev-center-workspace` is a shared Rust library containing the single implementation of bounded project/Git/worktree discovery, read-only OpenSpec metadata parsing, and Pi agent lifecycle metadata validation. Both `crates/collector` and the new `crates/publisher` (`moto-workspace-publisher`) depend on it, so scanning/parsing behavior is not duplicated. Existing direct collector development configuration remains unchanged when `MOTO_WORKSPACE_METADATA_DIR` is not set.

The publisher runs as the unprivileged workspace owner (production systemd `User` is the workspace owner, never root/API/collector), discovers repositories only from explicitly configured roots (production `/home/<workspace-owner>/projects`), automatically picks up new repositories on refresh, includes/deduplicates linked worktrees, classifies GitHub/GitLab/self-hosted providers, and skips build artifacts (`target`, `node_modules`, hidden dirs, symlinks). It publishes one strict schema-v1 `snapshot.json` containing publication/collection timestamps, monotonic sequence, publisher version, and independent project/OpenSpec/agent domain status (`available`/`partial`/`unavailable`), sanitized error reasons, and truncation flags. It performs only local file reads/timers/atomic writes; there is no shell, external process, network, Docker, tmux, or SSH socket access. Only the fixed snapshot name is valid; same-directory temp files are never accepted as snapshots. Output is trimmed deterministically to the configured bound and written via temp file + fsync + atomic rename with restrictive mode (`0600` owner-only dev or `0640` group mode). Publisher errors/logs omit repository paths/content, credentials, remote secrets, prompts, transcripts, and model output. Publisher systemd sandboxing uses `ProtectHome=read-only`, read-only configured project root, inaccessible `.ssh`/`.pi`/`.gnupg`/`/srv/pi`/`/run/user`/`/run/moto-dev-center`, private network, private tmp/devices, `NoNewPrivileges=yes`, `RestrictAddressFamilies=AF_UNIX`, bounded runtime/service lifecycle, and transient startup capabilities `CAP_SETGID CAP_SETPCAP` only. systemd `SupplementaryGroups=` does not remove memberships from the system group database, so the publisher does not rely on it: before reading project roots or writing snapshots it independently verifies non-root UID and primary bridge GID, calls `setgroups(0, NULL)` to clear all supplementary groups (including any inherited Docker/tmux/SSH groups), drops `CAP_SETGID`/`CAP_SETPCAP` from the bounding set, clears ambient/permitted/effective/inheritable capability sets, sets and verifies no-new-privileges, and exits non-zero without writing a snapshot if any isolation step cannot be established or verified.

The production bridge directory is `/run/moto-dev-center-workspace` (outside `/home`) with owner workspace user, dedicated group `moto-dev-center-workspace`, mode `0750`; snapshot files are `0640`. The collector receives only read access via that group (`ProtectHome=yes` retained, no repository/home bind/ACL, no raw Pi group), validates real non-symlink directory/file, ownership/group/mode, `nlink == 1`, bounded bytes, strict schema/unknown-field/timestamps, and rejects unsafe/malformed/oversized snapshots as unavailable rather than empty. When bridge mode is configured, collector project/OpenSpec/agent requests read only the validated snapshot and never fall back to direct roots/raw Pi status sources. Collector configuration rejects combining bridge mode with direct root/raw-agent settings. Freshness/staleness is computed from the publisher's published/collection timestamp (not the collector read time); collector/API responses carry additive `workspace_metadata` status (source, freshness, age, sequence/version, partial/truncated, sanitized error, per-domain states) while preserving existing endpoint fields and direct-mode compatibility. Holder/reader provenance from the publisher snapshot (`host` native, `container` dev/test) is preserved through API/UI and never rewritten to collector provenance.

Production Pi metadata is opt-in through the tracked project-scoped `.pi/extensions/moto-agent-status.ts` extension. Participating projects must include the extension and be launched with `MOTO_AGENT_STATUS_DIR` pointing to a manually provisioned restricted host metadata directory outside repositories and `/srv/pi` (owner-only `0700`/`0600` is sufficient because the publisher runs as the user); the operator configures the same input on the publisher. The collector never reads that raw directory in bridge mode. Projects not opted in remain invisible and are not claimed to have zero agents; uninstrumented Pi monitoring is reported disabled/unavailable/partial rather than fabricated empty running status. No repository automation creates host directories or modifies global Pi/Workmux configuration.

Frontend `web/src/lib/workspace-metadata.ts` validates additive status and derives distinct disabled/unavailable/stale/partial/empty/available/legacy states. Projects, the real Worktrees route (derived from projects API linked worktrees), Agents, OpenSpec, and Overview render published metadata with truthful state notices, freshness/age, partial/truncated labels, and host/container provenance; unavailable/disabled publisher data is never shown as zero counts, and control surfaces remain read-only. Tests use temporary Git/OpenSpec/agent/bridge/socket fixtures only; native-host installation/verification was performed separately and recorded in `docs/production-deployment.md`.

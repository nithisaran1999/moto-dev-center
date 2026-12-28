# Moto Dev Center

Private, self-hosted Developer Control Plane for managing projects, Git worktrees, Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources.

This repository provides a Rust/Axum API, a read-only host collector over a Unix domain socket, a SvelteKit static SPA dashboard shell, a repeatable Just-based development workflow, and a persistent DevContainer wired for host-side Workmux and Git worktrees. The collector gathers host identity and resource metrics, read-only Git project and OpenSpec metadata, restricted Pi agent lifecycle metadata, and—only in development or through a validated restricted bridge—Docker metadata. A dedicated `moto-docker-publisher` service owns the fixed read-only Docker API allowlist and writes a sanitized snapshot bridge; the API, collector, and workspace publisher never receive Docker socket access. Production packaging, hardened systemd units, secure socket access, private Tailscale Serve documentation, and verified deployment scripts live under `deploy/` and are documented in [Production deployment](docs/production-deployment.md); Workmux control and other unimplemented integrations remain future work.

## Tech stack

- Rust + Axum + Tokio, Cargo workspace
- Serde, tracing
- SQLite owner-only persistence: dedicated AI usage publisher state and dedicated API task storage (SQLx remains a future seam, not wired)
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

Verified for this change: Workmux 0.1.286, tmux 3.8a, Docker 29.10.2, and Pi 1.10.0. Main and linked worktree verification, SSH forwarding and identities, missing-container/missing-worktree failure handling, frozen dependency installation, separate workspace-scoped Pi session directories, and absence of Docker or host tmux socket mounts all passed. Workmux recognizes the workspace from the project config, but native Workmux agent status tracking is not working in this containerized architecture; the opt-in project-scoped Pi status bridge described below is the verified metadata path instead.

Required host state on Arch Linux:

- Workmux 0.1.286, tmux 3.8a, Git, Docker 29.10.2 / DevContainer orchestration, and a running host SSH agent are installed and working. Pi 1.10.0 runs inside the container.
- The repository is checked out at `/home/moto/projects/moto-dev-center` and mounted at the same absolute path in the container.
- The sibling worktree root exists at `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees`) and is owned/accessible by the host user. It is mounted at `/home/moto/projects/moto-dev-center-worktrees` in the container, and Workmux creates linked worktrees such as `/home/moto/projects/moto-dev-center-worktrees/<workspace>`.
- The host SSH agent is running and `SSH_AUTH_SOCK` is set before container creation. The socket `${SSH_AUTH_SOCK}` is bind-mounted to `/tmp/ssh-auth.sock`, `SSH_AUTH_SOCK=/tmp/ssh-auth.sock` is set in the container environment, and `ssh-add -L` works inside the container.
- `/srv/pi` exists on the host with readable shared Pi configuration and credentials; it is mounted read-only at `/srv/pi`.
- The persistent container is named `dev-moto-dev-center`.
- Workmux 0.1.286 supports the project-level schema used by `.workmux.yaml` (`main_branch`, `base_branch`, `worktree_dir`, `agent`, `panes`) and recognizes the workspace. Verify the installed host version before relying on other capabilities; native Workmux agent status tracking is not working (see below).
- Optional manual host prerequisite for agent monitoring: create a dedicated restricted runtime directory such as `/home/<user>/.local/state/moto-dev-center/agent-status` with mode `0700`, owned by the host/container user, and explicitly bind-mount it into the container at `/run/moto-dev-center/agent-status` when recreating the container (for example add `source=${localEnv:HOME}/.local/state/moto-dev-center/agent-status,target=/run/moto-dev-center/agent-status,type=bind` to the DevContainer mounts manually). Do not use `/srv/pi`, the repository, a world-accessible `/tmp` path, or automatic host/global configuration changes.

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
- Workspace lifecycle API: <http://localhost:3000/api/workspace-lifecycle>
- OpenSpec API: <http://localhost:3000/api/openspec>
- System API: <http://localhost:3000/api/system>
- Containers API: <http://localhost:3000/api/containers>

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
| `just test-bridge` | Run project-scoped Pi agent status bridge tests |
| `just deploy-check` | Syntax-check deployment scripts and run non-privileged deployment fixture tests |
| `just dev-web` | Run only the SvelteKit web server (`web/`) |
| `just smoke-dev` | Start the development stack with isolated temporary task state, verify API health, frontend reachability, and task API read/create/canonical-origin rejection checks, then stop all started processes |
| `just workspace-preview` | Start an isolated temporary fixture preview of the manual operator CLI and read-only Dashboard guidance/lifecycle |
| `just workspace-preview-verify` | Non-interactive isolated fixture verification of CLI preview/create, collector discovery, and absence of executable operation endpoints |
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

## Manual workspace creation CLI (creation-only MVP)

The Dashboard and API are read-only for workspace operations: there is no executable creation endpoint, cleanup execution endpoint, arbitrary shell command, or browser-to-host execution. On Projects and Worktrees, the Dashboard displays manual operator guidance alongside existing read-only lifecycle monitoring and cleanup readiness blockers. Cleanup remains strictly read-only preview/lifecycle evidence.

Workspace creation is a reviewed manual operator CLI run directly as the existing non-root workspace owner (never root/sudo). It requires an explicit read-only preview and fingerprint confirmation and uses fixed non-force Git arguments; no service accounts, ACLs, chown, wildcard `safe.directory`, global Git config changes, shell, fetch, Workmux, tmux, container, dependency, Pi, or agent launch occur.

Release packaging includes the reviewed binary at `/opt/moto-dev-center/current/bin/moto-workspace-operator` (via the active release symlink, covered by `SHA256SUMS` and `has_workspace_operator` in `release.json`) and does **not** put it on `PATH` or install a service/account. Invoke it by absolute path as the non-root workspace owner:

```bash
OPERATOR="/opt/moto-dev-center/current/bin/moto-workspace-operator"

# Read-only preview (prints exact path, pinned base commit, and fingerprint)
"$OPERATOR" preview \
  --project-path /canonical/path/to/project \
  --worktree-root /canonical/path/to/worktrees \
  --base-branch main \
  --new-branch feat/my-branch

# Explicit confirmation binding to the exact preview fingerprint
"$OPERATOR" create \
  --project-path /canonical/path/to/project \
  --worktree-root /canonical/path/to/worktrees \
  --base-branch main \
  --new-branch feat/my-branch \
  --expected-fingerprint PREVIEW_FINGERPRINT \
  --confirm
```

Structured outcomes are `succeeded`, `rejected`, `failed`, and `partial_failure` with manual recovery guidance and no automatic retry/deletion. Created worktrees keep normal owner Git/Workmux/DevContainer usability. The Projects/Worktrees guidance is a compact collapsed-by-default disclosure below primary discovery/tables, with full commands only inside the expandable guide. Native-host fixture acceptance uses Python 3 and the release binary explicitly: `python3 scripts/workspace-operator-native-acceptance.py --release-dir /opt/moto-dev-center/current`. See [Manual workspace operations](docs/manual-workspace-operations.md) for validation, safety boundaries, isolated fixture preview (`just workspace-preview`), packaging, and tests. Dedicated executor identity/account/ACL/safe.directory automation is deferred future work and is not implemented, activated, or claimed natively verified in this change.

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

Verified on this host with installed Workmux 0.1.286 and Pi 1.10.0: Workmux recognizes the project workspace from `.workmux.yaml`, but native Workmux agent status tracking is **not working** in this containerized architecture.

- Workmux's Pi status tracking requires a Pi extension in the agent directory that invokes `workmux register-agent` and `workmux set-window-status` from inside the Pi process. Workmux is a host tool; it is not installed in the container, and the host tmux socket is intentionally not exposed to the container.
- Pi's program-status/OSC 7501 reporting is not forwarded by tmux by default.
- No optional non-global Workmux or Pi configuration has been verified to bridge native status reporting without exposing the host tmux socket or installing Workmux in the container.
- Therefore native Workmux agent status tracking remains **unsupported/not working in this containerized architecture as currently configured**. Documentation, the collector snapshot integration status, and project automation report it as unsupported rather than presenting unverified native status as live.

### Opt-in project-scoped Pi status bridge

The repository includes a tracked project-local Pi extension at `.pi/extensions/moto-agent-status.ts`. It loads only through Pi project trust, requires no global Pi or Workmux configuration changes, and is inert unless `MOTO_AGENT_STATUS_DIR` points to an existing dedicated restricted runtime directory (mode `0700`, owner-only) that is not inside `/srv/pi` or the repository. The extension writes only minimal lifecycle metadata atomically with `0600` permissions: schema version, agent type `pi`, opaque session id, canonical workspace path, reported state, status timestamp, and heartbeat timestamp. It never reads or writes conversation transcripts, prompts, message/tool content, credentials, environment secrets, session JSONL files, or model output, and never executes shell commands, external programs, or network requests.

Verified Pi 1.10.0 lifecycle events map to states as follows: `session_start` and `agent_settled` report `idle` (`agent_end` is not treated as final idle because Pi may still retry, compact, or continue), `before_agent_start`/`agent_start` report `working`, `ui_prompt_start`/`ui_prompt_end` report `waiting` and then restore the prior active/idle state, `session_shutdown` records terminal `completed` and clears the heartbeat timer, explicit failure may record `error`, and unmapped situations report `unknown`. The heartbeat refreshes every 10 seconds while active so abrupt termination is later detected as stale by the collector rather than presented as idle or completed.

Manual opt-in steps (host/DevContainer changes remain explicit, manual actions):

1. On the host, manually create the restricted runtime directory with owner-only permissions, for example:
   ```bash
   install -d -m 700 "$HOME/.local/state/moto-dev-center/agent-status"
   ```
2. Explicitly bind-mount that host directory into `dev-moto-dev-center` at a dedicated container path such as `/run/moto-dev-center/agent-status` (same owner/UID, mode `0700`) when recreating the container. Do not mount the Docker or host tmux socket, and do not write into `/srv/pi`.
3. Opt in by setting `MOTO_AGENT_STATUS_DIR=/run/moto-dev-center/agent-status` in the container environment for Pi and for the collector (or a matching host path for a host-native collector). Repository automation does not create host directories, edit global Workmux/Pi configuration, weaken permissions, or enable the bridge by default.
4. Restart Pi sessions after changing the environment; verify metadata files appear with mode `0600` under the restricted directory and that the collector reports the Pi bridge integration as active.

In the current single-user development model, directory mode `0700` and file mode `0600` are intentional. A future separate collector service user requires a restricted group-based runtime directory design and must never make the bridge world-accessible.

Manual live verification was performed against the real restricted bridge directory and mounted project roots (no fixture or mock agent data):

- Host status directory mode `0700` and agent metadata file mode `0600` confirmed.
- A real running Pi session was detected by the dashboard through `GET /api/agents`.
- The agent was associated with the correct project (`moto-dev-center`) and linked worktree (`/home/moto/projects/moto-dev-center-worktrees/feat-agent-monitor`, branch `feat/agent-monitor`).
- Live Pi lifecycle status changes were observed updating the reported agent state.
- The manually started collector, API, and frontend services were stopped after verification.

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

The collector is a separate Rust executable (`moto-collector`) built from `crates/collector`. It reads fixed local identity/resource sources, configured Git/OpenSpec metadata, restricted agent metadata, and opt-in native-host Docker data, then serves versioned JSON over a Unix domain socket. The API polls six independent in-memory caches and exposes `GET /api/collector/status`, `GET /api/projects`, `GET /api/agents`, `GET /api/openspec`, `GET /api/system`, and `GET /api/containers`; every endpoint remains available when the collector is absent or disconnected.

Run the collector in a separate terminal while developing:

```bash
just collector
# then in another terminal:
just dev-api
curl http://127.0.0.1:3000/api/collector/status
```

Protocol and safety summary:

- Unix domain socket default `/tmp/moto-dev-center-collector.sock` (override with `MOTO_COLLECTOR_SOCKET` for both processes); development socket permissions are user-only (`0600`). Production deployment can explicitly configure a restricted group and socket mode (`0660`) with a `/run/moto-dev-center` directory (`0750`) for separate API/collector service users; the development default remains `0600` and world-accessible sockets are never allowed. See `docs/production-deployment.md` and the socket configuration variables below.
- Protocol version 1: one newline-delimited JSON request/response per connection, `get_snapshot` plus additive `get_projects`, `get_agents`, `get_openspec`, `get_system`, and `get_containers`, request limit 4096 bytes, response limit 65536 bytes, per-connection collector I/O timeout (2s default), and API request timeout (`MOTO_COLLECTOR_REQUEST_TIMEOUT_MS`, default 1000ms). Oversized domain responses are trimmed deterministically with `truncated: true`. `get_snapshot` responses remain compatible; an older collector returns `unsupported_method` for newer methods, which the API isolates to that refresh domain.
- Status freshness: `unavailable` when no snapshot has been cached, `fresh` when the snapshot age since the last successful refresh is within `MOTO_COLLECTOR_STALE_AFTER_SECS` (default 30s), and `stale` when older. Failed refreshes retain the last snapshot, mark `collector.connected = false`, and record `collector.last_error`.
- The collector does not execute shell/external commands, use general network access, modify repositories/OpenSpec/Docker, run Git helpers, access host tmux, or read private Pi content. Docker access is limited to explicitly enabled native-host, fixed read-only API GETs; the API and DevContainer never receive a Docker socket mount. Agent and OpenSpec collection remain bounded metadata-only reads, and no database or additional service is introduced.
- Invalid requests, disconnections, and timeouts are handled without crashing the collector or API.

### System resource monitoring (read-only)

System snapshots preserve hostname, OS, uptime, collection time, host/container provenance, and actual sample start/completion timestamps. CPU utilization is measured from two aggregate `/proc/stat` reads 100ms apart by default (`MOTO_SYSTEM_SAMPLE_INTERVAL_MS`, bounded 1–750ms): busy-counter delta divided by total-counter delta. Guest fields are excluded because Linux already accounts for them in user/nice time; load averages are shown separately and never treated as percentages. CPU model and logical cores come from `/proc/cpuinfo`, and load comes from `/proc/loadavg`.

RAM comes from `/proc/meminfo`: used memory is `MemTotal - MemAvailable`; swap used is `SwapTotal - SwapFree`. Disk usage uses direct `statvfs` calls for deduplicated absolute paths from `MOTO_SYSTEM_MOUNTS` (default `/`, blank disables mounts), reporting total, available, used, and percentage independently per mount. Recognized CPU thermal zones are read below `/sys/class/thermal`; unsupported sensors and failed metrics carry `unsupported`, `unavailable`, or `not_applicable` with null values rather than fake zeros. Zero swap explicitly reports no swap configured. Container-provenance metrics describe the container's view and are never labeled as actual host resources.

Manual live verification inside the DevContainer with the real collector, API, and frontend (no mock metrics) confirmed the Server and Containers pages load real API-backed data: `/api/system` reported fresh container-provenance CPU/load, RAM/swap, and root-mount usage, while CPU temperature reported `unsupported` because no supported sensor was exposed; `/api/containers` reported a fresh Docker `disabled` state with empty inventory, and no Docker socket was present or mounted. The manually started services were stopped afterwards. Native host metrics/dashboard including host provenance and CPU-temperature/availability were subsequently verified on the native host with project/Pi/Docker disabled; native-host Docker monitoring was later separately implemented and manually verified after explicit operator approval, with evidence and untested boundaries recorded in `docs/production-deployment.md`.

### Docker metadata inventory (read-only, opt-in, isolated publisher)

Docker monitoring is disabled by default and performs no socket I/O unless explicitly enabled. In production, the collector never opens the Docker socket and never joins the `docker` group: a dedicated `moto-docker-publisher` service under its own dedicated account is the only process with Docker socket access, and the collector reads only a strictly validated snapshot through the separate `/run/moto-dev-center-docker` bridge group (`0750` directory, `0640` snapshot). Development may still use the explicit collector opt-in with native host provenance; container-provenance execution reports `unsupported` without opening a socket. Direct production collector Docker enablement is rejected by deployment validation.

**Docker socket access is root-equivalent on the host even though the publisher uses only read-only application operations.** The privileged publisher is isolated from home, repositories, workspace bridge, collector socket, Pi data, `/srv/pi`, general network, and shell access, but publisher compromise or socket access can still affect the host Docker daemon and host. Production activation requires an explicit operator risk acceptance and remains disabled unless manually activated; repository automation never enables it. A generic Docker API proxy or remote gateway is explicitly not implemented.

The fixed Docker API v1.41 allowlist is exact, not prefix matching: `GET /v1.41/_ping`, `GET /v1.41/containers/json?all=1`, `GET /v1.41/containers/{validated-id}/json`, and `GET /v1.41/containers/{validated-id}/stats?stream=false&one-shot=true`. Container IDs are validated before path construction; arbitrary paths, query parameters, methods, request bodies, redirects, and request forwarding are rejected. Docker 29.10.2 reports server API 1.57 with minimum supported API 1.40, so v1.41 is supported.

Inventory includes running and stopped containers with name, image, normalized state, health, creation time, uptime, bounded port number/protocol/published host port (never host bind addresses), DevContainer boolean, exact configured shared-service kinds, explicit running/stopped counts, and optional container-scoped CPU/memory statistics. Standard `MOTO_DOCKER_SHARED_SERVICES` mappings use `name=postgresql|redis|other` without image heuristics. Environment variables, secrets, logs, arbitrary labels, mount paths/contents, and unrestricted inspect data are reduced before publication and never logged or returned. CPU uses Docker counter deltas and online CPUs (values above 100% are valid multi-core usage); memory subtracts guarded cgroup file cache and reports percentages only for positive limits. Missing or invalid metrics are `unavailable`/`not_applicable` with null values, never fabricated zeros.

Collection is bounded by a positive publish interval (1–300s, default 5s), total deadline (`MOTO_DOCKER_TIMEOUT_MS`, default 750ms, max 1500ms), 1 MiB per response body, 100 containers, 32 ports per container, four concurrent inspect/stats requests, bounded snapshot size (default 262144 bytes, max 1048576), and the existing protocol 65536-byte response cap. Publisher snapshot freshness is derived from publication timestamps and a positive stale threshold; missing, malformed, unknown-field, oversized, symlinked, hard-linked, wrong-owner/group/mode, or stale snapshots are reported truthfully as unavailable/stale rather than empty healthy data, and recovery occurs on the next valid snapshot without restart. Disabled/unsupported/unavailable Docker daemon states are successful collector snapshots; optional per-container failures degrade only that container. Automated tests use temporary mock Docker Unix sockets and temporary restricted bridge directories only, never a real daemon.

### Project discovery (read-only)

Project discovery is disabled unless explicitly configured with `MOTO_PROJECT_ROOTS` (colon-separated absolute directories, for example `/home/moto/projects`). There is no implicit default root and the whole filesystem is never scanned. Discovery runs with bounded directory depth, visited entries, project count, and total time; symlinks are not followed and resolved repository/Git metadata paths must stay inside configured roots. Truncated results report `truncated: true`.

For each discovered repository the collector reports name, canonical path, branch or detached HEAD, full HEAD commit, bounded working-tree change counts (staged, unstaged, untracked), merge-conflict status, remote provider, sanitized remote URL, and linked worktrees attached to the owning project. Linked worktrees share the repository's common Git directory and are deduplicated so they are never counted as separate projects. Git inspection uses a pure-Rust read-only library with index refresh/writes and external filters/helpers disabled; invalid or inaccessible repositories are skipped without stopping discovery.

Remote providers are classified as `github`, `gitlab`, `other`, or `unknown`. GitHub and `gitlab.com` are recognized automatically; additional self-hosted GitLab hosts are configured with `MOTO_GITLAB_HOSTS` (comma-separated `host` or `host:port`). Remote URLs are sanitized by removing credentials, userinfo, query strings, and fragments, and local/missing remotes expose no URL. Project snapshots never include repository contents, environment files, or credentials.

The Projects dashboard page consumes `GET /api/projects` and renders real API data with distinct loading, empty, unavailable, disconnected, stale, truncated, and host/container provenance states. Linked worktrees are shown under their owning project; there is no demo project data. Container-collected discovery results are clearly labeled as container data and never presented as host data.

The Worktrees page additionally consumes read-only `GET /api/workspace-lifecycle`. It presents summary counts and a compact, searchable, sortable, responsive table with expandable row details showing Git (`clean`/`dirty`/`conflicted`/`unknown`), merge, local-upstream unpushed, activity, integration branch/source, last observed activity, cleanup readiness, structured blockers, and associated task/agent context. Filters cover Git, merge, unpushed, activity (`active`/`inactive`/`potentially_abandoned`/`unknown`), and cleanup readiness. Read-only links navigate to exactly filtered Agents and Tasks views; Worktrees and Agents also accept validated canonical query deep links, and invalid/unknown targets show safe notices or empty results rather than guessed matches. `potentially_abandoned` is a 14-day heuristic, not proof. A `ready` label is only a **read-only cleanup candidate** requiring fresh complete project/agent/task context, a clean merged worktree, and no unpushed commits or blocking associations; main worktrees are not candidates. No cleanup, deletion, branch removal, merge, checkout, fetch, or agent-control action is offered. Lifecycle API errors preserve the existing project/worktree cards, while stale, disconnected, disabled, unavailable, partial, and truncated context prevents ready classification and remains visibly explained.

### Agent monitoring (read-only)

Agent monitoring is disabled by default and reads only validated metadata files written by the opt-in project-scoped Pi extension described above. It is enabled only when `MOTO_AGENT_STATUS_DIR` is explicitly configured as an absolute path to an existing restricted directory that is not a symlink. By default the directory must be owner-only (`0700`); production can explicitly configure `MOTO_AGENT_STATUS_GROUP` (numeric GID) to require a `0750` directory and direct `0640` records in that restricted group. Missing, unreadable, symlinked, or nonconforming directories are reported as the Pi bridge integration state `unavailable`; unset/blank configuration reports `disabled`; readable directories report `active`. The Workmux native integration is always reported as `unsupported` in this containerized architecture.

The collector reads only direct regular files in the configured directory (no recursion or symlink following), rejects malformed, oversized, or unknown-field records, validates schema version 1 and absolute workspace paths, and deduplicates records by agent type and session id using the newest valid heartbeat. `stale` is derived for `working`/`idle`/`waiting` records whose heartbeat is older than `MOTO_AGENT_STALE_AFTER_SECS` while preserving `reported_state`; terminal `completed`/`error` states are preserved until `MOTO_AGENT_RETENTION_SECS`; `unknown` records remain `unknown`. Records older than retention are omitted. Collection is bounded by record count, file size, and time (`MOTO_AGENT_MAX_RECORDS` default 200, `MOTO_AGENT_MAX_FILE_BYTES` default 4096, `MOTO_AGENT_TIMEOUT_MS` default 250ms), and bounds set `truncated: true`.

Each agent is associated only by exact canonical workspace-path match with discovered project main paths or linked worktree paths, attaching project name/path, linked worktree path when applicable, and branch (or null for detached HEAD). Unmatched workspace paths are reported as `unmatched` without prefix/nearby heuristics. Agents are de-duplicated and sorted deterministically; `get_agents` responses are trimmed to the protocol response limit with `truncated: true`. Agent snapshots include collection timestamp and host/container provenance and never include prompts, transcripts, credentials, or model output.

The Agents page consumes `GET /api/agents` plus the derived lifecycle endpoint and renders real API data only: loading, API failure/unavailable with retry, active-empty versus disabled/unavailable/unsupported monitoring explanations, provenance, freshness, disconnected/stale/truncated notices, and integration statuses (collapsed under expandable diagnostics). Summary counts and a compact, searchable, sortable, responsive table show expandable row details for agent type, session id, state badges (`working`, `idle`, `waiting`, `completed`, `error`, `stale`, `unknown`), reported/effective state, status and heartbeat timestamps, canonical workspace path, and exact project/branch/worktree association or an unassociated label. Lifecycle and association filters and read-only Worktrees/Tasks links preserve exact path matching. Genuinely idle fresh agents are distinguished from stale, disconnected, unsupported, and unknown conditions; **idle, stale, and unknown agents are not safe to terminate and block cleanup readiness pending manual review**. Terminal completed/error records remain distinct informational context. Lifecycle failure preserves base agent metadata without inferring cleanup impact; there are no demo metrics or agent assignment, messaging, termination, or other control actions.

The OpenSpec page consumes `GET /api/openspec` and renders real API data only: loading, request failure/unavailable with retry, empty versus unavailable snapshot explanations, host/container provenance, freshness/stale age, disconnected and truncated notices, and read-only change cards. Each card shows the change name, distinct lifecycle state (`planning`, `implementation`, `tasks_complete`, `archived`), artifact availability, completed/total task counts, an accessible progress bar, owning project and workspace paths, main versus linked worktree kind, and branch or detached-HEAD state. `tasks_complete` is labeled as all tasks checked and explicitly not as merged or deployed; archived changes are visually distinct. The page exposes only Refresh/Retry and no change creation, editing, task toggling, archival, merge, deployment, or other mutation actions, and displays no demo badges or placeholder counts.

### OpenSpec change progress (read-only)

OpenSpec tracking is enabled automatically for workspaces already returned by read-only project discovery from `MOTO_PROJECT_ROOTS`; it has no separate root configuration and no implicit filesystem scan. For each discovered project main worktree and linked worktree, the collector inspects only the fixed `openspec/changes` and `openspec/changes/archive` layout: active changes are direct child directories other than `archive`, and archived changes are direct child directories under `archive`. Files, hidden entries, symlinks, and inaccessible or malformed entries are ignored or skipped without failing other changes. The collector never invokes the OpenSpec CLI or any external command and never modifies, archives, or deletes discovered changes or their files.

Each change reports only metadata: change name, availability of proposal/design/specs/tasks artifacts, total and completed Markdown checkbox task counts from `tasks.md`, integer progress percentage, lifecycle state (`planning`, `implementation`, `tasks_complete`, or `archived`), collection timestamp, host/container provenance, and owning project/worktree association (project name/path, workspace path, main versus linked worktree, branch or detached-HEAD state). Task counts recognize unordered and ordered Markdown list checkboxes with `[ ]`, `[x]`, or `[X]`; missing, unreadable, oversized, or malformed task files safely yield zero task counts. An active change with no completed tasks is `planning`, partial completion is `implementation`, all tasks checked is `tasks_complete`, and anything under `archive` is `archived` regardless of task counts. Completed tasks and archived state do not prove a branch was merged or deployed.

Identical archived changes present in multiple worktrees of the same project are deduplicated to one entry preferring the main worktree, then the lexicographically smallest canonical workspace path; archived entries with differing metadata and active worktree changes remain separate. Collection is bounded by change count, task-file bytes, and total time (`MOTO_OPENSPEC_MAX_CHANGES` default 200, `MOTO_OPENSPEC_MAX_FILE_BYTES` default 32768, `MOTO_OPENSPEC_TIMEOUT_MS` default 750ms including nested project discovery), and hitting a bound sets `truncated: true`. `get_openspec` responses are trimmed deterministically by removing trailing changes when needed to fit the protocol response limit, and logs report only counts, provenance, and truncation state, never change names, paths, task descriptions, or artifact contents.

### Container test data versus actual host data

Every snapshot includes `environment` provenance: `host` or `container`. The collector marks execution as `container` when standard container markers are present (`/.dockerenv`, `/run/.containerenv`, or container-related cgroup entries), otherwise `host`; the API status response preserves this field. **Data collected inside the DevContainer is container test data and is never presented as actual host data.**

The production deployment runs natively on the Arch host with hardened API, collector, and workspace-publisher services and a verified isolated workspace metadata bridge; deployment assets/procedures live under `deploy/` and are documented in [docs/production-deployment.md](docs/production-deployment.md). Repository automation/quality gates never install packages, change host permissions, mount the host collector socket, enable services, configure Tailscale, or deploy. An API running inside the DevContainer cannot reach a host-native collector socket unless host infrastructure explicitly shares that path later.

### Secure production deployment

Verified native production status: release `0.1.0-586e48b` was upgraded successfully from retained `0.1.0-a4e1c45` on Arch Linux (systemd 262, glibc 2.44). API, collector, and workspace publisher are active and enabled. The publisher discovers 7 real GitHub/GitLab projects and 15 linked worktrees under `/home/moto/projects`; all workspace domains are available, fresh, and not truncated. Publisher isolation and Docker socket denial passed with UID `1000`, dedicated bridge GID `964`, empty supplementary groups, zero capabilities, and `NoNewPrivs=1`; `/run/moto-dev-center-workspace` is mode `0750` and snapshots are mode `0640`. Pi integration is active for two real opted-in agents with verified Idle -> Working -> Idle lifecycle and `0600` metadata permissions. Publisher staleness at 32 seconds and automatic recovery passed. Collector isolation is retained (`ProtectHome=yes`, direct project/raw Pi settings blank, read-only bridge access, Docker disabled), and no `/home` permission/ACL or per-repository ACL changes were made. No new reboot test was claimed for this release; earlier native reboot verification applies to the prior retained deployment. Existing loopback-only binding, tailnet-only Tailscale Serve HTTPS, restricted socket/runtime permissions, and prior native host metrics/dashboard verification remain in effect. No independent external-network access test was performed or is claimed. All in-scope workspace metadata verification is recorded in [docs/production-deployment.md](docs/production-deployment.md).

## Configuration

Backend environment variables:

| Variable | Default | Description |
| --- | --- | --- |
| `MOTO_DEV_CENTER_HOST` | `127.0.0.1` | Host interface or hostname to bind |
| `MOTO_DEV_CENTER_PORT` | `3000` | TCP port to bind (validated as `u16`) |
| `MOTO_DEV_CENTER_REQUIRE_LOOPBACK` | `false` (production `true`) | Reject non-loopback bind hosts at startup when `true` |
| `MOTO_DEV_CENTER_STATIC_DIR` | unset (API only) | Optional absolute static SPA directory served with `index.html` fallback; unknown `/api` routes return JSON 404, not SPA fallback |
| `MOTO_COLLECTOR_SOCKET` | `/tmp/moto-dev-center-collector.sock` | Collector Unix domain socket path (API and collector) |
| `MOTO_COLLECTOR_SOCKET_GROUP` | unset (development `0600`) | Optional restricted production socket group (name or non-zero GID); requires socket mode `0660` and `0750` parent directory |
| `MOTO_COLLECTOR_SOCKET_MODE` | `0660` with group; else `0600` | Production restricted group socket mode; only `0660` accepted with a configured group, invalid/unsafe modes fail startup |
| `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` | `5` | API snapshot refresh interval in seconds (must be positive) |
| `MOTO_COLLECTOR_STALE_AFTER_SECS` | `30` | API snapshot stale threshold in seconds (must be positive) |
| `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` | `1000` | API collector request timeout in milliseconds (must be positive) |
| `MOTO_TASKS_ENABLED` | `false` | API task-management opt-in. Disabled by default; production activation requires explicit operator opt-in with a dedicated owner-only state directory and a single canonical HTTPS trusted origin |
| `MOTO_TASKS_STATE_DIR` | unset/blank when disabled | API owner-only task SQLite state directory (absolute outside `/home`/`/srv/pi`/releases, mode `0700` owned by the API user; must be blank while disabled; production default when enabled `/var/lib/moto-dev-center-tasks`) |
| `MOTO_TASKS_TRUSTED_ORIGIN` | unset/blank when disabled | Single canonical browser origin trusted for task mutations (production requires `https://host[:port]` with no path/query/fragment/userinfo/wildcard/list; never derived from `Host` or `X-Forwarded-*`; task access fails closed without it) |
| `MOTO_PROJECT_ROOTS` | unset (discovery disabled) | Collector colon-separated absolute project roots (no implicit default) |
| `MOTO_GITLAB_HOSTS` | unset | Collector comma-separated self-hosted GitLab hosts (`host` or `host:port`) |
| `MOTO_PROJECT_INTEGRATION_BRANCHES` | unset | Optional publisher/direct-collector comma-separated `<absolute-project-path>=<branch>` integration overrides; validated local refs only, no fetch |
| `MOTO_PROJECT_DISCOVERY_MAX_DEPTH` | `4` | Collector maximum traversal depth below each root (positive integer) |
| `MOTO_PROJECT_DISCOVERY_MAX_ENTRIES` | `2000` | Collector maximum visited filesystem entries per discovery run (positive integer) |
| `MOTO_PROJECT_DISCOVERY_MAX_PROJECTS` | `100` | Collector maximum reported projects (positive integer) |
| `MOTO_PROJECT_DISCOVERY_TIMEOUT_MS` | `750` | Collector total discovery time budget in milliseconds (positive integer, below default API timeout) |
| `MOTO_AGENT_STATUS_DIR` | unset (agent monitoring disabled) | Collector and Pi extension restricted bridge directory (absolute path, existing owner-only `0700` directory by default, never `/srv/pi` or the repository) |
| `MOTO_AGENT_STATUS_GROUP` | unset (owner-only default) | Optional production bridge restricted group (numeric GID for Pi extension; collector also validates group mode `0750` dir / `0640` records) |
| `MOTO_AI_USAGE_DIR` | unset (local usage disabled) | Opt-in DevContainer/Pi extension local usage input directory; production fixed at `/var/lib/moto-dev-center-ai-usage-local` (`0750` owner workspace UID, group local-input GID) |
| `MOTO_AI_USAGE_GROUP` | unset (owner-only `0700`/`0600` mode) | Opt-in numeric local-input GID for `0750` directory / `0640` sanitized event files; must be an effective supplementary group |
| `MOTO_AI_USAGE_LOCAL_GROUP_GID` | unset | Host-side configurable positive numeric GID consumed by `.devcontainer/ai-usage-local/devcontainer.json`, `scripts/ai-usage-local-host-check.sh`, and `scripts/container-pi`; never hardcoded |
| `MOTO_AGENT_STALE_AFTER_SECS` | `30` | Collector heartbeat age after which active agents become stale (positive integer) |
| `MOTO_AGENT_RETENTION_SECS` | `3600` | Collector age after which agent records are omitted (positive integer) |
| `MOTO_AGENT_MAX_RECORDS` | `200` | Collector maximum processed agent metadata files per request (positive integer) |
| `MOTO_AGENT_MAX_FILE_BYTES` | `4096` | Collector maximum agent metadata file size in bytes (positive integer) |
| `MOTO_AGENT_TIMEOUT_MS` | `250` | Collector agent metadata collection time budget in milliseconds (positive integer) |
| `MOTO_OPENSPEC_MAX_CHANGES` | `200` | Collector maximum processed OpenSpec changes per snapshot (positive integer) |
| `MOTO_OPENSPEC_MAX_FILE_BYTES` | `32768` | Collector maximum bytes read from an OpenSpec `tasks.md` file (positive integer) |
| `MOTO_OPENSPEC_TIMEOUT_MS` | `750` | Collector OpenSpec collection time budget in milliseconds, including nested project discovery (positive integer) |
| `MOTO_SYSTEM_MOUNTS` | `/` | Collector colon-separated absolute disk mount paths; blank disables mounts; duplicates are removed |
| `MOTO_SYSTEM_SAMPLE_INTERVAL_MS` | `100` | CPU counter sample interval in milliseconds (1–750) |
| `MOTO_DOCKER_ENABLED` | `false` | Explicit native-host Docker opt-in (`true` or `false`); no container-provenance socket access |
| `MOTO_DOCKER_SHARED_SERVICES` | unset | Comma-separated exact `container-name=postgresql|redis|other` classifications |
| `MOTO_DOCKER_TIMEOUT_MS` | `750` | Total Docker collection deadline in milliseconds (1–1500) |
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
- `GET /api/agents` → HTTP 200 with `collector` connectivity, `freshness`, `snapshot_age_seconds`, and cached agent `snapshot` (environment provenance, integration statuses for Pi bridge/Workmux native, agent records with reported/effective states, timestamps, workspace association, `truncated`, collection timestamp); returns HTTP 200 with `connected: false`, `freshness: unavailable`, and null snapshot fields before any successful refresh, and preserves stale/disconnected/unsupported/unknown states without synthesizing live status
- `GET /api/openspec` → HTTP 200 with `collector` connectivity, `freshness` (`fresh`/`stale`/`unavailable`), `snapshot_age_seconds`, and cached OpenSpec `snapshot` (environment provenance, collection timestamp, change metadata with task counts/progress/state/artifact availability, project/worktree/branch association, archived deduplication, and `truncated`); always returns HTTP 200 with `connected: false`, `freshness: unavailable`, and null snapshot fields before any successful OpenSpec refresh, retains the last cached snapshot with the latest error when disconnected, preserves stale freshness, and never exposes task descriptions, specification contents, credentials, or private documents. OpenSpec refresh reuses the existing `MOTO_COLLECTOR_SOCKET`, refresh interval, request timeout, and stale threshold settings; an older collector returns `unsupported_method` for `get_openspec`, leaving only OpenSpec unavailable without affecting host, project, or agent endpoints.
- `GET /api/ai-usage` → HTTP 200 with four scope-separated sections (`subscriptions`, `account_usage`, `project_usage`, `integrations`), collector connectivity/freshness, bridge metadata, query echo, and explicit unavailable subscription-charge status; supports `period`, UTC `from`/`to`, and exact `provider`/`model`/`project`/`worktree`/`session` filters and returns HTTP 400 JSON errors for invalid/unknown parameters.
- `GET /api/system` → HTTP 200 with independent collector connectivity/freshness and cached system identity, sampling timestamps, CPU/RAM/swap/mount values, per-metric availability, provenance, and truncation; null snapshot before any success, cached snapshot after disconnect.
- `GET /api/containers` → HTTP 200 with independent collector connectivity/freshness and cached Docker status/inventory/ports/counts/statistics/provenance/truncation plus additive source/freshness/partial/error metadata. Docker `disabled`, `unsupported`, and `unavailable` daemon states are successful collector snapshots; missing/malformed/stale bridge snapshots are reported separately from API cache freshness; collector failures retain the prior snapshot with `connected: false`.
- Task API (disabled by default in production; explicit opt-in required; all endpoints fail closed unless enabled with a valid canonical trusted origin and validated storage):
  - `GET /api/tasks` → read-only paginated task list. Supports bounded `q` search, comma-separated `status` (`backlog`, `todo`, `in_progress`, `review`, `done`) and `priority` (`low`, `medium`, `high`, `urgent`), exact `project`/`worktree` path filters, `archived` (`exclude` default, `include`, `only`), `sort` (`created_at`, `updated_at`, `due_date`, `priority`, `title`), `order` (`asc`/`desc`), `limit` (default 50, max 200), and `offset`. Response is `{items,total,limit,offset}` with deterministic ordering and per-association resolution (`resolved`/`stale`/`missing`/`context_unavailable`). Invalid/duplicate/unknown parameters return structured HTTP 400.
  - `GET /api/tasks/{id}` → read-only single task including archived tasks and association resolution.
  - `POST /api/tasks` → create a manual task (title required; description, status default `backlog`, priority default `medium`, optional due date `YYYY-MM-DD`, project/worktree paths, and workspace-qualified OpenSpec `{name,workspace_path}` link). Returns HTTP 201 with task revision 1 and timestamps.
  - `PATCH /api/tasks/{id}` → edit mutable fields with required `expected_revision` (rejects status changes, archived tasks, unknown fields, and stale revisions with HTTP 409 plus current task state).
  - `POST /api/tasks/{id}/transition` → explicit status transition `{status,expected_revision}`; same-status transitions return HTTP 400; archived tasks conflict until restored.
  - `POST /api/tasks/{id}/archive` and `POST /api/tasks/{id}/restore` → reversible soft archive/restore with `expected_revision`; archive records `archived_at_unix_ms`, restore preserves prior status; no hard-delete or automatic purge exists (archived tasks retained indefinitely).
  - All mutation endpoints require exactly one `Origin` header exactly matching the configured canonical trusted origin and `Content-Type: application/json` (optional charset); missing/`null`/malformed/multiple/mismatched origins return HTTP 403 before body parsing/mutation and non-JSON returns HTTP 415. `Host`, `X-Forwarded-Host`, `X-Forwarded-Proto`, `Forwarded`, and other headers are never used to derive trust. No permissive CORS headers/preflight are emitted. GET/HEAD routes are strictly read-only and no task state changes via query strings.
  - Task errors are structured JSON (`{"error":{"code","message","field?","...":...},"current":...}`) with safe codes/messages: disabled/configuration/origin/storage errors (503), validation (400), origin rejected (403), not found (404), revision/state conflict (409), payload too large (413), content type rejected (415). No task descriptions, SQL, DB paths, or credentials are logged.
  - Tasks are stored in a dedicated owner-only SQLite database (`tasks.sqlite3`, schema version via `PRAGMA user_version`, transactional migrations, optimistic revision concurrency) separate from AI usage storage. Project/worktree associations use canonical discovered paths and OpenSpec links use `(name, workspace_path)`; references are validated against current snapshots at write time and later reported stale/missing without modifying tasks/repositories/OpenSpec. Task details show existing project/worktree, agent, OpenSpec, and project/worktree-level locally observed AI usage context read-only; there is no task-level token attribution.
  - MVP trust model: single-operator deployment with no users/sessions/roles/ownership or implicit identity/multi-user authorization. Origin/Content-Type checks provide CSRF protection, **not authentication**; any client allowed by the private network and able to send the configured Origin can mutate tasks. Production activation requires confirming a restrictive Tailnet access policy and localized single-operator trust assumptions; loopback binding and tailnet-only Tailscale Serve boundaries are preserved. See `docs/production-deployment.md`.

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
.pi/extensions/# Project-level Pi extensions including the opt-in agent status bridge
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

`just build` writes the frontend static site to `web/build/`. In production the API can serve it directly from `MOTO_DEV_CENTER_STATIC_DIR` on the same origin with `index.html` fallback for client-side routes while preserving `/api` routes and JSON 404 for unknown API paths (see `web/build/` and `docs/production-deployment.md`). Alternatively serve the SPA from another static server and route `/api` to the backend on the same origin; if the API is hosted on a different origin, set `PUBLIC_API_BASE_URL` before running `just build` so it is inlined into the static assets. No Node.js runtime is required to serve production assets.

## Dashboard notes

- Navigation: Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, Settings.
- Themes: dark, light, and system (persisted and synced with OS preference).
- Backend status: driven by the real health endpoint; shows connected, checking, or unavailable.
- Overview page: a compact, read-only daily workspace backed by existing real APIs and shared stores/parsers (`/api/health`, `/api/system`, `/api/containers`, `/api/projects`, `/api/agents`, `/api/openspec`, `/api/tasks`, `/api/ai-usage`). It prioritizes **Daily Focus** (tasks in progress, awaiting review, overdue, and due within seven calendar days, derived from one bounded task request with explicit partial/disabled/error states), then **Active Development** (branch-first worktrees prioritizing conflicted/dirty/active entries, clearly distinguished working/idle/stale agents, and OpenSpec changes grouped by canonical project identity plus change name for truthful totals, with separate workspace-occurrence/unique-workspace counts and visible divergent worktree progress while preserving workspace-qualified branch/worktree identities), followed by **AI Usage** (OpenCode Go Plus and ChatGPT/Codex account-wide limits, remaining allowance, reset countdowns, and a separately labeled local observed scope that is never summed) and **Infrastructure** (compact CPU/RAM/swap/disk bars, containers, service health for backend/collector/Docker, and genuine warnings without a redundant all-clear card; intentionally disabled integrations are informational inline states, not warnings). It uses existing shared components, preserves light/dark/system themes, provenance, freshness, unavailable/disabled/unsupported/partial/stale/truncated distinctions, independent loading/error/retry states, accessible headings/progress bars/focus styles, responsive layouts, one request per source with in-flight guards and page-scoped polling, and only navigation/Refresh/Retry controls with no demo data or mutations.
- Projects page: reads the real `GET /api/projects` endpoint and shows loading, empty, unavailable, disconnected, stale-age, truncated, and host/container provenance states with linked worktrees nested under projects; no demo badge or placeholder projects.
- Tasks page: API-backed single-operator Kanban (Backlog, Todo, In Progress, Review, Done) and list views with search, filters (status, priority, project, worktree, archived), sorting, pagination, quick creation, task details/edit, accessible explicit keyboard/screen-reader status controls, archive/restore with accessible confirmation dialogs, non-optimistic revision updates with one global success/error/warning/info toast per explicit mutation/conflict outcome (no polling toast spam), conflict draft preservation, and explicit conflict/loading/error/empty/disabled/configuration states. Task details show read-only project/worktree, related agent, linked OpenSpec progress, and project/worktree-level locally observed AI usage context with existing provenance/freshness/degraded labels; no task-level token attribution, no agent/OpenSpec/repository mutation or execution controls, no demo data, and no login/profile/owner/assignee/multi-user controls.
- Agents page: reads the real `GET /api/agents` endpoint and shows loading, unavailable/error, active-empty versus disabled/unavailable/unsupported monitoring, disconnected, stale, truncated, provenance, integration status, and agent state/association cards; read-only with no demo content or control actions.
- OpenSpec page: reads the real `GET /api/openspec` endpoint and shows loading, unavailable/error, empty, disconnected, stale, truncated, and provenance states with progress bars, lifecycle states, task counts, artifact availability, and project/worktree/branch associations; read-only with no demo data, merge claims, or mutation actions.
- AI Usage page: reads `GET /api/ai-usage` and renders four sections — Subscriptions (OpenCode Go Plus/ChatGPT Plus windows, used/remaining percentages, reset countdowns, freshness/connection), Account Usage (account-wide daily tokens/provider-model/requests/cache/reported costs where supported with unsupported fields explicit), Project Usage (locally observed Pi projects/worktrees/sessions/models with filters/summaries/charts), and Integrations (enabled/disabled, last sync, backoff, unsupported/unavailable, sanitized errors). Account and local scopes are never summed; no demo data or credential/PII content.
- Server page: reads `GET /api/system` and renders host/container-scoped identity, CPU/load/temperature, RAM/swap, and configured-disk usage bars with numeric labels, sampling timestamps, metric availability, and all cache/provenance states; no demo metrics.
- Containers page: reads `GET /api/containers` and distinguishes Docker disabled/unsupported/unavailable/available-empty states from collector failures, then renders real running/stopped inventory, explicit counts, ports, health, uptime, container-scoped CPU/memory, bridge freshness/partial/stale states, and DevContainer/PostgreSQL/Redis/other badges. Only Refresh/Retry actions; no logs, environment, mounts, secrets, bind addresses, or container controls.
- Manual live verification of the Overview dashboard with the real collector, API, and frontend used `MOTO_PROJECT_ROOTS=/home/moto/projects`, the configured `/run/moto-dev-center/agent-status` Pi bridge, and Docker monitoring disabled inside the container. All six API endpoints returned fresh connected data (1 project with 7 linked worktrees, 4 agents with the Pi bridge active, 16 OpenSpec changes with 10 active, real container-scoped system metrics, Docker `disabled`), and the dashboard aggregation produced the expected summary, capped previews, warnings, and provenance states with no demo content. The manually started collector, API, and frontend were stopped afterwards.
- Settings placeholder content remains visibly marked as **Demo data**; the Tasks route uses only real task API data and states.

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
- extend the collector with arbitrary shell execution, OpenSpec CLI invocation, external Git/helper command invocation, general network access, repository/OpenSpec/Docker mutation, host tmux access, Workmux/tmux monitoring, or Pi transcript/prompt/credential/model-output reads
- let task management execute shells, mutate Git/worktrees, control Docker, execute/assign agents, modify OpenSpec files/checkboxes, read repositories/Pi private content, share AI usage storage, or attribute token usage to individual tasks; task writes are enabled only by explicit production opt-in with canonical Origin/JSON protection and only touch the dedicated API task database
- introduce implicit user identity, login/sessions, roles, task owners/assignees, or multi-user authorization claims; CSRF protection is not authentication and the task MVP is single-operator only
- allow Docker access outside the dedicated fixed GET publisher/bridge boundary, expose Docker environment/secrets/logs/mounts/bind addresses, implement container controls or a generic proxy/gateway, or add authentication/automatic production deployment (the `deploy/` scripts are explicit manual operator actions); production units grant Docker socket/group access only to the dedicated Docker publisher when explicitly activated
- introduce Redis or PostgreSQL
- modify infrastructure outside the repository

Do not commit secrets, credentials, tokens, private configuration, or agent session data. Do not commit, push, merge, archive, or deploy automatically unless explicitly requested.

## Task management (disabled by default in production, explicit opt-in)

Task management stores manually managed development tasks in a dedicated API-owned SQLite database separate from OpenSpec checkbox tasks and AI usage storage. Production install/upgrade keeps `MOTO_TASKS_ENABLED=false`, blank trusted origin/state path, and no API task state-directory write directive. An operator explicitly activates it with a single canonical HTTPS origin and confirms a restrictive Tailnet policy plus localized single-operator trust assumptions:

```bash
sudo deploy/scripts/deploy-production.sh configure \
  --enable-tasks --tasks-trusted-origin https://<tailnet-host>.<tailnet>.ts.net \
  --accept-single-operator-tailnet-trust
sudo deploy/scripts/deploy-production.sh configure --disable-tasks
```

When enabled, only the API service gets owner-only write access to `/var/lib/moto-dev-center-tasks` (`0700` directory, `0600` files) through a conditional `StateDirectory` directive; collector/workspace publisher/Docker publisher/AI usage publisher never receive task state access. Canonical-origin/JSON mutation checks provide CSRF protection, not authentication; the MVP has no implicit user identity or multi-user authorization claims. Task data is preserved across disablement, upgrade, rollback, uninstall, and failed configuration rollback unless an operator explicitly removes it manually after the documented backup/restore procedure.

## Authenticated web jobs (disabled by default; explicit manual opt-in)

The API includes a **disabled-by-default** authenticated single-operator job boundary (`MOTO_JOBS_ENABLED=false` by default; activation requires an explicit operator `deploy-production.sh configure --enable-jobs ...` command with a root-owned `0600` Argon2id PHC file, canonical HTTPS origin, canonical worktree root, and Tailnet/single-operator trust acceptance; no default configuration or repository check activates it). It implements fail-closed configuration, a dedicated owner-only SQLite database (`jobs.sqlite3`, `0700` dir/`0600` files, separate from `tasks.sqlite3` and AI usage storage), Argon2id passphrase verification with bounded concurrency/memory/timeout, login throttling, `__Host-` prefixed `HttpOnly; Secure; SameSite=Strict` session cookies, idle/absolute expiry, session rotation/logout, session-bound CSRF, canonical-Origin/JSON guards, and tamper-evident (not tamper-proof) sanitized audit events. Bounded `fix_bug`/`refactor` intake, explicit lifecycle transitions, step-up reauthorization, digest-bound approval, side-effect-free manual handoff reads, explicit operator-reported handoff outcomes, and a session-gated `/jobs` Dashboard view are implemented behind the same disabled-by-default gate. No native activation, CLI preview/confirmation execution, automatic workspace creation, or agent launch is performed by the API or UI.

**Architecture decision:** application-managed single-operator authentication is the MVP authenticator. Trusted IdP (OIDC/SSO) integration and Tailscale identity/WhoIs/forwarded identity headers are **rejected as authenticators** for the MVP; Tailnet ACL plus loopback-only API binding and tailnet-only Tailscale Serve remain a network boundary only, and canonical-Origin/Content-Type/CSRF checks are CSRF protections, **not authentication**. Explicit login is required even through Tailscale Serve and even on direct loopback requests; `Host`, `X-Forwarded-*`, `Forwarded`, `Tailscale-User-Login`, and `X-Forwarded-User` never authenticate or elevate privileges. No WhoIs/IdP, multi-user identity, roles, or second-user separation of duties is claimed. A local root/owner process on the host can still reach the loopback API; this inherent limitation is documented, not solved by granting the API new socket privileges.

**Operator passphrase provisioning, rotation, and revocation (manual):** generate a high-entropy passphrase (>= 80 bits) and pre-hash it outside the API with Argon2id PHC (`argon2id$v=19$m=65536,t=3,p=1$<salt>$<hash>`; memory 32..256 MiB, iterations 1..10, parallelism 1..4, salt >= 16 bytes, hash >= 32 bytes). Store only the PHC string in root-owned `0640` `api.env` or an API-user-owned `0600` secret file; plaintext or over-budget hashes are rejected fail-closed. To rotate, generate a new hash in a root-owned `0600` file and run `deploy-production.sh configure --rotate-jobs-credential --jobs-credential-file <file>` (which replaces only the managed hash without exposing it in argv/logs and restarts only the API): sessions bound to the previous credential hash are revoked automatically. Logout revokes one session; fresh login rotates and invalidates earlier sessions; emergency revocation is a documented manual deletion of `sessions` rows in the API-owned database with the API stopped. Destroy superseded secret material after rotation. `MOTO_JOBS_ARGON2_MAX_CONCURRENCY` (default 2, max 4), `MOTO_JOBS_ARGON2_MAX_MEMORY_KIB` (default 65536), and `MOTO_JOBS_ARGON2_TIMEOUT_MS` (default 2000) bound verification resources; saturated attempts receive a uniform `429` without creating a session. Release manifests now derive `job_schema_version` from the Jobs store schema constant and deployment validates live `jobs.sqlite3` schema compatibility read-only as the API owner before any release activation or mutation, refusing missing or incompatible metadata even when Jobs is disabled while preserving legacy releases when no Jobs database exists. Owner-safe online backup and isolated restore use the hash-pinned `scripts/dr-backup-verify.py` reviewed copy (`2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`) in the new `dr-review-jobs-v1` directory without overwriting earlier reviewed copies; root never opens live databases and no credentials or job instructions are printed. The full manual activation/disablement, compatible fallback release retention, owner-only database permissions, session revocation, backup/restore, and upgrade/rollback runbook is in [Production deployment](docs/production-deployment.md). No production activation, native CLI preview/confirmation, or agent launch is performed by repository automation.

## Documentation

- [Architecture](docs/architecture.md)
- [Production deployment](docs/production-deployment.md)
- [Agent guidance](AGENTS.md)


## Workspace metadata publisher and bridge

The production workspace publisher is a separate unprivileged Rust binary (`moto-workspace-publisher`) that runs as the workspace owner and reuses the shared read-only discovery/Git/OpenSpec/agent collection library with the collector. It publishes bounded schema-v1 metadata snapshots for explicitly configured roots (production `/home/moto/projects`) to a dedicated out-of-home restricted bridge (`/run/moto-dev-center-workspace`, dedicated group, publisher writes `0640`, collector reads only). New repositories and linked worktrees are discovered automatically; GitHub/GitLab/self-hosted and personal/company projects are unified; build artifacts (`target`, `node_modules`), symlinks, credentials, source contents, Pi transcripts/configuration, and unknown snapshot fields are excluded.

Development direct mode remains compatible: without `MOTO_WORKSPACE_METADATA_DIR`, the collector keeps existing direct root/agent-status behavior. In production bridge mode the collector reads only validated publisher snapshots, preserves `ProtectHome=yes`, never reads repositories or the raw Pi directory, derives freshness from publisher collection timestamps (supporting disabled/unavailable/stale/partial/truncated states without false zeros), and keeps Docker monitoring disabled. The API exposes additive `workspace_metadata` status while preserving existing endpoint contracts; Projects, Worktrees, Agents, OpenSpec, and Overview render real published metadata and clearly distinguish publisher/collector states and host/container provenance.

Pi metadata remains opt-in per project: participating projects include `.pi/extensions/moto-agent-status.ts` and configure a manually provisioned restricted `MOTO_AGENT_STATUS_DIR`; the publisher reads that directory and publishes minimal lifecycle metadata. Non-participating projects are not claimed to have zero agents, uninstrumented Pi monitoring is not presented as live activity, and no global Pi/Workmux configuration or host directories are created automatically.

Development commands remain `just dev`, `just collector`, `just smoke-dev`, `just check`, and `just build`; run the publisher locally with `cargo run -p moto-dev-center-publisher` after pointing `MOTO_PROJECT_ROOTS` and `MOTO_WORKSPACE_METADATA_DIR` at temporary directories. Production packaging includes `bin/moto-workspace-publisher`, `publisher.env.example`, and the hardened publisher systemd unit; deployment/upgrade/rollback validation is covered by `just deploy-check`. Native-host installation/verification is intentionally not executed by repository automation and was performed separately; verified results are recorded in `docs/production-deployment.md`.

## Hybrid AI usage monitoring (opt-in, disabled by default)

AI usage is implemented as a dedicated unprivileged `moto-ai-usage-publisher` service/binary (`crates/ai-usage-publisher`) with independent provider adapters, a dedicated restricted bridge `/run/moto-dev-center-ai-usage/`, and a read-only four-section API/dashboard. Provider integrations and local Pi usage remain disabled until explicitly enabled by an operator; no real credentials are committed or accessed by repository checks.

- **Accounting scopes are never summed**: `subscriptions` expose provider limit windows/reset times; `account_usage` exposes provider-reported account-wide daily usage; `project_usage` exposes locally observed Pi project/worktree/session usage; `integrations` expose enablement, last sync, freshness, backoff, and supported/unsupported capabilities. Overlapping account and local data are never combined into a total.
- **OpenCode Go/Go Plus adapter**: uses only official `GET https://opencode.ai/inference/go/v1/usage` (rolling 5-hour, weekly, monthly meters with status/percent/resetsAt) and `GET https://opencode.ai/console/api/v2/usage/export?range=7d|30d|90d` CSV (daily provider/model requests, input/output/cache-read/cache-write-5m/1h tokens, report cost). Requires a dedicated restricted credential with Usage Read (service-account key preferred), stored in a root-only `0700` source directory/file (`0640 root:moto-dev-center-ai-usage-creds` or `0400 root`) and delivered by systemd `LoadCredential` to the publisher's `$CREDENTIALS_DIRECTORY/opencode-api-key` runtime ID (env records the ID; absolute paths are explicit dev fixtures only); 401/403/429 (Retry-After)/503 and malformed/redirected/oversized responses are sanitized; overlapping/repeated imports upsert and replace updated daily totals idempotently; member emails/names are never published.
- **ChatGPT/Codex App Server adapter**: uses only the official Codex App Server JSON-RPC stdio protocol with `initialize`/`initialized` and read-only allowlist `account/read`, `account/rateLimits/read`, `account/usage/read`. It parses returned rate-limit buckets (`usedPercent`, `windowDurationMins`, `resetsAt`, optional plan) and nullable account summary/daily token buckets; API-key/Bedrock auth or missing methods are reported unsupported; no generic RPC proxy, turns, tools, login/logout, reset-credit consumption, Platform billing API, web scraping, or private backend endpoints are used. Requires an isolated dedicated Codex home/auth and configured Codex binary; missing binary/version/auth failures are sanitized.
- **Local Pi scope**: the tracked project-scoped `.pi/extensions/moto-agent-status.ts` extension keeps lifecycle status schema v1 unchanged and emits minimal local usage events only when `MOTO_AI_USAGE_DIR` is configured. Verified Pi 1.10.0 events (`turn_end`, `session_compact`, `session_tree`) supply allowlisted metadata only (no prompts/responses/summaries/tool arguments/transcripts/credentials/session files); owner-only `0700`/`0600` default mode is preserved, and optional production restricted group mode (`0750` directory, `0640` files via `MOTO_AI_USAGE_GROUP`) lets the dedicated publisher read sanitized events without home-directory access. Cache warming and extension-only `pi.appendUsage` entries are not captured because no verified extension event exposes them without reading private session entries.
- **Opt-in DevContainer local Pi integration**: default `.devcontainer/devcontainer.json` stays disabled. The named opt-in `.devcontainer/ai-usage-local/devcontainer.json` bind-mounts `/var/lib/moto-dev-center-ai-usage-local` read-write at the identical absolute path, supplies the host local-input GID through `--group-add=${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}` and `MOTO_AI_USAGE_GROUP`, sets `MOTO_AI_USAGE_DIR`, and preserves workspace/worktree/SSH/Pi-status mounts and UID mapping without mounting provider credentials, publisher SQLite state, or isolated Codex auth. Host preflight `scripts/ai-usage-local-host-check.sh`, launcher `scripts/container-pi`, Pi startup `scripts/pi-workspace.sh`, `scripts/workspace-verify.sh`, and `scripts/ai-usage-local-verify.sh` verify effective UID/groups, mount isolation, `0750` directory, and sanitized `0640` event permissions. No host-specific GID is committed; manual provisioning and rebuild instructions are in [docs/production-deployment.md](docs/production-deployment.md#opt-in-devcontainer-integration-local-pi-input-only).
- **Persistence and bridge**: publisher stores scope-separated data in owner-only SQLite (`/var/lib/moto-dev-center-ai-usage`, `0700` dir/`0600` files, schema-versioned, fail-closed) with deduplication, idempotent upserts, configured retention (default 90 days, 1..3650), bounded response/snapshot sizes, independent provider freshness/errors, and atomic schema-v1 publication to `/run/moto-dev-center-ai-usage/snapshot.json` (`0750`/`0640` production group `moto-dev-center-ai-usage`). Collector reads only the validated dedicated bridge via `MOTO_AI_USAGE_METADATA_DIR`; it never accesses credentials, isolated Codex auth, raw provider/Pi directories, home directories, or transcripts, and preserves `ProtectHome=yes` and Docker isolation. Workspace metadata publisher/bridge behavior is unchanged.
- **Deployment**: dedicated non-root `moto-dev-center-ai-usage-publisher.service` (primary group `moto-dev-center-ai-usage`, supplementary restricted local-input (`moto-dev-center-ai-usage-local`)/workspace-snapshot/credential (`moto-dev-center-ai-usage-creds`) groups, `StateDirectory`, `RuntimeDirectory`, no capabilities, `ProtectHome=yes`, no Docker/tmux/SSH/collector socket access, fixed official provider egress families). `deploy-production.sh configure --enable-ai-usage-opencode|chatgpt|local` / `--disable-...` explicitly opts in/out after manually provisioning restricted credentials/isolated Codex auth/local Pi input; all integrations default disabled. Configuration applies effective changes to the running publisher automatically (restarting active publisher when needed, skipping unchanged configuration, stopping/disabling it when the final integration is disabled, verifying saved vs live NUL-delimited `/proc/<MainPID>/environ` with bounded MainPID/startup retries and systemd EnvironmentFile comparison semantics, and transactionally rolling back only modified env/unit/service artifacts while reporting rollback failures and leaving unrelated API/collector/workspace/Docker services untouched); local Pi production input uses dedicated non-home `/var/lib/moto-dev-center-ai-usage-local` (`0750` workspace owner + `moto-dev-center-ai-usage-local`, files `0640`, root-owned traversable ancestors, no `/home` permission or ACL changes). Packaging includes `bin/moto-ai-usage-publisher`; rollback to releases without it disables the service safely while preserving state/credentials and existing workspace/Docker/system monitoring. Manual authenticated provider and native-host verification remain separate operator-approved procedures documented in `docs/production-deployment.md`; the completed RC3 native results, fixed native deployment issues, and untested boundaries are recorded there.

## Docker metadata publisher and restricted bridge

`moto-docker-publisher` is a dedicated service running under its own non-root system account with the dedicated Docker bridge group and systemd-only supplementary `docker` group access; the API, collector, and workspace publisher never receive Docker socket or `docker` group access. `crates/docker` provides the shared fixed read-only v1.41 client and strict bridge validation/atomic publication used by both collector and publisher. The publisher's exact allowlist rejects redirects, arbitrary paths/queries, request forwarding, mutations, and shell/network access; it writes only sanitized schema-v1 snapshots atomically (`0750` directory, `0640` snapshot) to `/run/moto-dev-center-docker` after deterministic bounding. The collector bridge mode has no socket I/O, preserves publisher host provenance, exposes additive `docker_metadata` source/freshness/age/partial/truncated/error state, preserves stale inventory with stale labeling, and never affects workspace/Pi bridge behavior.

Production Docker monitoring stays disabled by default (`MOTO_DOCKER_METADATA_DIR=` blank, publisher unit disabled/inactive, no Docker bridge group on collector). Activation requires explicit `deploy-production.sh configure --enable-docker-monitoring --accept-docker-socket-risk` after operator risk review; disablement uses `configure --disable-docker-monitoring`. **Docker socket access remains root-equivalent even with read-only application behavior.** The publisher adds systemd sandboxing, fixed operations, and data minimization, but does not reduce OS-level socket privilege; compromise can still threaten the Docker daemon and host. Alternatives—keeping monitoring disabled, granting socket access to API/collector/workspace publisher, or using a generic Docker proxy/gateway—are documented and rejected. Repository automation does not perform native Docker activation/verification; separate explicit operator-approved native verification was performed on Arch Linux and recorded in `docs/production-deployment.md` (including that native Docker daemon shutdown, host reboot, and full native release rollback were not tested). Tests use mock Docker sockets and temporary bridge fixtures only.

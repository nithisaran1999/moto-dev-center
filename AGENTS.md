# Agent Guidelines

This repository is Moto Dev Center, a private self-hosted Developer Control Plane. It is a modular monolith with a Rust/Axum backend and a SvelteKit static SPA frontend.

## Repository structure

- `crates/core` — shared domain contracts and service metadata
- `crates/api` — HTTP interface, configuration, logging, graceful shutdown, tests
- `crates/collector` — read-only host collector library and `moto-collector` executable (fixed identity/resource reads, configured-root Git/OpenSpec metadata, restricted agent metadata, and explicitly enabled native-host Docker inventory; no shell/external commands, host tmux, mutations, sensitive Docker data, or private Pi reads)
- `web/` — SvelteKit + Svelte 5 + TypeScript SPA (Bun-managed)
- `docs/` — architecture and project documentation
- `openspec/` — OpenSpec configuration, main specs, and in-flight changes
- `.agents/skills/` — project-level OpenSpec skills (tracked in Git)
- `.pi/prompts/` — project-level Pi prompt templates (tracked in Git)
- `.pi/extensions/` — project-level Pi extensions including the opt-in agent status bridge (tracked in Git)
- `.devcontainer/` — persistent project DevContainer configuration
- `.workmux.yaml` — project-level Workmux worktree and agent launch configuration
- `scripts/` — workspace verification, worktree validation, Pi profile/launch, host launcher, and smoke-test helpers
- `deploy/` — hardened systemd unit/env templates, Tailscale policy example, release packaging, least-privilege access helper, and explicit manual production deployment/verification scripts
- `justfile` — canonical development workflow commands

## Host and container responsibilities

- **Host (Arch Linux)**: Workmux, tmux, Git worktree orchestration, Docker/DevContainer orchestration, SSH agent, host `/srv/pi` shared Pi configuration, the sibling worktree root at `/home/moto/projects/moto-dev-center-worktrees` (configured as `../moto-dev-center-worktrees`), and the native production runtime for the read-only collector/API services (systemd, Tailscale Serve, explicit service accounts/groups, narrow permissions) as explicit manual prerequisites documented in `docs/production-deployment.md`.
- **Container (`dev-moto-dev-center`)**: Rust with rustfmt/clippy, Bun/Node, Just, Git CLI, OpenSpec, Pi, SQLite, and the project workspace. The container is persistent and reused by all linked worktrees. Verified versions: Workmux 0.1.286, tmux 3.8a, Docker 29.10.2 on the host, and Pi 1.10.0 in the container. Collector runs inside the container are development/test runs and report `environment: "container"`; never present that data as actual host data.
- The main repository (`/home/moto/projects/moto-dev-center`) and sibling worktree root (`/home/moto/projects/moto-dev-center-worktrees`) must be mounted at identical absolute host/container paths; linked worktrees are created under `/home/moto/projects/moto-dev-center-worktrees/<workspace>`. Do not introduce per-worktree containers or Docker-in-Docker.
- The host SSH agent socket is bind-mounted from `${localEnv:SSH_AUTH_SOCK}` to `/tmp/ssh-auth.sock`, and container environment `SSH_AUTH_SOCK=/tmp/ssh-auth.sock` is set so VS Code and host `docker exec` panes inherit forwarding. No private keys or `~/.ssh` are mounted.
- `/srv/pi` is mounted read-only. Never write to, replace, or copy back into shared Pi configuration or credentials. A container-local writable Pi profile is derived from it without overwriting the source.
- Pi sessions are stored outside `/srv/pi` and the repository, partitioned by canonical absolute workspace path. Do not share session directories between workspaces or commit session data.
- Project `.agents/skills/` and `.pi/prompts/` must remain discoverable in every worktree; do not hide them with shared Pi configuration.
- Host configuration is an **explicit prerequisite** and is not verified by repository automation. Never install development tools on the host, and never modify global Workmux configuration automatically. Agent monitoring additionally requires a manually provisioned restricted host runtime directory (mode `0700`) explicitly bind-mounted into the container (for example at `/run/moto-dev-center/agent-status`) with `MOTO_AGENT_STATUS_DIR` configured for Pi and the collector; never create host directories automatically, use `/srv/pi` or the repository for metadata, or make the directory world-accessible.

## Boundaries and safety rules

- Keep the architecture a modular monolith; do not introduce microservices or a message broker.
- Do not add Redis or PostgreSQL. SQLx + SQLite is the intended future persistence stack, not yet initialized.
- The collector is limited to read-only fixed identity/resource sources, configured absolute disk mounts and project roots, bounded metadata-only OpenSpec/agent reads, and the explicitly enabled native-host Docker v1.41 GET allowlist (ping, list, inspect, one-shot stats). Docker is disabled by default and forbidden with container provenance; production uses only `/var/run/docker.sock` with no TCP/arbitrary socket override. Docker socket access itself grants elevated host privileges: enable it only through an explicit manual host decision. Never expose environment variables, secrets, logs, arbitrary labels, mount paths/contents, or implement start/stop/restart/exec/delete. Do not add shell/external commands, general network access, repository/OpenSpec/Docker mutation, host tmux access, Workmux/tmux monitoring, or Pi private-content reads. OpenSpec restrictions remain unchanged.
- The collector socket's development default remains `0600` user-only. Production deployment explicitly opts into restricted group access using a `/run/moto-dev-center` directory (`0750`) and socket (`0660`) owned by the collector service user and `moto-dev-center-collector` group (collector + API only). Never make the socket world-accessible or weaken the development default; see `docs/production-deployment.md`.
- Never present container-collected data as actual host data; preserve `environment` provenance (`host` or `container`) in snapshots and API status responses.
- Do not mount the Docker socket or host tmux socket into the DevContainer. Do not require Docker access inside the container.
- Do not add authentication or automatic production deployment. Production deployment assets under `deploy/` are explicit manual operator scripts (validate/install/upgrade/status/verify/rollback/uninstall) that must never run automatically from repository checks or application startup, never install host packages, and never modify host permissions, services, or Tailscale without explicit operator invocation/approval.
- Do not modify infrastructure outside this repository. Repository automation must not create host paths, edit global Workmux configuration, or install host packages; those are documented manual host prerequisites.
- Do not commit secrets, credentials, tokens, private configuration, `.env` files, keys, shared Pi configuration, Pi sessions, worktree runtime data, or agent session/runtime data.
- Do not execute destructive Git commands (`git reset --hard`, `git clean -fdx`, forced worktree removal, or automatic branch deletion).
- Do not perform `git commit`, `git push`, merge, archive OpenSpec changes, or deploy automatically. Only do so when explicitly requested.
- Host prerequisites and Workmux schema compatibility were verified manually for this change (Workmux 0.1.286, tmux 3.8a, Docker 29.10.2, Pi 1.10.0) and remain explicit prerequisites. Verified native production deployment status: release `0.1.0-a4e1c45` installed successfully and passed native Arch host validation on Arch Linux with systemd 262 and glibc 2.44; release assets are root-owned with separate service users; runtime directory `0750` and collector socket `0660`; API bound to `127.0.0.1:3000`; unauthorized local socket/directory access denied; native host metrics/dashboard verified with project/Pi/Docker disabled; Tailscale Serve HTTPS configured tailnet-only; graceful shutdown/restart verified; collector disconnection and stale state at 31 seconds with automatic recovery to connected/fresh; API and collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer. No independent external-network access test was performed or is claimed. Production deployment keeps project roots/Pi bridge unconfigured, Docker disabled, `ProtectHome=yes`, and never modifies `/home` permissions/ACLs. Direct repository/workspace metadata access, per-repository ACL provisioning, and production Git/Worktree/OpenSpec/Pi metadata publishing are deferred to a future `add-workspace-metadata-bridge` change (all Git repos under `/home/moto/projects`, linked worktrees, GitHub/GitLab, unified personal/company dashboard with no separate environments or access categories, no per-repo ACLs, collector isolated from source/credentials/transcripts, read-only freshness); do not enable project-root ACLs/binds or Pi/Docker integrations for the running secure deployment. Native host journald lifecycle logs, partial metric handling, and dashboard inaccessibility with Tailscale disconnected were verified; no independent external-network access test was performed or is claimed. Deferred tasks are documented separately in the archived change's `deferred.md`; native-host Docker monitoring requires a separate approved isolated future change and is not enabled. Native-host Docker monitoring additionally requires manual `MOTO_DOCKER_ENABLED=true`; do not enable it automatically or infer success from mocks; production units never receive Docker socket access or docker group membership. The collector uses Docker API v1.41; Docker 29.10.2 reports server API 1.57 with minimum supported API 1.40, so v1.41 is within the supported range. Manual DevContainer verification confirmed real container-scoped Server/Containers dashboard data and the Docker `disabled` state without Docker socket access; native host metrics/dashboard including host provenance and CPU-temperature/availability were verified with project/Pi/Docker disabled, while native-host Docker inventory remains disabled/deferred to a separate approved future change. Workmux recognizes the project workspace, but native Workmux agent status tracking is not working in the containerized architecture; do not claim live Workmux agent status. The opt-in project-scoped Pi status bridge (`.pi/extensions/moto-agent-status.ts`) reports only minimal lifecycle metadata to `MOTO_AGENT_STATUS_DIR` and must never read transcripts, prompts, credentials, or model output, execute shell commands, or modify global Pi/Workmux configuration. See README and `docs/architecture.md` for details.

## Development workflow

Use the Just recipes rather than ad-hoc commands:

```bash
just doctor          # verify toolchain
just workspace-verify # validate container paths, mounts, permissions, Git, SSH, skills
just worktree-check  # validate main or linked-worktree Git metadata without mutating
just setup           # prepare local dependencies
just setup-frozen    # install from lockfiles safely in a new worktree
just dev             # run API + web together
just dev-api         # API only
just collector       # read-only host collector (container run reports container test data)
just test-collector  # collector/system/mock-Docker protocol and API integration tests (no real daemon)
just test-bridge     # project-scoped Pi agent status bridge tests
just dev-web         # web only
just smoke-dev       # start dev stack, verify API health and frontend, stop children
just fmt             # format Rust and frontend
just lint            # clippy, Prettier, ESLint, svelte-check
just test            # Rust tests + frontend checks
just check           # non-mutating full quality gate
just build           # release Rust build + static SPA build
just clean           # remove generated build artifacts
just openspec-list   # list active changes and specs
just openspec-validate [change] # strict OpenSpec validation
```

Before reporting work complete, run `just check` and `just build`. For changes touching the running stack, smoke-test `just smoke-dev` (or `just dev` and verify `GET /api/health` returns HTTP 200) and ensure no processes or listeners remain. For workspace/mount changes, run `just workspace-verify` and `just worktree-check` inside a correctly configured container.

## Worktree and agent workflow

- Create workspaces on the host with Workmux; `.workmux.yaml` defaults the base branch to `main` and creates worktrees at `/home/moto/projects/moto-dev-center-worktrees/<name>` (configured via `../moto-dev-center-worktrees`).
- The Workmux pane launches Pi in `dev-moto-dev-center` at the exact worktree working directory through `scripts/container-pi` and `scripts/pi-workspace.sh`.
- In a new worktree, initialize dependencies with `just setup-frozen` inside the container. Do not modify lockfiles or install host packages.
- Assign tasks to Pi via a Workmux prompt (`workmux add <branch> -p "..."`) or interactively after Pi starts. Verify the working directory is the linked worktree, not the main repository.
- Review and test changes in the workspace with `just worktree-check`, `just check`, `just build`, and `just smoke-dev`.
- Push branches and open pull requests only manually after explicit approval, using the forwarded SSH agent and GitHub web UI or an already-installed host `gh`. Never install host tools automatically. Never commit, push, merge, archive, or deploy automatically.
- Concurrent workspaces share the container network. Do not run two `just dev` stacks on the same default ports; stop one stack or use the documented `MOTO_DEV_CENTER_PORT`, `MOTO_API_PROXY_TARGET`, and `MOTO_DEV_CENTER_WEB_PORT` overrides.
- Safe cleanup requires a clean worktree and explicit manual action. Prefer `workmux remove --keep-branch <name>` or `git worktree remove <path>` without `--force`; delete branches only manually after review/merge. Never use destructive Git commands or automatic worktree/branch removal.

## Recovery

If `just workspace-verify` fails, follow the recovery procedures in `README.md` and `docs/architecture.md`: inspect and correct host paths, ownership, mounts, `/srv/pi` readability/read-only status, and SSH agent availability (`${SSH_AUTH_SOCK}` mounted at `/tmp/ssh-auth.sock` with container `SSH_AUTH_SOCK=/tmp/ssh-auth.sock`); restart or recreate `dev-moto-dev-center` on the host when mounts are stale; never mount the Docker or tmux socket as a workaround.

## OpenSpec process

- Planning artifacts live under `openspec/changes/<change-name>/`.
- Proposal, specs, design, and tasks are created before implementation.
- Follow the project skills in `.agents/skills/` for OpenSpec workflows (`openspec-propose`, `openspec-apply-change`, `openspec-explore`, `openspec-archive-change`, `openspec-sync-specs`, `openspec-update-change`).
- Use `just openspec-validate <change-name>` or `openspec validate <change-name> --strict` to validate changes.
- Update task checkboxes in `tasks.md` as tasks complete, but do not archive a change without explicit approval.

## Code and UI conventions

- Backend: Rust 2024 edition, Axum 0.8, Tokio, Serde, tracing with `EnvFilter`. Keep shared contracts (including system/container snapshots, status, availability, provenance, and protocol v1 models/constants) in `crates/core`; keep router construction testable in `crates/api` library code. Optional `MOTO_DEV_CENTER_STATIC_DIR` serves the static SPA with `index.html` fallback while unknown `/api` routes remain JSON 404. The collector communicates over bounded Unix sockets with timeouts and optional restricted production group mode (`0750` dir/`0660` socket) preserving `0600` development defaults. Production units/scripts are explicit manual operator assets under `deploy/`; never run them automatically or grant Docker access. Use fixtures and mock Docker API Unix sockets for tests; never mount the host Docker socket into the DevContainer.
- Frontend: Svelte 5 runes, strict TypeScript, Tailwind CSS v4, shadcn-svelte components, Lucide icons, Prettier + ESLint + svelte-check.
- Frontend aliases use `#lib` (SvelteKit 3) and environment variables are defined in `web/src/env.ts` (`PUBLIC_API_BASE_URL` via `$app/env/public`).
- Any mock or placeholder dashboard content must be visibly labeled **Demo data**. Never show a connected backend status unless `/api/health` actually returns HTTP 200 with `status: "ok"`.
- Static SPA output is configured with `@sveltejs/adapter-static` and `fallback: 'index.html'`.

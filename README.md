# Moto Dev Center

Private, self-hosted Developer Control Plane for managing projects, Git worktrees, Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources.

This repository is currently at the **bootstrap foundation** stage: it provides a Rust/Axum API, a SvelteKit static SPA dashboard shell, and a repeatable Just-based development workflow. Real host collectors and control-plane integrations are intentionally not implemented yet.

## Tech stack

- Rust + Axum + Tokio, Cargo workspace
- Serde, tracing
- SQLx + SQLite is the designated future persistence stack (not wired up in bootstrap)
- SvelteKit + Svelte 5 + TypeScript, Bun
- Tailwind CSS + shadcn-svelte + Lucide icons
- Just, OpenSpec, GitHub

## Prerequisites

The existing DevContainer provides the required toolchain: Rust (with rustfmt and clippy), Bun, Node/npm, Just, Git, pi, OpenSpec, and SQLite. On a host machine, install those tools or open the repository in its DevContainer.

Check your environment with:

```bash
just doctor
```

## Quick start

```bash
just setup   # fetch Cargo dependencies and install frontend dependencies
just doctor  # verify required tools
just dev     # start API and web together
```

Local URLs while `just dev` is running:

- Dashboard: <http://localhost:5173>
- API health: <http://localhost:3000/api/health>
- API version: <http://localhost:3000/api/version>

The web dev server proxies `/api` to `http://127.0.0.1:3000`, so the browser can use same-origin requests during development. The dashboard displays a live backend connection indicator driven by `/api/health`.

## Commands

| Command | Purpose |
| --- | --- |
| `just setup` | Fetch Cargo dependencies and install frontend dependencies with Bun |
| `just doctor` | Report workspace/branch and verify required tool versions |
| `just dev` | Run the API and web dev server together, stopping both on Ctrl-C |
| `just dev-api` | Run only the Rust API (`crates/api`) |
| `just dev-web` | Run only the SvelteKit web server (`web/`) |
| `just fmt` | Format Rust and frontend code |
| `just lint` | Run clippy, Prettier check, ESLint, and svelte-check |
| `just test` | Run backend tests and frontend checks |
| `just check` | Non-mutating quality gate: format check, lint, and tests |
| `just build` | Build the Rust release binary and static frontend SPA |
| `just clean` | Remove generated Rust and frontend build artifacts |

## Configuration

Backend environment variables:

| Variable | Default | Description |
| --- | --- | --- |
| `MOTO_DEV_CENTER_HOST` | `127.0.0.1` | Host interface or hostname to bind |
| `MOTO_DEV_CENTER_PORT` | `3000` | TCP port to bind (validated as `u16`) |
| `RUST_LOG` | `moto_dev_center_api=info,tower_http=info` | Log filter for structured tracing output |

Frontend configuration:

| Variable | Default | Description |
| --- | --- | --- |
| `PUBLIC_API_BASE_URL` | empty (same origin) | Optional API base URL, inlined into the static SPA build when set before `just build` |
| `MOTO_API_PROXY_TARGET` | `http://127.0.0.1:3000` | Dev-server `/api` proxy target |

> When running the API inside a DevContainer and accessing it directly from the host, set `MOTO_DEV_CENTER_HOST=0.0.0.0` if needed. The default web dev workflow only needs port 5173 because `/api` is proxied inside the container.

## API endpoints

- `GET /api/health` → HTTP 200 with `{"status":"ok","service":"moto-dev-center"}`
- `GET /api/version` → HTTP 200 with `{"name":"moto-dev-center","version":"<version>"}`

## Project layout

```text
crates/
  api/        # Axum router, configuration, logging, graceful shutdown, tests
  collector/  # Reserved future host-collection boundary (no collectors yet)
  core/       # Shared domain contracts and service metadata
web/          # SvelteKit + Svelte 5 + TypeScript static SPA dashboard
docs/         # Architecture documentation
openspec/     # OpenSpec project configuration, specs, and changes
.agents/      # Project-level OpenSpec skills tracked in Git
.pi/prompts/  # Project-level Pi prompt templates tracked in Git
```

## Static SPA hosting

`just build` writes the frontend static site to `web/build/`. Serve it from a static file server configured to fall back to `index.html` for client-side routes, and route `/api` to the backend on the same origin. If the API is hosted on a different origin, set `PUBLIC_API_BASE_URL` before running `just build` so it is inlined into the static assets. No Node.js runtime is required to serve production assets.

## Dashboard notes

- Navigation: Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, Settings.
- Themes: dark, light, and system (persisted and synced with OS preference).
- Backend status: driven by the real health endpoint; shows connected, checking, or unavailable.
- All placeholder metrics and lists are visibly marked as **Demo data** until real integrations exist.

## OpenSpec workflow

Project-level OpenSpec skills live in `.agents/skills/` and Pi prompt templates in `.pi/prompts/`. Skills and prompts are tracked in Git; credentials, local env files, and agent session data are ignored.

Typical workflow:

```bash
openspec list
openspec status --change <change-name>
openspec validate <change-name> --strict
```

## Safety constraints

This bootstrap deliberately does **not**:

- implement real host collectors
- access the Docker socket
- expose arbitrary shell execution
- implement authentication or production deployment
- introduce Redis or PostgreSQL
- modify infrastructure outside the repository

Do not commit secrets, credentials, or agent session data. Do not commit, push, merge, archive, or deploy automatically unless explicitly requested.

## Documentation

- [Architecture](docs/architecture.md)
- [Agent guidance](AGENTS.md)

# Design

## Context

See `proposal.md` for motivation and the four capability specs for behavioral requirements. The repository currently contains only a DevContainer definition, a minimal `justfile` with `doctor`, OpenSpec scaffolding, an empty `.gitignore`, and empty `crates/`, `docs/`, `tests/`, `config/`, and `deploy/` directories. The DevContainer provides Rust (stable), Bun, Node/npm, Just, Git, pi, OpenSpec, and SQLite. Ports 3000 (API) and 5173 (frontend) are forwarded.

## Goals / Non-Goals

**Goals:**

- Establish a compiling, tested Rust workspace that can grow as a modular monolith.
- Establish a static SvelteKit SPA that talks to the real API health endpoint with no fake connection status.
- Provide a predictable Just workflow that works both inside the existing DevContainer and on a compatible host.
- Keep repository configuration, agent assets, and documentation clear, versioned, and free of secrets.

**Non-Goals:**

- Persistence, database schema, migrations, or SQLx queries (SQLx + SQLite remains the designated future stack but is not wired up yet).
- Real collectors, Workmux/tmux/Git/OpenSpec/Docker integrations, background jobs, authentication, CORS-heavy public API exposure, or deployment artifacts.
- Packaging a production reverse proxy or service manager unit.
- Replacing or reconfiguring the DevContainer beyond necessary additions.

## Decisions

### Workspace and crate layout

- Root `Cargo.toml` uses a virtual workspace with members `crates/api`, `crates/core`, and `crates/collector` and shared dependency versions in `[workspace.dependencies]`.
- `crates/core` is a library holding shared response/domain contracts (health and version payloads, service metadata/constants) so both the API and future collectors/integrations can depend on one source of truth.
- `crates/api` exposes a library (`moto_dev_center_api` or `moto-dev-center-api`) containing the router, configuration, logging initialization, and shutdown signal handling, plus a thin binary (`main.rs`). This lets tests exercise the router in-process without binding a socket.
- `crates/collector` is a minimal library crate with documented placeholder module structure; it performs no collection and has no host/Docker access. Keeping the crate in the workspace reserves the boundary without adding runtime behavior.
- Rust edition 2024 (available in the provided Rust toolchain) and resolver 3, with `rust-version` pinned to the installed stable major/minor as appropriate.

### Backend server and endpoints

- Use Axum 0.8 with Tokio, Serde, `tracing`, and `tracing-subscriber` (`EnvFilter`). Add `tower-http` only for request tracing if needed.
- Configuration is read from environment variables:
  - `MOTO_DEV_CENTER_HOST` (default `127.0.0.1`)
  - `MOTO_DEV_CENTER_PORT` (default `3000`, validated as `u16`)
  - `RUST_LOG` (default a sensible info filter for the API crate)
- Invalid host/port values produce a clear error and non-zero exit.
- `GET /api/health` returns `200` with JSON such as `{"status":"ok","service":"moto-dev-center"}`.
- `GET /api/version` returns `200` with JSON such as `{"name":"moto-dev-center","version":"<cargo pkg version>"}`. Version metadata comes from the crate package metadata.
- Request tracing logs method, path, status, and latency without logging bodies or secrets.
- Graceful shutdown listens for `Ctrl+C` (SIGINT) and SIGTERM on Unix and uses `axum::serve(...).with_graceful_shutdown(...)`.
- Tests use `tower::ServiceExt::oneshot` against the constructed router to assert status codes and JSON fields for both endpoints. No network port or database is required.
- No SQLx dependency or database initialization is added in this change; when persistence is introduced, SQLx + SQLite will be configured in `core`/`api` following the modular monolith boundaries.

### Frontend structure

- Place the SvelteKit application in `web/` and manage it with Bun (`bun.lock` committed).
- Use Svelte 5 runes, TypeScript strict mode, SvelteKit with `@sveltejs/adapter-static`, `ssr = false` (or prerender only the shell), and `fallback: 'index.html'` so the production build is a static SPA in `web/build/`.
- Use Tailwind CSS (via Vite plugin) and `shadcn-svelte` with CSS variables for tokens. Initialize the component set with the components needed for the shell (button, card, badge, sheet/drawer, dropdown/menu as needed) and use Lucide icons via `@lucide/svelte`.
- Add Prettier (with Svelte plugin), ESLint, and `svelte-check` so `just fmt`, `just lint`, and frontend checks are real commands.
- Dashboard shell:
  - Persistent desktop sidebar, collapsible sheet/drawer navigation on narrow viewports.
  - Navigation items: Overview (`/`), Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, Settings. Each links to a route under `web/src/routes/` with a placeholder page, so navigation works without dead links.
  - Header contains theme switcher and backend connection indicator.
- Theme support uses `mode-watcher` (or an equivalent small implementation) with a pre-paint script so dark/light/system is applied before hydration, persisted to `localStorage`, and reacts to OS `prefers-color-scheme` changes.
- Backend connectivity:
  - API base resolution uses `PUBLIC_API_BASE_URL` when set, otherwise same-origin relative requests.
  - Development uses a Vite/SvelteKit `/api` proxy to `http://127.0.0.1:3000`, avoiding CORS configuration in the bootstrap.
  - A browser-side health store fetches `/api/health` with a timeout on load (and optionally on an interval/manual retry), exposing `checking`, `connected`, and `unavailable` states. Only HTTP 200 with `status === "ok"` yields `connected`.
- All placeholder cards/metrics/lists show a visible "Demo data" badge or label. No mock content is styled as live state.

### Development workflow

- Preserve the existing `doctor` recipe's reporting intent but add a tool-check helper that reports missing tools clearly and exits non-zero.
- `just setup` runs `bun install` in `web/` and fetches/prepares Cargo dependencies (`cargo fetch`), staying inside the repository.
- `just dev-api` runs the API with `cargo run -p <api-package>`.
- `just dev-web` runs `bun run dev -- --host 0.0.0.0` (or equivalent) in `web/` on port 5173.
- `just dev` starts both processes in one shell recipe, traps `INT`/`TERM`/`EXIT` to terminate child jobs, and waits so Ctrl-C stops both services. No external process manager dependency is introduced.
- `just fmt`: `cargo fmt --all` and frontend Prettier write.
- `just lint`: `cargo clippy --workspace --all-targets -- -D warnings` and frontend ESLint/Prettier check (`bun run lint`) plus `svelte-check` as appropriate.
- `just test`: `cargo test --workspace` and frontend check/test command.
- `just check`: non-mutating gate combining formatting verification (`cargo fmt --all -- --check`, `bun run format:check`), `just lint`, and `just test`.
- `just build`: `cargo build --workspace --release` and `bun run build` in `web/` (static `web/build`).
- `just clean`: `cargo clean` and removal of generated frontend artifacts (`web/build`, `web/.svelte-kit`, etc.) without deleting `node_modules`, source, or local configuration (or optionally leave `node_modules` intact). Prefer keeping `node_modules` for fast rebuilds.
- Recipe names use `default` -> `just --list`, preserving DevContainer `postCreateCommand: just doctor`.

### Documentation and versioned OpenSpec/agent assets

- Add `README.md` (overview, prerequisites, setup, commands, architecture summary, safety constraints, link to docs), `AGENTS.md` (repository conventions, safe-change rules, commands, OpenSpec workflow, secret/session-data rules), and `docs/architecture.md` (modular monolith, crate responsibilities, request flow, frontend/backend boundary, future integration seams, safety boundaries).
- Generate project-scoped OpenSpec skills with `openspec init --tools pi --scope project` (or equivalent) so `.agents/skills/openspec-*` are committed and `skillsScope: project` is recorded in `openspec/config.yaml`.
- Add project-level Pi prompt templates under `.pi/prompts/` for OpenSpec workflows (e.g., propose/apply wrappers that route to the tracked skills) so they are versioned.
- Update `.gitignore` to keep `.agents/skills/` and `.pi/prompts/` tracked while ignoring agent credentials/session/runtime data and local config. Specifically, un-ignore `.pi/prompts/` from the broad `.pi/` ignore, and ensure `.env*`, `secrets/`, keys, Pi auth/session files, and local model/settings data remain ignored. Avoid tracking any `.env`, token, or session file.
- `.github/`, `config/`, `deploy/`, and `tests/` remain untouched unless a bootstrap need arises; DevContainer files are unchanged unless a concrete incompatibility is found.

## Risks / Trade-offs

- **SvelteKit static SPA + client-only data fetching**: no SSR means the shell renders client-side; mitigated by prerendering/static fallback and a pre-paint theme script. Production static hosting must serve `index.html` for unknown routes; documented in README/architecture.
- **Same-origin API assumption in production**: static SPA expects a reverse proxy or same-origin API routing; documented and `PUBLIC_API_BASE_URL` allows direct API base when needed.
- **`just dev` shell job cleanup**: background process cleanup can be brittle; mitigated with an explicit trap and waiting mechanism. Alternative (external process manager) rejected to avoid extra dependencies.
- **DevContainer port forwarding vs default `127.0.0.1` API bind**: Vite proxy runs inside the container and reaches localhost, so the browser only needs port 5173; direct browser access to the API from the host may require setting `MOTO_DEV_CENTER_HOST=0.0.0.0`. Documented.
- **Unused placeholder crates/deps**: `crates/collector` and SQLx-related decisions could invite dead code; mitigated by keeping the collector crate intentionally minimal and not adding SQLx until persistence exists.
- **Skill drift between user-level and project-level OpenSpec skills**: project-scoped skills may differ from global installs; mitigated by committing project skills and documenting `openspec init --scope project` as the source of truth.
- **Secret leakage via agent config**: `.pi/` may contain settings/session data; mitigated with targeted `.gitignore` whitelist for `.pi/prompts/` only and a review step before commit.

## Migration Plan

Greenfield bootstrap; no existing application data or runtime to migrate. Implementation proceeds additively: Rust workspace and API, frontend app, Just recipes/docs, OpenSpec/agent asset tracking, then full verification (`just doctor`, `just check`, `just build`, and `just dev` smoke test). Rollback is removal of newly added files and reversion of `justfile`/`.gitignore` edits; existing DevContainer and OpenSpec scaffolding are preserved.

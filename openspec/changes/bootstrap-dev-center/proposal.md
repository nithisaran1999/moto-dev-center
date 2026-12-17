# Proposal

## Why

Moto Dev Center is starting from an empty repository with only environment scaffolding (DevContainer, Just, OpenSpec). Before any control-plane feature can be built safely, the project needs a compiling, testable foundation: a Rust workspace and minimal Axum API, a SvelteKit dashboard shell wired to the real API, and a repeatable developer workflow. Establishing this baseline now gives every later capability—projects, worktrees, agents, containers, and server resources—a consistent place to grow without committing to premature infrastructure.

## What Changes

- Create a Cargo workspace with `crates/api`, `crates/collector`, and `crates/core` in a modular monolith layout.
- Add a minimal Axum HTTP server in `crates/api` with configurable host/port, tracing-based structured logging, graceful shutdown, and `GET /api/health` and `GET /api/version` endpoints.
- Add backend tests covering the health and version endpoints.
- Initialize a SvelteKit + Svelte 5 + TypeScript frontend with Tailwind CSS, shadcn-svelte, Lucide icons, and static SPA output, managed with Bun.
- Build a responsive dashboard shell with dark/light/system themes, sidebar navigation (Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, Settings), and a live backend connection indicator driven by `/api/health`.
- Clearly label all placeholder content as demo data.
- Extend the existing `justfile` with `setup`, `doctor`, `dev`, `dev-api`, `dev-web`, `fmt`, `lint`, `test`, `check`, `build`, and `clean` recipes while preserving recipes and DevContainer behavior.
- Add `README.md`, `AGENTS.md`, and `docs/architecture.md`.
- Track project-level OpenSpec skills and prompts in Git and keep credentials, local configuration, and agent session data ignored.

## Capabilities

### New Capabilities

- `workspace-architecture`: Modular monolith Cargo workspace layout and crate boundaries for `api`, `core`, and `collector`, including the initial scope boundaries (no host collectors, Docker socket access, arbitrary shell execution, auth, or production deployment).
- `backend-api`: Minimal Axum server configuration, structured logging, graceful shutdown, `/api/health` and `/api/version` endpoints, and API tests.
- `dashboard`: SvelteKit static SPA dashboard shell, responsive navigation, theme support, real backend connectivity status, and explicit demo-data labeling.
- `development-workflow`: Just-based setup, validation, development, formatting, linting, testing, building, cleaning, and documentation, plus project-level OpenSpec asset tracking and secret/session-data hygiene.

### Modified Capabilities

- None.

## Impact

- Affects repository root (`Cargo.toml`, `justfile`, `.gitignore`, `README.md`, `AGENTS.md`, `docs/architecture.md`), a new Rust workspace under `crates/`, and a new SvelteKit application under the frontend directory.
- Adds Rust dependencies (Axum, Tokio, Serde, tracing, SQLx dependency declared for future use if applicable) and frontend dependencies (SvelteKit, Svelte 5, TypeScript, Tailwind CSS, shadcn-svelte, Lucide, Bun tooling).
- Preserves the existing DevContainer configuration unless a necessary adjustment is identified during implementation.
- Does not access the Docker socket, modify host infrastructure, execute arbitrary shell commands, introduce Redis/PostgreSQL, or add authentication/deployment automation.
- No commit, push, merge, or deployment is performed automatically.

# Tasks

## 1. Rust workspace foundation

- [x] 1.1 Create root `Cargo.toml` virtual workspace with members `crates/api`, `crates/core`, `crates/collector` and shared workspace dependencies; verify `cargo metadata --format-version 1 --no-deps` lists all three members.
- [x] 1.2 Create `crates/core` library with shared health/version response contracts and service metadata constants; verify `cargo check -p moto-dev-center-core` succeeds.
- [x] 1.3 Create `crates/collector` minimal library with documented placeholder boundary, no host/Docker access, and no active collectors; verify `cargo check -p moto-dev-center-collector` succeeds and no collector runtime behavior exists.
- [x] 1.4 Add a root `rustfmt.toml` or workspace formatting configuration as needed and verify `cargo fmt --all -- --check` succeeds on the workspace.

## 2. Backend API

- [x] 2.1 Create `crates/api` library and binary serving an Axum router built in the library; verify `cargo run -p moto-dev-center-api` starts without binding errors on the default host/port.
- [x] 2.2 Implement environment configuration for `MOTO_DEV_CENTER_HOST` (default `127.0.0.1`) and `MOTO_DEV_CENTER_PORT` (default `3000`, validated as `u16`); verify valid overrides bind as configured and invalid port values exit non-zero with a clear error.
- [x] 2.3 Implement tracing initialization with `EnvFilter` and startup/shutdown/request lifecycle logs; verify starting the server emits structured logs including the bind address and handled requests.
- [x] 2.4 Implement `GET /api/health` returning HTTP 200 with JSON `status: "ok"` and `GET /api/version` returning HTTP 200 with `name` and `version`; verify with a running server using `curl` that both responses match the contract.
- [x] 2.5 Implement graceful shutdown on SIGINT and SIGTERM using Axum's graceful shutdown hook; verify interrupting a running server logs shutdown and exits cleanly.
- [x] 2.6 Add in-process API tests using `tower::ServiceExt::oneshot` asserting HTTP 200 and JSON fields for `/api/health` and `/api/version`; verify `cargo test --workspace` passes without network or database access.
- [x] 2.7 Verify backend constraints: no SQLx initialization, Docker socket access, arbitrary command execution, authentication, or Redis/PostgreSQL dependencies; inspect manifests and source to confirm.

## 3. Frontend SvelteKit dashboard

- [x] 3.1 Initialize SvelteKit + Svelte 5 + TypeScript in `web/` using Bun, commit `bun.lock`, and configure `@sveltejs/adapter-static` with SPA fallback (`ssr = false` / `index.html` fallback); verify `bun install` and `bun run build` in `web/` produce static assets in `web/build/`.
- [x] 3.2 Configure Tailwind CSS, shadcn-svelte components and CSS variables, Lucide icons, Prettier, ESLint, and `svelte-check`; verify `bun run lint` and `bun run check` scripts exist and pass on the initialized app.
- [x] 3.3 Implement the responsive dashboard shell with desktop sidebar, mobile sheet/drawer navigation, header, and placeholder routes for Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, and Settings; verify all ten navigation labels render and links navigate to their routes, including at a narrow viewport.
- [x] 3.4 Implement dark, light, and system theme support with persistence and OS preference tracking plus a pre-paint theme script; verify switching modes updates the UI, survives reload, and system mode reacts to `prefers-color-scheme` changes.
- [x] 3.5 Implement a browser-side health client using `PUBLIC_API_BASE_URL` or same-origin relative requests, with a Vite/SvelteKit dev proxy for `/api` to `http://127.0.0.1:3000`; verify the dashboard shows connected only when `/api/health` returns 200 with `status: "ok"` and unavailable when the API is stopped.
- [x] 3.6 Add visible "Demo data" labels to all placeholder metrics, cards, and lists; verify no mock content is presented as live data.
- [x] 3.7 Add frontend formatting/lint/check scripts to `web/package.json` and verify `bun run format:check`, `bun run lint`, and `bun run check` pass.

## 4. Development workflow and repository assets

- [x] 4.1 Extend `justfile` with `setup`, `doctor`, `dev`, `dev-api`, `dev-web`, `fmt`, `lint`, `test`, `check`, `build`, and `clean` while preserving existing recipes; verify `just --list` shows all required recipes.
- [x] 4.2 Implement `just doctor` to report workspace/user/branch and required tool versions with an actionable missing-tool failure; verify `just doctor` succeeds in the DevContainer and fails clearly when a required tool is unavailable.
- [x] 4.3 Implement `just setup`, `dev-api`, `dev-web`, `fmt`, `lint`, `test`, `check`, `build`, and `clean` per design; verify each recipe's individual behavior, including `just clean` removing generated build outputs without deleting source or local configuration.
- [x] 4.4 Implement `just dev` to run API and web together with SIGINT/SIGTERM cleanup; verify both services start and Ctrl-C stops both without leaving orphan processes.
- [x] 4.5 Configure project-level OpenSpec assets with `openspec init --tools pi --scope project` (or equivalent) so `.agents/skills/openspec-*` and `skillsScope: project` are tracked; verify `git status --short` shows the skills and config as tracked additions and `openspec validate --change bootstrap-dev-center` passes.
- [x] 4.6 Add project-level Pi prompt templates under `.pi/prompts/` for the OpenSpec workflows and update `.gitignore` to track `.agents/skills/` and `.pi/prompts/` while ignoring credentials, `.env*` files, secrets, and agent session/runtime data; verify `git check-ignore` ignores sensitive paths and `git status --short` shows prompts/skills as trackable files.
- [x] 4.7 Verify DevContainer files are unchanged unless a necessary adjustment was required; confirm `just doctor` remains compatible with the existing `postCreateCommand` and `.devcontainer` configuration still references existing commands.

## 5. Documentation

- [x] 5.1 Write `README.md` covering project overview, prerequisites, setup, Just commands, local dev URLs, OpenSpec workflow, safety constraints, and links to docs; verify each documented command matches the actual justfile and package scripts.
- [x] 5.2 Write `AGENTS.md` documenting repository structure, modular monolith boundaries, safe-change constraints, command workflow, OpenSpec process, and rules against committing credentials/session data or performing automatic git/deploy actions; verify it matches the implemented workflow and constraints.
- [x] 5.3 Write `docs/architecture.md` documenting the modular monolith, crate responsibilities, backend request lifecycle, frontend/backend boundary, static SPA hosting expectations, future integration seams, and explicit non-goals; verify it agrees with the implemented layout and design decisions.

## 6. Integration verification

- [x] 6.1 Run `just doctor` and verify it exits successfully with all required tool versions reported.
- [x] 6.2 Run `just check` and verify formatting verification, linting, backend tests, and frontend checks all pass.
- [x] 6.3 Run `just build` and verify the Rust release build and static frontend production build both succeed.
- [x] 6.4 Smoke-test `just dev`: verify both services start, `curl -i http://127.0.0.1:3000/api/health` returns HTTP 200 with `status: "ok"`, the dashboard loads on port 5173, and the dashboard displays the real backend connected status; stop the API and verify the dashboard shows unavailable.
- [x] 6.5 Review repository changes for secrets, credentials, session data, Docker socket access, arbitrary shell execution, and unintended infrastructure modifications; verify none are present and no commit/push/merge/deploy was performed.

## 7. Final implementation review

- [x] 7.1 Re-run `just doctor`, `just check`, and `just build`; verify the Rust workspace, API tests, frontend checks, and static production build all pass.
- [x] 7.2 Verify production static preview serves `/` and client-side routes with `index.html` fallback, and verify `PUBLIC_API_BASE_URL` is inlined into `_app/env.js` when set at build time.
- [x] 7.3 Fix review findings: correct the `#lib` package import map target, replace stale scaffold `web/README.md`, tighten sidebar active-route matching, and document build-time `PUBLIC_API_BASE_URL` behavior; verify `just check`, `just build`, and `just dev` smoke checks still pass.

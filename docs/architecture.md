# Architecture

## Overview

Moto Dev Center is a private, self-hosted Developer Control Plane delivered as a modular monolith. The current bootstrap establishes the workspace, process lifecycle, HTTP contract, static dashboard shell, and developer workflow. Future capabilities—projects, Git worktrees, Workmux, tmux, Pi agents, OpenSpec changes, Docker containers, and server resources—extend the existing crate and route boundaries rather than introducing separate services.

## Repository layout

```text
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

During development, Vite runs on port `5173` and proxies `/api` to `http://127.0.0.1:3000` (overridable with `MOTO_API_PROXY_TARGET`). The browser makes same-origin requests, so no CORS configuration is needed in the bootstrap.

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

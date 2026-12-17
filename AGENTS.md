# Agent Guidelines

This repository is Moto Dev Center, a private self-hosted Developer Control Plane. It is a modular monolith with a Rust/Axum backend and a SvelteKit static SPA frontend.

## Repository structure

- `crates/core` — shared domain contracts and service metadata
- `crates/api` — HTTP interface, configuration, logging, graceful shutdown, tests
- `crates/collector` — reserved host collection boundary; no real collectors yet
- `web/` — SvelteKit + Svelte 5 + TypeScript SPA (Bun-managed)
- `docs/` — architecture and project documentation
- `openspec/` — OpenSpec configuration, main specs, and in-flight changes
- `.agents/skills/` — project-level OpenSpec skills (tracked in Git)
- `.pi/prompts/` — project-level Pi prompt templates (tracked in Git)
- `justfile` — canonical development workflow commands

## Boundaries and safety rules

- Keep the architecture a modular monolith; do not introduce microservices or a message broker.
- Do not add Redis or PostgreSQL. SQLx + SQLite is the intended future persistence stack, not yet initialized.
- Do not implement real host collectors, Docker socket access, or arbitrary shell execution.
- Do not add authentication or production deployment automation in the bootstrap.
- Do not modify infrastructure outside this repository.
- Do not commit secrets, credentials, `.env` files, keys, or agent session/runtime data.
- Do not perform `git commit`, `git push`, merge, archive OpenSpec changes, or deploy automatically. Only do so when explicitly requested.

## Development workflow

Use the Just recipes rather than ad-hoc commands:

```bash
just doctor   # verify toolchain
just setup    # prepare local dependencies
just dev      # run API + web together
just dev-api  # API only
just dev-web  # web only
just fmt      # format Rust and frontend
just lint     # clippy, Prettier, ESLint, svelte-check
just test     # Rust tests + frontend checks
just check    # non-mutating full quality gate
just build    # release Rust build + static SPA build
just clean    # remove generated build artifacts
```

Before reporting work complete, run `just check` and `just build`. For changes touching the running stack, smoke-test `just dev` and verify `GET /api/health` returns HTTP 200.

## OpenSpec process

- Planning artifacts live under `openspec/changes/<change-name>/`.
- Proposal, specs, design, and tasks are created before implementation.
- Follow the project skills in `.agents/skills/` for OpenSpec workflows (`openspec-propose`, `openspec-apply-change`, `openspec-explore`, `openspec-archive-change`, `openspec-sync-specs`, `openspec-update-change`).
- Use `openspec validate <change-name> --strict` to validate changes.
- Update task checkboxes in `tasks.md` as tasks complete, but do not archive a change without explicit approval.

## Code and UI conventions

- Backend: Rust 2024 edition, Axum 0.8, Tokio, Serde, tracing with `EnvFilter`. Keep shared contracts in `crates/core`; keep router construction testable in `crates/api` library code.
- Frontend: Svelte 5 runes, strict TypeScript, Tailwind CSS v4, shadcn-svelte components, Lucide icons, Prettier + ESLint + svelte-check.
- Frontend aliases use `#lib` (SvelteKit 3) and environment variables are defined in `web/src/env.ts` (`PUBLIC_API_BASE_URL` via `$app/env/public`).
- Any mock or placeholder dashboard content must be visibly labeled **Demo data**. Never show a connected backend status unless `/api/health` actually returns HTTP 200 with `status: "ok"`.
- Static SPA output is configured with `@sveltejs/adapter-static` and `fallback: 'index.html'`.

# Tasks

## 1. Shared models and protocol extension

- [x] 1.1 Add project discovery contracts to `crates/core` (`ProjectDiscoverySnapshot`, `DiscoveredProject`, `WorkingTreeStatus`, `ProjectWorktree`, `RemoteInfo`, `RemoteProvider`, `ProjectsStatusResponse`) and re-export them; verify serialization round-trip, snake_case enum, and optional freshness/null-field tests in `crates/core` pass.
- [x] 1.2 Extend `ProtocolMethod` with `GetProjects` and make `ProtocolResult::Ok` carry optional `snapshot`/`projects` fields that omit absent payloads; verify tests prove old `get_snapshot` JSON still decodes/serializes compatibly and new `get_projects` JSON round-trips.
- [x] 1.3 Update collector/API helper constructors and error-code handling for both payload types; verify `cargo test -p moto-dev-center-core` and existing collector/API protocol tests still compile and pass.

## 2. Collector discovery and read-only Git inspection

- [x] 2.1 Add pure-Rust read-only Git inspection dependency with Rust 1.85-compatible pinned version and read-only/status/config features only (no network transports or write features); verify `cargo check --workspace --all-targets` and record that no shell/external-program runtime usage is introduced.
- [x] 2.2 Extend collector configuration with `MOTO_PROJECT_ROOTS`, `MOTO_GITLAB_HOSTS`, and bounded-discovery overrides, including validation and normalization; verify config unit tests cover unset/empty roots, multiple roots, relative/empty/NUL rejection, GitLab host normalization/invalid entries, and limit validation.
- [x] 2.3 Implement bounded root scanning with no symlink following, canonical containment checks against configured roots, deterministic ordering, directory/repo/time limits, and pruning; verify unit tests cover symlink escape rejection, missing/unreadable root skipping, depth/entry/project bounds, and `truncated: true` partial results.
- [x] 2.4 Implement read-only repository inspection for name, canonical path, branch/detached HEAD, full HEAD commit, working-tree summary, and merge-conflict status while disabling index refresh/writes and external filters/hooks/fsmonitor/helpers; verify tests cover clean, dirty, detached, conflicted, invalid/unreadable repositories, and unchanged repo/index bytes after inspection.
- [x] 2.5 Implement linked-worktree discovery and deduplication by canonical common Git directory, including skipping worktrees whose common metadata resolves outside configured roots; verify tests cover main repo plus linked worktrees, duplicate discovery via multiple roots, and worktrees not counted as separate projects.
- [x] 2.6 Implement remote extraction, provider classification (`github`, `gitlab`, configured self-hosted GitLab, `other`, `unknown`), and URL sanitization that strips credentials/userinfo/query/fragment; verify tests cover HTTPS/SSH/SCP credentials, GitHub/GitLab/self-hosted/other/unknown, and local remotes with no URL exposed.
- [x] 2.7 Implement collector `get_projects` request handling, provenance/timestamp population, response-size trimming with `truncated`, and safe structured logging; verify protocol tests cover successful/truncated/error responses, no credentials in output/logged data, and `get_snapshot` behavior unchanged.
- [x] 2.8 Add collector socket integration tests using temporary Unix sockets and temporary Git fixtures for `get_projects` plus existing `get_snapshot` compatibility and malformed/unknown-method/oversized cases; verify `just test-collector` passes.
- [x] 2.9 Document collector project discovery variables, bounds, provenance, and read-only safety constraints in `README.md` and `docs/architecture.md`; verify documented variable names/defaults match the implementation and `just openspec-validate add-project-discovery` still passes.

## 3. Projects API client, cache, and endpoint

- [x] 3.1 Add `CollectorClient::fetch_projects()` using existing bounded timeout/request-id/version/size handling and structured protocol errors; verify unit/integration tests cover success, timeout, malformed, oversized, and unsupported-method responses.
- [x] 3.2 Add a project snapshot cache and refresh task with connectivity, last attempt/success timestamps, last error, snapshot retention on failure, and fresh/stale/unavailable freshness using shared collector config; verify time-controlled cache tests cover success, stale boundary, failure retention, and disconnected transitions.
- [x] 3.3 Add `ProjectsStatusResponse` handling to API router state and expose read-only `GET /api/projects` with HTTP 200 unavailable/disconnected responses while preserving `app_with_collector` compatibility and existing endpoints; verify in-process tests cover unavailable, fresh, stale, disconnected, and existing health/version/collector-status contracts.
- [x] 3.4 Add API integration tests with fake Unix socket collectors covering project success, cached retention after disconnect, unsupported method from an older collector, timeout, invalid responses, and persisted snapshot age; verify `cargo test -p moto-dev-center-api` passes.
- [x] 3.5 Document `GET /api/projects`, response fields, freshness/connectivity semantics, and compatibility behavior in `docs/architecture.md`; verify documented contract matches endpoint tests and logging omits credentials/remote URLs.

## 4. Projects dashboard integration

- [x] 4.1 Add a typed Svelte 5 projects data client that fetches `${PUBLIC_API_BASE_URL}/api/projects` (or same-origin) with timeout/abort, loading/error state, polling/retry, and no mock fallback; verify with `svelte-check` and a manual/smoke check against an unavailable API.
- [x] 4.2 Replace `web/src/routes/projects/+page.svelte` placeholder with real project rendering: project name/path, branch or detached label, HEAD commit, clean/dirty/conflicted status, provider badge, sanitized remote URL, and nested linked worktrees; verify clean/dirty/detached/conflicted fixture responses render correctly and linked worktrees are not counted as separate projects.
- [x] 4.3 Implement clearly distinct loading, empty, unavailable, disconnected, stale-age, truncated, and host/container provenance states on the Projects page without any demo badge/placeholder project names; verify container snapshots are labeled container and never host, and other placeholder pages remain unchanged.
- [x] 4.4 Document the Projects page states and provenance behavior in `README.md` and `docs/architecture.md`; verify `cd web && bun run format:check && bun run lint && bun run check && bun run build` passes.

## 5. Integration verification

- [x] 5.1 Run `just openspec-validate add-project-discovery`, `just test-collector`, `just check`, and `just build`; verify all pass with no new warnings or failing checks.
- [x] 5.2 Run `just smoke-dev` and verify `/api/health` returns 200, `/api/projects` returns HTTP 200 with an unavailable/disconnected contract when no collector is running, the dashboard loads, and no API/web processes or listeners remain afterward.
- [x] 5.3 Review the diff for safety constraints: no shell/external Git invocation or network in collector runtime, no symlink escape outside configured roots, no repository/index modifications, no exposed credentials/env/repo contents, no host infrastructure/deployment changes, and no commit/push/merge/archive performed.

## Workflow follow-up

- Archive the change only after explicit approval and after review requirements are satisfied.

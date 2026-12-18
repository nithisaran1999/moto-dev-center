# Proposal

## Why

The dashboard has an OpenSpec navigation entry, but it only shows a demo placeholder, so developers cannot see which discovered projects and worktrees have active or archived OpenSpec changes, how far implementation has progressed, or whether the collector data is fresh. A read-only tracker is needed to surface that progress through the existing collector and API trust boundary without adding the OpenSpec CLI as a host dependency or exposing specification contents.

## What Changes

- Extend the read-only collector to inspect `openspec/` directories inside already-discovered project main worktrees and linked worktrees using bounded, direct file reads only. No OpenSpec CLI execution, shell, network, repository writes, or symlink traversal outside authorized workspace roots.
- Parse active changes under `openspec/changes/<name>/` and archived changes under `openspec/changes/archive/<name>/` for change name, planning artifact availability, total tasks, completed tasks, progress percentage, and lifecycle state (`planning`, `implementation`, `tasks_complete`, `archived`).
- Associate every reported change with its owning project, worktree, and branch or detached-HEAD state, and deduplicate identical archived changes that appear in multiple linked worktrees of the same project.
- Add shared OpenSpec snapshot models in `crates/core` and an additive `get_openspec` method to the version 1 collector protocol, including deterministic response-size trimming with truncation reporting.
- Add an API-side OpenSpec collector client, snapshot cache and refresh task using the existing collector refresh, timeout, and staleness configuration, plus a read-only `GET /api/openspec` endpoint with disconnected, stale, and unavailable states.
- Replace the OpenSpec placeholder page with an API-backed, read-only dashboard showing progress bars, change state, project/worktree association, provenance, freshness, and distinct loading, empty, unavailable, disconnected, and stale states.
- Extend collector, API, and frontend tests and update project documentation to describe the tracker and its read-only privacy boundaries.

## Capabilities

### New Capabilities

- `openspec-discovery`: Read-only collector discovery and parsing of active and archived OpenSpec changes from discovered project workspaces, task and progress collection, lifecycle state derivation, project/worktree/branch association, archived-change deduplication, bounded scanning, symlink containment, failure isolation, and snapshot truncation.
- `openspec-api`: API collector client method, OpenSpec snapshot cache with connectivity and freshness reporting, and the read-only `GET /api/openspec` endpoint including unavailable, disconnected, stale, and older-collector compatibility behavior.
- `openspec-dashboard`: API-backed OpenSpec dashboard replacing the placeholder, with progress bars, change state, project/worktree association, provenance and freshness display, and loading, empty, unavailable, disconnected, and stale states.

### Modified Capabilities

- `host-collector`: Extend the shared snapshot/protocol contract, version 1 method set, read-only collection boundary, provenance, response-size trimming, and integration-test expectations to include additive OpenSpec snapshot collection without changing existing methods or permitting shell, network, or write access.

## Impact

- Affects `crates/core` (OpenSpec snapshot, change, artifact, state, and status contracts and protocol result/method fields), `crates/collector` (bounded OpenSpec filesystem parser, association and deduplication logic, protocol handling, tests), `crates/api` (collector client, cache/refresh task, router state and `GET /api/openspec`, tests), and `web/src/lib/openspec.svelte.ts` plus `web/src/routes/openspec/+page.svelte`.
- Affects `docs/architecture.md`, `README.md`, and collector boundary descriptions in `AGENTS.md` once implemented.
- Preserves existing Projects, Agents, host status, health, and version endpoints and their UI behavior. Task counts are progress metadata only and do not imply branch merge or deployment status.
- Does not add OpenSpec CLI execution, task descriptions, specification contents, credentials, private document contents, task or deployment mutations, change archival, persistence, authentication, or infrastructure changes.

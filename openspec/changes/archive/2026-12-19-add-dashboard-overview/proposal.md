# Proposal

## Why

The Overview page still shows bootstrap demo metrics and mock activity even though the API now exposes real host/project/agent/OpenSpec status plus real `/api/system` resource metrics and `/api/containers` Docker inventory. The landing page should become a trustworthy read-only control dashboard that aggregates those existing endpoints through the existing typed frontend stores, clearly reports partial availability and provenance, and never converts unavailable, disabled, unsupported, or truncated data into fabricated zero values.

## What Changes

- Replace the Overview page's demo metrics, demo activity, and demo badges with a unified developer control dashboard backed by the existing `GET /api/health`, `GET /api/system`, `GET /api/containers`, `GET /api/projects`, `GET /api/agents`, and `GET /api/openspec` contracts.
- Reuse the existing typed frontend stores (`system`, `containers`, `projects`, `agents`, `openspec`, `health`), `infrastructure.ts` parsers/formatting helpers, and `UsageBar` component rather than adding a collector store, backend endpoint, or duplicate collection/formatting logic.
- Add frontend-only aggregation and formatting logic with summary cards for discovered projects, linked and dirty worktrees, working/idle/stale agents, active OpenSpec changes with task progress, and running/unhealthy containers from the real container inventory.
- Add an Active development section for dirty projects/worktrees, active agents with associated project/worktree metadata, and non-archived OpenSpec changes, each linking to existing detail pages.
- Add an Infrastructure overview using real system metrics: host identity and uptime, CPU utilization/load/temperature, RAM and swap usage, configured disk mount utilization, sampling timestamps, and collector connectivity/freshness, with explicit unavailable/unsupported/not-applicable metric states.
- Add an Attention required section for disconnected collectors, stale snapshots, Git conflicts, stale agents, and unhealthy containers from the container snapshot, with explicit disabled/unsupported/unavailable notices when Docker or a source cannot be queried.
- Preserve independent loading/error states per source, partial availability when one endpoint fails, host/container provenance, and distinct unavailable/disabled/truncated/unsupported/not-applicable versus genuine-zero states with non-overlapping refresh behavior.
- Add automated tests for summary calculations (including system/container data), partial failures, freshness, navigation targets, and degraded states without adding a backend endpoint, mock data, database, or new dependency.

## Capabilities

### New Capabilities

- `dashboard-overview`: Read-only Overview dashboard aggregation of existing health, system, containers, project, agent, and OpenSpec API data, including summary metrics, active-development, infrastructure, and attention sections, provenance/freshness/degradation semantics, navigation links, refresh behavior, and tests.

### Modified Capabilities

- None.

## Impact

- Affects `web/src/routes/+page.svelte`, a new pure frontend dashboard aggregation/formatting module, and automated tests under `tests/`. Existing stores, API contracts, parsers, and detail pages remain unchanged.
- Reuses existing backend endpoints and shared frontend components (`Card`, `Badge`, `Button`, `UsageBar`); no API, collector, core contract, database, dependency, authentication, deployment, or global configuration changes.
- Remains read-only with navigation and refresh/retry only; adds no container control, agent control, mutation actions, provider-specific GitHub/GitLab behavior, or browser-side Docker/filesystem access.
- Container-collected snapshots and container-scoped resource metrics remain labeled container data and are never presented as actual host data.

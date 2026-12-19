# Design

## Context

See `proposal.md` for motivation and `specs/dashboard-overview/spec.md` for behavior requirements. The Overview route (`web/src/routes/+page.svelte`) still renders demo metrics and mock activity. The branch now provides typed stores and parsers for every source needed:

- `GET /api/health` → `web/src/lib/health.svelte.ts`/`health` store (owned by the layout).
- `GET /api/system` → `web/src/lib/system.svelte.ts`/`system` store, parsed by `web/src/lib/infrastructure.ts` (`SystemStatusResponse`, CPU/memory/swap/mount metrics with per-metric `available`/`unavailable`/`unsupported`/`not_applicable` states, identity/uptime, sample timing, provenance, truncation).
- `GET /api/containers` → `web/src/lib/containers.svelte.ts`/`containers` store, parsed by `infrastructure.ts` (`ContainersStatusResponse`, Docker `disabled`/`unsupported`/`unavailable`/`available`, running/stopped inventory, health, classification, per-container metric availability, provenance, truncation).
- Existing `projects`, `agents`, and `openspec` stores.

`infrastructure.ts` already exports pure parsers, `formatBytes`, `formatPercent`, `formatDuration`, `formatTimestamp`, `metricStatusLabel`, `environmentLabel`, `cacheWarning`, `usageBarWidth`, and `UsageBar` (`web/src/lib/components/usage-bar.svelte`) is used by the Server and Containers pages. Existing detail pages live at `/projects`, `/agents`, `/openspec`, `/worktrees`, `/server`, and `/containers`.

## Goals / Non-Goals

**Goals:**

- Aggregate all six existing API sources on the client into summary metrics, active-development lists, real infrastructure status, and attention items.
- Reuse existing typed stores, parsers, formatting helpers, and UsageBar/components; do not add a store, parser, endpoint, or duplicate collection logic.
- Make availability, freshness, truncation, Docker state, metric availability, provenance, and genuine zero values explicit and testable.
- Keep each source independent so partial failures degrade only their own sections, and keep the change read-only and dependency-free.

**Non-Goals:**

- Adding backend endpoints, collector changes, new metrics, Docker/container control, SQLx/SQLite, or any new dependency.
- Adding control actions, authentication, deployment changes, provider-specific API integration, or global configuration changes.
- Redesigning the Projects, Agents, OpenSpec, Containers, or Server pages.
- Reimplementing system/container parsing, formatting, or usage-bar rendering in Overview-specific code.

## Decisions

### 1. Frontend-only aggregation over existing typed stores

Have the Overview page consume `health`, `system`, `containers`, `projects`, `agents`, and `openspec`. No new collector-status store is needed because `/api/system` supplies host identity, uptime, provenance, and real resource metrics, and `/api/containers` supplies real Docker inventory. No backend aggregate endpoint is added: a server-side aggregate would duplicate existing response contracts, cache/freshness behavior, and tests while collection logic already lives behind the collector/API boundary. Import `infrastructure.ts` pure types/helpers and reuse `UsageBar` for resource and container metric bars rather than reimplementing parsing or formatting.

### 2. Pure, testable dashboard model separate from Svelte rendering

Create a pure TypeScript module (`web/src/lib/dashboard.ts`) that takes a plain input object containing each source's current `status`, `error`, `loading`, plus health state, and returns a complete view model:

- `summary`: project/linked-worktree/dirty counts; working/idle/stale agent counts plus total reported agents; active OpenSpec changes with aggregated tasks/progress; running/unhealthy container counts with Docker-state-aware availability. Each metric carries explicit availability (`available`, `empty`, `partial`, `unavailable`, `disabled`, `unsupported`, `unavailable_docker` or similar deterministic kinds) plus detail/reason and source provenance.
- `activeDevelopment`: dirty projects and dirty linked worktrees, active agents with workspace associations or unmatched state, non-archived OpenSpec changes with incomplete (`planning`, `implementation`) entries ordered before `tasks_complete`, and per-list loading/error/truncation/availability. Full lists retain all items for real counts; the UI preview uses the shared five-item `previewItems` cap and links to existing detail pages.
- `infrastructure`: host identity/OS/uptime, system sample/collection times, CPU utilization/load/model/cores/temperature, RAM, swap (including not-configured swap), configured disk mounts with per-mount metric availability, system connectivity/freshness/age, and optional compact connectivity/freshness summary across all sources.
- `attention`: disconnected collectors, stale snapshots with age, Git conflicts, stale agents, unhealthy containers when Docker is available, explicit disabled/unsupported/unavailable/untruncated notices for Docker/container health or missing sources.
- `provenance`: per-source environment, with system and container provenance distinguished from host data, plus a derived "contains container data" flag.
- `navigation`: exported link targets validated by tests against existing routes.
- View-model builders may reuse pure helpers from `infrastructure.ts` and existing parser-validated response types; the module must not import `$app/env/public`, Svelte runes, or browser globals so `bun test` can import it directly.

The route component remains a thin reactive projection: start/stop stores in `onMount`, derive the view model with `$derived`, and render with existing Card, Badge, Button, UsageBar, and Lucide components. Embedding calculations in the template was rejected because it is hard to test and prone to conflating zero with unavailable.

### 3. Explicit availability semantics for system, containers, and existing sources

Represent status before computing numbers:

- A source with an initial error or `status === null` is unavailable/error; metrics show "Unavailable"/error, never `0`.
- An available snapshot with an empty list or valid zero values computes genuine zeros (`0 projects`, `0 active agents`, `0 active changes`, `0 running containers` when Docker is `available`, `0 unhealthy containers` when Docker is `available`).
- `snapshot.truncated === true` marks derived counts/lists as partial and renders truncation notices. This applies to system mounts, container inventory, projects, agents, and OpenSpec.
- System per-metric availability is rendered exactly as returned: `available` shows the value, `unavailable` shows unavailable + reason, `unsupported` shows unsupported + reason, and `not_applicable` shows not applicable + reason. Swap with zero total and `not_applicable` usage shows "No swap configured"; an empty configured-mount list shows "No mount points configured"; one unavailable mount must not hide other mounts or CPU/memory metrics. CPU temperature is optional and never substituted with zero.
- Container Docker status is separate from collector connectivity/freshness: `available` enables inventory counts and unhealthy-container findings; `disabled`, `unsupported`, and `unavailable` show their Docker-level state and reason and never numeric zero counts or "no containers" claims. Per-container CPU/memory metric states likewise render their availability/reason instead of zero.
- Agent monitoring inspects `snapshot.integrations` for `pi_project_status_bridge`: `active` enables genuine counts; `disabled` renders "Monitoring disabled"; `unavailable` renders "Monitoring unavailable"; missing/unsupported renders unavailable/unsupported. `workmux_native_status` is shown only as unsupported when surfaced. The agent summary card labels working agents distinctly and reports the total reported agent count in its detail.
- Archived OpenSpec changes are always excluded from active-change counts and active lists; task totals are summed from non-archived changes only and progress is `total > 0 ? round(completed / total * 100) : 0`, with explicit "no tasks" when total is zero.

### 4. Freshness, connectivity, and provenance are independent dimensions

Do not collapse collector connectivity, snapshot freshness, Docker status, request error, and provenance into one badge:

- Each source keeps its own `collector.connected`, `collector.last_error`, `freshness`, `snapshot_age_seconds`, and `snapshot.environment`.
- Disconnected + fresh cache shows a disconnected notice without calling data stale; stale freshness shows a stale badge and age while retaining cached data.
- System resource metrics inherit the system snapshot provenance: `container` values are explicitly container-scoped development data, never native host resources; `host` values are labeled native host data. Containers snapshot provenance is labeled separately (for example container-collected snapshot vs native host Docker inventory). Mixed provenance is shown per section/source with container data clearly identified and no global "Host data" label if any displayed snapshot is container-scoped.
- Source request failure adds an attention/diagnostic item and leaves other sources unaffected.

### 5. Composition, navigation, layout, and refresh lifecycle

- Infrastructure uses `UsageBar` for CPU utilization, RAM/swap when applicable, and each configured mount, showing returned percentages/byte values or availability labels/reasons. Attention lists unhealthy containers from the `containers` snapshot (name, health) and links to `/containers`; dirty work/agents/OpenSpec link to `/projects`, `/worktrees`, `/agents`, `/openspec`; server/infrastructure context links to `/server`. Link targets live in one exported constant tested against `web/src/routes/<path>/+page.svelte`.
- Responsive layout places Attention required immediately below the summary cards and before Active development and Infrastructure overview. Summary, active-development, and infrastructure card grids use `items-start` so cards keep independent content heights rather than stretching to the tallest card, with responsive multi-column tracks (`sm`/`lg`/`xl`/`2xl`), denser gaps, and the wider `max-w-7xl` main container. Existing Card/Badge/Button/UsageBar components and theme tokens are preserved.
- Each active-development list renders `previewItems` (maximum five) and shows a "Showing X of Y" indicator plus links to Projects, Worktrees, Agents, or OpenSpec when items are capped; summary and list counts remain the real totals, and completed OpenSpec changes remain available beyond the preview and on the OpenSpec detail page.
- Refresh all calls `system.refresh()`, `containers.refresh()`, `projects.refresh()`, `agents.refresh()`, `openspec.refresh()`, and `health.check()` independently; each store's existing `#inFlight` guard prevents duplicates and no new request layer is introduced. Each source polls on its existing 15s interval. The page starts/stops system, containers, projects, agents, and openspec on mount/destroy; layout-owned `health` is not double-started. Loading indicators are per section and already-loaded data stays visible during refresh/failure.
- Remove demo imports/data from the Overview route only; leave other pages and shared components unchanged.

### 6. Testing approach

Add `tests/dashboard-overview.test.ts` using `bun test` and pure fixtures, reusing existing parser fixture shapes where useful. `just test` already runs `bun test tests`, so no test-runner dependency or recipe change is needed. Tests cover:

- Summary calculations: project/worktree/dirty counts, working/idle/stale/total agent buckets, active/archived OpenSpec tasks and incomplete-before-complete ordering, five-item preview caps with real totals, container running/unhealthy counts, available-empty genuine zeros.
- Partial failures: one source error/null while others are available; no zero-fill; independent loading/error states.
- Freshness/connectivity: fresh/stale/unavailable, age formatting, disconnected+fresh, stale+disconnected, missing snapshots.
- Degraded states: Docker `disabled`/`unsupported`/`unavailable`, truncated snapshots, system metrics `unavailable`/`unsupported`/`not_applicable`, zero swap/no mounts/unavailable mount/unsupported temperature, bridge disabled/unavailable, unmatched/unknown agents, mixed host/container provenance, unhealthy container attention and no-false-all-clear.
- Navigation and presentation: every dashboard link target resolves to an existing route; page source verifies no demo content, read-only Refresh/Retry/navigation actions, `items-start` independent heights, Attention placement below summary cards, preview limiting/link targets, and the wider responsive layout container.
- Refresh behavior is covered by reusing existing in-flight guards and verified in the manual smoke check; pure tests do not require mocking SvelteKit virtual modules.

Update `README.md` Dashboard notes and `docs/architecture.md` frontend boundary to describe the API-backed Overview dashboard and its degraded/unavailable states.

## Risks / Trade-offs

- **Six independent polls with slightly different snapshot times** → Keep per-source freshness/provenance labels rather than a synthetic global snapshot; each store's guard prevents overlap.
- **Stale or degraded Docker/system states could be mistaken for zeros** → Encode Docker status and metric availability in the view model and test every non-available state explicitly.
- **Pure-model tests do not render Svelte markup** → Keep the component a thin binding over tested pure outputs; verify responsive rendering with `just smoke-dev`, and add source-level read-only/no-demo assertions like existing page tests.
- **Client-side fan-out of six requests per poll** → All requests are existing local read-only API calls with established cadence/timeouts, and failures are isolated per source.
- **Truncated snapshots undercount** → Label derived metric cards and lists partial whenever `truncated` is true so sums are never presented as complete.
- **Docker monitoring is disabled by default** → Overview truthfully shows Docker disabled/unsupported rather than an empty healthy inventory; native-host inventory remains an explicit deployment prerequisite.

## Migration Plan

No data or backend migration is required. The change is additive in the frontend: add the pure dashboard module/tests, then replace the Overview page template using existing stores/components. Rollback removes the new module/test and restores the previous Overview page, with no API or persistence impact.

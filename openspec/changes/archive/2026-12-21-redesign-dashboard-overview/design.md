# Design

## Context

See `proposal.md` for motivation and `specs/dashboard-overview/spec.md` for required behavior.

Audit of the current frontend and contracts:

- `web/src/routes/+page.svelte` is a large read-only page driven by the pure model in `web/src/lib/dashboard.ts`. It currently renders five summary cards, an `Attention required` list, three Active development cards, and a large Infrastructure section with identity/CPU/memory/disk/connectivity cards. The page starts/stops `system`, `containers`, `projects`, `agents`, and `openspec` stores; `health` is started by the root layout. Each store uses a 5s request timeout, a 15s poll interval, and an in-flight guard.
- Existing frontend stores and pure helpers: `health.svelte.ts`, `system.svelte.ts`, `containers.svelte.ts`, `projects.svelte.ts`, `agents.svelte.ts`, `openspec.svelte.ts`, `tasks.svelte.ts`/`tasks.ts`, `ai-usage.svelte.ts`/`ai-usage.ts`, `infrastructure.ts`, `workspace-metadata.ts`, and `navigation.ts`. The existing `tasks` store is shared with the Tasks page's mutable query/filter state and mutation methods; the `aiUsage` singleton is shared with the AI Usage page and its user-selected filter query.
- Existing shared UI: shadcn-svelte `Card` family, `Badge`, `Button`, `Sheet`, `Separator`, `UsageBar`, `ConfirmDialog`, `ThemeSwitcher`, `ConnectionStatus`, `Toaster`, and Lucide icons. The root layout owns the sidebar/mobile sheet, header connection badge, theme switcher, `max-w-7xl` main container, and light/dark theme tokens. No chart library is installed.
- Existing API contracts already provide all needed data: `/api/health`, `/api/system`, `/api/containers`, `/api/projects`, `/api/agents`, `/api/openspec`, `/api/tasks`, and `/api/ai-usage`. Tasks expose status/priority/archived/sort/limit/offset query parameters (comma-separated status filters, due-date sort, max limit 200) and structured feature/error states. AI usage exposes separate `subscriptions`, `account_usage`, `project_usage`, and `integrations` sections with explicit freshness/metadata/scope states.
- Existing detail pages exist at `/tasks`, `/projects`, `/worktrees`, `/agents`, `/openspec`, `/server`, `/containers`, and `/ai-usage`. Existing tests in `tests/dashboard-overview.test.ts` combine pure-model assertions with source-level checks on the Overview page and layout.

## Goals / Non-Goals

**Goals:**

- Make Daily Focus the primary Overview section with tasks in progress, awaiting review, overdue, and approaching their due dates.
- Present Active Development (projects, worktrees, branches, agent activity, OpenSpec progress), AI Usage (provider limits/countdowns plus separate local scope), and Infrastructure (CPU, RAM, disk, containers, service health) compactly with actionable navigation.
- Highlight genuine warnings and unavailable data without redundant cards, repeated labels, or excessive explanatory text.
- Reuse existing APIs, parsers, stores, shared components, theme tokens, and in-flight guards; issue at most one request per source and avoid duplicate polling.
- Preserve truthful freshness, provenance, disabled/unsupported/unavailable/partial/stale/truncated, and genuine-zero semantics.
- Add accessibility, responsive layout, regression tests, and manual UI acceptance criteria.

**Non-Goals:**

- No backend, API, collector, publisher, database, or core contract changes; no new endpoint or service probing.
- No new chart dependency, credentials, provider login/reset-credit actions, agent execution/control, task/OpenSpec/Git/Docker mutations, deployment changes, or production mutations.
- No demo data, fabricated metrics, fake sparklines/time series, or combined account-wide/local AI usage totals.
- No redesign of detail pages or changes to their existing behavior beyond reusing their stores/helpers.

## Decisions

### 1. Frontend-only composition with existing contracts and stores

Keep the Overview as a client-side projection over existing read-only endpoints. Do not add an aggregate backend endpoint: it would duplicate cache/freshness/error semantics and existing contracts.

- Reuse `health` (layout-owned), `system`, `containers`, `projects`, `agents`, and `openspec` stores as-is, including their in-flight guards and 15s cadence.
- For Daily Focus, add a small read-only dashboard task source that reuses the existing `/api/tasks` query builder/parser/error mapping and issues one bounded request (`status=backlog,todo,in_progress,review`, `archived=exclude`, `sort=due_date`, `order=asc`, `limit=200`) with its own timeout, in-flight guard, and page-scoped polling. Do not reuse the mutable `tasks` store directly because it holds the Tasks page's filter state and mutation methods. Do not add a second task fetch on the Overview.
- For AI Usage, reuse the existing `aiUsage` store and parser. Add an optional read-only refresh/start path that requests the default unfiltered daily scope for the Overview without mutating the AI Usage page's saved filter query. The Overview uses this single response for both account-wide limits and the separate local scope summary; it does not fetch `/api/ai-usage` twice.
- Refactor `web/src/lib/dashboard.ts` (and small pure helpers as needed) into a testable view model with no SvelteKit/rune/browser imports. Keep the route component a thin reactive projection.

Alternative considered: fetch each section inside its own component/store. Rejected because it duplicates endpoint calls and in-flight guards and makes the "one request per source" rule harder to verify.

### 2. Daily Focus model and date semantics

Add a pure Daily Focus builder with an injectable "today" date for deterministic tests:

- **In progress**: active non-done tasks with status `in_progress`.
- **Awaiting review**: active non-done tasks with status `review`.
- **Overdue**: active non-done tasks whose `due_date` is strictly before today's local calendar date.
- **Approaching due date**: active non-done tasks whose `due_date` is from today through seven calendar days ahead (inclusive), not overdue.

`due_date` is a timezone-less `YYYY-MM-DD` calendar date, so compare local calendar dates derived from the browser clock rather than converting to UTC timestamps. A task may appear in both a status group and a due-date group because the facts are independent; each group is capped at a small preview (default five) while showing real totals and a link to `/tasks`.

If the API returns fewer items than its `total` (bounded response), mark Daily Focus partial/lower-bound rather than claiming complete lists. Map structured task feature errors (`tasks_disabled`, origin/configuration, storage/schema) to explicit disabled/configuration/unavailable states; never show them as zero tasks. Show last-updated/error context rather than inventing snapshot freshness. Daily Focus is read-only and links to `/tasks` for any action.

### 3. Active Development composition

Keep one Active Development section with three compact subsections driven by existing sources:

- **Projects & worktrees**: project count excluding linked worktrees, linked worktree count, dirty project/worktree counts, branch-first labels, conflicted/dirty/agent-active worktrees prioritized ahead of clean/inactive entries, links to `/projects` and `/worktrees`. Project names are not repeated on every row.
- **Agents**: working/idle/stale/total counts from effective states, working/waiting/idle/stale agents ordered by state with branch-first location labels and distinct state text (not color alone), explicit unassociated label, monitoring disabled/unavailable/unsupported distinctions, link to `/agents`.
- **OpenSpec**: non-archived changes grouped by canonical project identity (`project_path`) plus change name for truthful totals (`activeChanges` groups, `workspaceCount` unique workspaces, `workspaceOccurrences` occurrences) while preserving every workspace-qualified occurrence and branch/worktree identity in the model. Divergent progress across worktrees is exposed as a min–max range with per-workspace progress rather than hidden behind one representative value; incomplete changes ordered before `tasks_complete`, branch/worktree labels, link to `/openspec`.

Each subsection keeps its own loading, error, retry, stale, partial/truncated, disabled, and provenance state. Preserve existing preview caps and full totals. Reuse the existing pure builders in `dashboard.ts` where practical.

### 4. AI Usage limits and scope separation

Use the existing AI usage parser/formatters (`providerLabel`, `formatResetCountdown`, `formatTokenCount`, `formatInteger`, `aiUsageUiState`, etc.) and one response from `/api/ai-usage`:

- **Account-wide scope**: compact provider rows for OpenCode Go Plus (`opencode_go`) and ChatGPT/Codex (`chatgpt_codex`) showing plan/status, each returned limit window's used percentage, remaining allowance, reset countdown, and provider freshness/availability. Missing windows or disabled/unavailable/partial/stale providers show the exact state and reason; never fabricate `0%`, a reset time, or a window the provider did not return.
- **Local scope**: a separate, visibly labeled locally observed project-usage summary (for example tokens/requests and coverage) limited to opted-in participating projects. Keep it separate from account-wide limits and never sum the scopes. Preserve available-zero versus disabled/unavailable/partial/stale distinctions.
- Reset countdowns and relative dates update from a local timer; no extra API requests.
- Link to `/ai-usage` for full history, breakdowns, filters, and integrations. No credentials, login, reset-credit, or provider controls.

### 5. Infrastructure and compact warnings

Compose a compact Infrastructure section from existing snapshots:

- **Resources**: CPU utilization/load, RAM, swap when configured, configured disk mounts, and CPU temperature when available; use `UsageBar` for utilization bars and show availability labels/reasons inline. Keep identity/uptime and sample timestamps as compact context rather than a separate large card.
- **Containers**: running/stopped/unhealthy counts from real inventory when Docker is `available`; explicit Docker `disabled`/`unsupported`/`unavailable`, stale/partial bridge metadata, and truncation states; link to `/containers`.
- **Service health**: backend API status from `health`, collector connectivity/freshness per domain, and Docker availability from the container snapshot. Do not probe systemd units, network services, or add endpoints; never show healthy when the underlying state is unknown/disconnected/disabled/unsupported.
- **Warnings**: compute from existing attention logic (backend unavailable, disconnected collectors, stale snapshots, Git conflicts, stale agents, unhealthy containers, partial/truncated data, Docker unavailable). Intentionally disabled integrations (Docker disabled/unsupported, tasks disabled, agent monitoring disabled/unsupported, workspace publisher disabled, AI usage disabled) are informational inline section states and are excluded from the actionable warning list. Render a compact warning callout near the top only when there are genuine warnings/unavailable states; do not render a redundant all-clear card. Keep provenance/freshness labels attached to the data they describe rather than repeating them in multiple cards.

### 6. Layout, hierarchy, charts, and accessibility

- Page order: compact header (title, refresh all; no long paragraph), compact warning callout when needed, **Daily Focus** first as the primary actionable area, then **Active Development** and **AI Usage** in a responsive grid, then **Infrastructure**. On narrow viewports everything stacks in that order.
- Use existing `Card`, `Button`, `UsageBar`, and Lucide components with `items-start` independent card heights, dense aligned rows, flat divided lists instead of nested cards, minimal badges, and the existing `max-w-7xl` layout. Avoid redundant cards, repeated status badges/labels, and long explanatory copy; keep only necessary state/reason text and actionable links.
- Charts only where meaningful: utilization bars for CPU/RAM/disk, progress bars for subscription limits and OpenSpec progress, compact numeric/status indicators for counts. No new chart library, no decorative charts, no fabricated sparklines/time series, and no zero-filled bars for unavailable metrics.
- Accessibility: semantic heading hierarchy (`h1` → section `h2` → subsection `h3`), section regions with accessible names, discernible link/button labels, visible focus styles, keyboard-operable controls, touch-friendly targets, text labels for status (not color alone), progress bars with `aria-label`/`aria-valuenow`/`aria-valuetext`, and no horizontal overflow at narrow widths. Preserve light/dark/system themes using existing semantic tokens and status colors; respect existing reduced-motion-friendly transitions.
- Actionable navigation: each section links to its existing detail route; preview overflow shows "Showing X of Y" and a link; unavailable/error states offer retry where meaningful. Only navigation, refresh, and retry controls exist.

### 7. Polling, refresh, and lifecycle

- Overview starts/stops its page-owned sources on mount/destroy; layout-owned `health` is not double-started. Each source uses one request at a time through its in-flight guard and the existing 15s cadence (or a documented equivalent for the read-only dashboard sources).
- Refresh all calls each source independently with `Promise.allSettled` semantics; failures in one source do not block others. Already-loaded data remains visible during refresh/failure.
- Local timers update reset countdowns and calendar-date classification; they do not fetch. Teardown clears all store timers and local timers.
- Avoid duplicate requests: one request per source endpoint on the page, no overlapping refreshes, no new endpoint, and no extra fetch for local vs account-wide AI usage.

### 8. Testing and documentation

- Extend `tests/dashboard-overview.test.ts` (and task/AI usage helper tests where pure logic is added) with deterministic fixtures and injectable time, including manual-preview refinement regressions (disabled integrations informational rather than warnings, conflicted/dirty/active branch prioritization, branch-first labels, working/idle/stale agent ordering, OpenSpec project/change grouping, separate occurrence and unique-workspace counts, divergent progress visibility, workspace-qualified identities, detail navigation, theme tokens, responsive/keyboard accessibility, and flat-panel/read-only presentation):
  - Daily Focus: four categories, today/7-day/8-day/yesterday boundaries, done/archived exclusion, overlap, bounded partial (`total > items`), disabled/configuration/storage errors, loading/empty/error states, preview caps, no mutation controls.
  - Active Development: project/worktree/branch metrics, agent counts/associations/unmatched/disabled monitoring, OpenSpec active/progress/ordering, preview caps, independent source states, provenance/stale/partial.
  - AI Usage: OpenCode Go Plus and ChatGPT/Codex windows, used/remaining/reset countdown, unavailable/disabled/partial/stale, account-wide vs local scope separation and no combined total, local coverage/zero/unavailable, read-only controls.
  - Infrastructure: CPU/RAM/disk/swap/mount/temperature states, containers and Docker states, service health, genuine warnings vs no all-clear card, unavailable/partial/stale/disconnected, container vs host provenance.
  - Presentation/safety: section order, responsive/accessibility source expectations, meaningful chart/progress usage, theme tokens, navigation targets exist, no demo/fabricated content, only refresh/retry/navigation buttons, page lifecycle starts/stops timers and avoids duplicate fetch calls.
- Keep tests runnable through existing `bun test tests` and `just check`; no new dependency. Run `just check`, `just build`, and `just smoke-dev` during implementation.
- Update `README.md` Dashboard notes and `docs/architecture.md` frontend boundary to describe the redesigned Overview, data sources, scope separation, read-only boundary, and manual verification expectations.

### 9. Manual UI acceptance criteria

Implementation is not complete until a reviewer manually verifies the running dashboard (using real API data or documented degraded states, never mock/demo content):

1. **Hierarchy and density**: Daily Focus is the first primary section; Active Development and AI Usage are compact and readable side by side on a wide viewport; Infrastructure follows; warnings are visible near the top or inline; no redundant summary cards, repeated labels, or excessive paragraphs.
2. **Responsive layout**: at approximately 375px, 768px, and 1280px+ widths, sections reflow in order with no horizontal scrolling, no clipped text, usable touch targets, and independent card heights.
3. **Themes**: switch light, dark, and system themes; all text, bars, borders, badges, warnings, and links remain legible with existing theme tokens.
4. **Keyboard and screen reader**: tab through the page in logical order with visible focus; activate navigation/refresh/retry controls with keyboard; headings/landmarks are structured; progress bars expose names and values; statuses/warnings are conveyed by text, not color alone.
5. **Daily Focus states**: verify in-progress, review, overdue, due-soon, done/archived exclusion, preview overflow, loading, empty, partial bounded response, and task disabled/error states without fabricated zeros; disabled integrations must not appear as actionable warnings.
6. **Active Development states**: verify conflicted/dirty/active branches appear first with branch names emphasized, working/idle/stale agents are clearly distinct, OpenSpec changes are identified by branch/worktree with deduplicated totals across repeated worktrees, stale/partial/provenance labels remain truthful, and links to detail pages work.
7. **AI Usage states**: verify OpenCode Go Plus and ChatGPT/Codex limits, remaining allowance, reset countdowns, unavailable/disabled/partial/stale states, and clearly separated account-wide vs local scopes with no combined total or fabricated values.
8. **Infrastructure/warnings**: verify CPU/RAM/disk bars and unavailable/unsupported reasons, container counts and Docker disabled/unavailable/available states, service health, genuine warnings, no false all-clear, and host/container provenance labels.
9. **Refresh and lifecycle**: Refresh all updates sources without overlapping requests; existing data remains visible during refresh/failure; countdown/date updates do not trigger API requests; navigating away stops page-owned polling/timers.
10. **Read-only and truthfulness**: only navigation/refresh/retry controls exist; no demo data, fabricated metrics, credentials, agent execution, or mutation controls appear.

## Risks / Trade-offs

- **Bounded task query can be incomplete** → Mark Daily Focus partial when `total` exceeds returned items and link to `/tasks`; avoid extra paging requests on the Overview.
- **Local calendar-date classification can differ from UTC expectations** → Document timezone-less due-date semantics and test local today/7-day boundaries with injectable dates.
- **Shared AI usage store query state could leak filters into Overview** → Add a read-only refresh override for the default unfiltered daily scope without mutating saved AI Usage page filters, and test it.
- **Eight sources on one page could increase request fan-out** → Reuse existing stores/cadence and in-flight guards, one request per source, no new endpoint, and no extra countdown/date fetches.
- **Compactness could hide truthful degradation** → Preserve explicit labels/reasons for disabled/unavailable/unsupported/partial/stale/truncated states and test every degraded path; warnings remain visible without a redundant all-clear card.
- **Source-level presentation tests are brittle** → Pair pure-model tests with targeted source assertions for order, accessibility hooks, read-only controls, and navigation targets.

## Migration Plan

No data or backend migration is required. The change is frontend-only: add/extend pure dashboard helpers and read-only task source, update the AI usage read-only refresh path if needed, replace the Overview route composition, update tests/docs, then run `just check`, `just build`, and `just smoke-dev`. Rollback restores the prior Overview model/page/tests/docs with no API or persistence impact.

## Workflow follow-up

- Archive this change only after implementation, verification, and explicit review approval; do not archive during planning.

# Proposal

## Why

The current Overview is a read-only aggregation of status cards and long diagnostic sections. It answers "what exists" but not "what should I do today": tasks, AI usage limits, and actionable development/infrastructure signals are either absent or buried below summary counts. Developers need a compact daily workspace that surfaces focus items first, highlights genuine warnings, and preserves the existing truthfulness rules for freshness, provenance, unavailable data, and disabled integrations.

## What Changes

- Redesign the Overview page around a compact daily workspace with four primary sections: **Daily Focus**, **Active Development**, **AI Usage**, and **Infrastructure**.
- Add **Daily Focus** for tasks in progress, awaiting review, overdue, and approaching their due dates, derived from the existing read-only `/api/tasks` contract with explicit loading, disabled/configuration, error, partial, and empty states.
- Expand **Active Development** to show active projects, linked worktrees, branches, agent activity, and OpenSpec progress in one compact section with links to the existing detail pages.
- Add **AI Usage** for OpenCode Go Plus and ChatGPT/Codex usage limits, remaining allowance, and reset countdowns, while keeping account-wide subscription/account scope visibly separate from locally observed project usage and never summing them.
- Replace the large summary-card and diagnostic-card stack with **Infrastructure** focused on CPU, RAM, disk, containers, and service health (backend API, collector connectivity/freshness, Docker availability), highlighting genuine warnings and unavailable data instead of repeating status everywhere.
- Improve hierarchy, density, responsive layout, accessibility, and meaningful chart usage using existing shared components and theme tokens; remove redundant cards, labels, and excessive explanatory text.
- Reuse existing APIs, typed stores, parsers, and cached data; add only frontend read-only aggregation/source logic where needed, with one request per source, existing in-flight guards, page-scoped polling, and no new backend endpoint, credentials, permissions, agent execution, or production mutation.
- Update frontend regression tests and document manual UI acceptance criteria for responsive, theme, accessibility, degraded-state, and read-only behavior.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `dashboard-overview`: Changes the Overview behavior from a summary-card-centric status dashboard to an actionable daily workspace with Daily Focus, Active Development, AI Usage, Infrastructure, compact responsive/accessible presentation, meaningful charts, independent section states, and updated regression coverage.

## Impact

- Affects `web/src/routes/+page.svelte`, `web/src/lib/dashboard.ts`, shared frontend store/helper usage for tasks and AI usage, and `tests/dashboard-overview.test.ts` (plus task/AI usage helper tests where new pure logic is added). Documentation notes in `README.md` and `docs/architecture.md` are updated to match the redesigned Overview.
- Reuses existing `/api/health`, `/api/system`, `/api/containers`, `/api/projects`, `/api/agents`, `/api/openspec`, `/api/tasks`, and `/api/ai-usage` contracts; no API, collector, publisher, core contract, database, dependency, authentication, deployment, or production configuration changes.
- Remains read-only with navigation, refresh, and retry controls only. No task/agent/OpenSpec/Docker/container mutation or execution controls, no credentials or private content, no demo data or fabricated metrics, and no new polling of non-existent services.
- Preserves existing light/dark/system themes, host/container provenance, freshness/age, disabled/unsupported/unavailable/partial/truncated distinctions, and genuine-zero semantics.

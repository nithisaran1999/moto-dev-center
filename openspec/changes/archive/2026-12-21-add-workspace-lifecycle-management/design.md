# Design

## Context

See `proposal.md` - Why. Audit findings from the current tree:

- `crates/workspace/src/discovery.rs` already discovers projects/worktrees read-only with `gix` isolated config, bounded traversal/time/project limits, HEAD/branch/detached detection, working-tree staged/unstaged/untracked/conflict counts, and remote sanitization. It does not resolve an integration branch, compare ancestry for merge state, inspect upstream refs for unpushed work, or report activity timestamps.
- `crates/core/src/collector.rs` and `crates/core/src/workspace.rs` define the project snapshot, `ProjectWorktree`, agent snapshot/records/states, and schema-v1 workspace metadata bridge file. `ProjectWorktree` currently carries path/branch/detached/head/working-tree only. `AgentRecord` already carries reported/effective state (`working`/`idle`/`waiting`/`completed`/`error`/`stale`/`unknown`), heartbeat/status timestamps, and exact workspace association.
- `crates/workspace/src/agents.rs` already validates restricted metadata records, derives stale states, and matches exact canonical workspace paths against discovered projects/worktrees; unmatched paths are explicit. `agent-monitoring` already distinguishes idle from stale/unknown/unsupported, and the Pi bridge is opt-in while Workmux native status is unsupported.
- `crates/publisher/src/lib.rs` publishes schema-v1 snapshots with independent projects/openspec/agents domains, deterministic byte trimming, and existing least-privilege isolation. `crates/workspace/src/bridge.rs` validates real non-symlink files, ownership/group/mode/hard-link/size, schema version, and domain consistency.
- `crates/api` exposes read-only `/api/projects`, `/api/agents`, and `/api/openspec` from caches populated through the bounded collector protocol; task storage is a separate owner-only API SQLite store, disabled by default, with fail-closed config/origin checks in `crates/api/src/tasks/`. There is no combined lifecycle assessment endpoint or task-context read path for lifecycle classification.
- `web/src/routes/worktrees/+page.svelte` renders project-linked worktrees with working-tree/conflict badges; `web/src/routes/agents/+page.svelte` renders real agent records and states; `web/src/lib/workspace-metadata.ts`, `projects.svelte.ts`, and `agents.svelte.ts` preserve disabled/unavailable/stale/partial/empty/provenance states. Neither page has lifecycle filters, cleanup readiness, blocker reasons, or deep links into filtered views.
- Security constraints remain authoritative: no shell/external Git from API, no new privileged access, no repository/session/branch/worktree mutation, no Docker/tmux/SSH/Pi-private reads, no automatic cleanup, tasks disabled by default and single-operator, publisher/collector isolation unchanged.

## Goals / Non-Goals

**Goals:**

- Collect additive, optional Git lifecycle signals only where repository inspection is already authorized (workspace publisher and direct development collector), reusing one shared implementation.
- Produce deterministic, conservative, read-only lifecycle assessments with explicit unknown/stale/unavailable/truncated states and human-readable reasons/blockers.
- Combine project/agent snapshots and read-only task associations in the API without giving HTTP handlers filesystem, Git, shell, or new storage access.
- Extend existing Worktrees/Agents pages compactly with filters, reasons, cleanup candidates, and read-only navigation.

**Non-Goals:**

- Implementing any cleanup, deletion, branch/worktree/session removal, agent termination/control, task automation, merge, checkout, fetch, or orchestration execution.
- Adding authentication, multi-user ownership, new services, databases, brokers, or persistence beyond existing task read access.
- Making Workmux native status supported, reading Pi transcripts/private content, or adding Docker/tmux/SSH access.
- Changing existing API response fields/status contracts, task mutation security, publisher bridge schema version, bridge permissions, or deployment behavior.

## Decisions

### 1. Collect lifecycle signals in shared read-only discovery with additive optional fields

- Add an optional `WorktreeLifecycle` (or equivalent) contract in `crates/core` attached additively to `ProjectWorktree`, serialized with `skip_serializing_if`/defaults so snapshots without it remain valid and decode as unknown. Do not change `WORKSPACE_METADATA_SCHEMA_VERSION`; keep schema-v1 snapshot/domain structure and strict validation of any present lifecycle fields.
- Compute Git signals in `crates/workspace/src/discovery.rs` (shared by publisher and direct collector) using `gix` read-only operations only: local ref resolution, bounded ancestry/ahead comparison, and metadata stat timestamps. Never fetch, contact remotes, spawn processes, run filters/hooks, or write refs/index/worktree files.
- Distinguish `merged`/`unmerged`/`unknown` and `none`/`some`/`unknown` with sanitized bounded reasons; cap commit-graph work within existing discovery limits/time so one worktree cannot blow the scan budget. When a check fails or is unsupported, report unknown for that state and keep existing discovery metadata working.

### 2. Resolve a project-specific integration branch deterministically

- Precedence:
  1. Explicit validated per-project override from publisher/collector configuration (optional map keyed by canonical absolute project path; syntax/ref validated at startup; no implicit default/hardcoded branch).
  2. Bounded read of the project's regular non-symlink `.workmux.yaml` top-level `base_branch` scalar (size/control/symlink checked; malformed/unsafe ignored as unresolved reason, never a YAML evaluation/execution).
  3. Local symbolic `refs/remotes/origin/HEAD` target.
  4. Main worktree checked-out branch when valid.
  5. Otherwise unresolved/unknown.
- Merge comparison resolves the named branch against local refs (local branch or corresponding `origin` remote-tracking ref as defined by the source), never network. Missing ref, shallow history, or failed resolution yields `unknown` with reason; never fall back to `main`.

### 3. Keep activity/abandonment and cleanup readiness in the API assessment layer

- Publisher/collector reports raw observable facts: working-tree summary, integration branch/merge state, unpushed state, and last observed activity timestamp from bounded Git/filesystem metadata (HEAD commit committer time plus worktree/index/HEAD metadata mtimes; no file content).
- The API assessment derives activity and cleanup readiness from cached project/agent snapshots + task context, so it can account for agents and task associations without publisher access to the task database.
- Lifecycle states:
  - Worktree Git state: `conflicted` overrides `dirty`; otherwise `clean`/`dirty`/`unknown`.
  - Activity: `active` when an associated working/waiting agent exists, an associated non-archived task is `in_progress`/`review`, or last observed activity is within the documented active window (24h default); `potentially_abandoned` when inactive beyond the documented abandonment threshold (14d default) with fresh context proving no active agent/task; otherwise `inactive`; `unknown` when required context is missing/stale/truncated/unavailable. Thresholds are documented constants in core for this change, not hidden UI heuristics.
  - Agent lifecycle: preserve existing effective/reported states and expose a filterable lifecycle grouping (`working`, `idle`, `stale`, `unknown`, plus existing `waiting`, `completed`, `error`); association stays exact canonical path equality only.
- Cleanup readiness:
  - `not_applicable` for project main worktrees (never candidates).
  - `ready` only for linked worktrees when project/agent/task contexts are fresh/available/non-truncated, Git state `clean`, resolved merge state `merged`, resolved unpushed state `none`, integration branch resolved, no blocking associated agent, and no non-archived associated task. It remains a read-only candidate label.
  - Blockers include: main worktree, dirty/uncommitted/untracked, conflicts, unmerged, unknown merge status, unknown/unresolved integration branch, unpushed or unknown unpushed state, associated non-archived task, associated working/waiting/idle/stale/unknown agent (idle is explicitly blocking, never safe to terminate), stale/disconnected/truncated/unavailable project snapshot, disabled/unavailable/unsupported/truncated agent context, and disabled/unavailable/incompatible task context. Any missing prerequisite produces `blocked` or `unknown` with specific reasons, never `ready`.
- Task read access: only when task service is `Ready`; enumerate bounded active/non-archived associations read-only. Disabled/misconfigured/unavailable/incompatible state is explicit context (`task_context` not available) and never opens disabled storage or returns empty-as-proof. No task mutation/config change; logging omits task titles/descriptions/paths.

### 4. Add one derived read-only API endpoint; preserve existing endpoints

- `GET /api/workspace-lifecycle` returns: generated timestamp; context summary (project snapshot freshness/connectivity/age/truncated/environment, agent snapshot freshness/connectivity/age/truncated/environment/integration statuses, task context state, workspace metadata status); assessments for discovered worktrees and agents; and nested cleanup readiness with reasons. HEAD/GET are read-only; no mutation method routes are added.
- The handler reads only `AppState` caches and the validated task read path; no filesystem/Git/process/network access. Existing `/api/projects`, `/api/agents`, `/api/openspec`, task routes, unknown `/api` 404 behavior, and response fields remain unchanged.
- Bound output by existing project/agent snapshot bounds; never leak secrets, repository contents, task descriptions, or private data.

### 5. Extend existing Worktrees/Agents pages with shared lifecycle helpers and deep links

- Add `web/src/lib/lifecycle.ts` (strict allowlist parsing, classification/filter/label/reason and query-param helpers) and `lifecycle.svelte.ts` (timeout/abort/polling store with retry, no mutations), mirroring existing store conventions.
- Extend Worktrees/Agents pages with compact lifecycle filters, badges, blocker/reason lists, associated context, and read-only links. Existing base stores remain so a lifecycle API failure shows a degraded notice without discarding existing metadata. No delete/cleanup/terminate/assign/message/merge/checkout controls; no new theme system; use existing Card/Badge/Button/Lucide and accessible text labels.
- Add safe query-parameter deep links and target filtering: `/worktrees?worktree=<canonical>&project=<canonical>&lifecycle=<filter>`, `/agents?workspace=<canonical>&lifecycle=<filter>`, `/tasks?worktree=<canonical>` or `/tasks?project=<canonical>`. Target pages validate parameters against known snapshots/filters; malformed/unknown values are ignored/safe-empty and never treated as mutations or trusted paths.

### 6. Tests and manual acceptance

- Rust workspace/discovery tests: temporary Git repos/worktrees for non-`main` integration branches (override, `.workmux.yaml`, `origin/HEAD`, main branch), merged/unmerged, dirty/untracked/conflicted, detached, upstream/unpushed/missing-upstream, shallow/missing refs, timeout/bounds, `.workmux.yaml` safety, no-mutation/no-process assertions.
- Core/publisher/bridge/collector tests: additive optional serialization, legacy snapshot compatibility, strict malformed/oversized lifecycle rejection/unavailable, schema-v1 preservation, publisher isolation/atomic/permission checks, collector direct/bridge passthrough.
- API tests: fixture caches/temp task store covering all states/blockers, idle/stale/unknown agent blocking, task available/disabled/unavailable/incompatible, stale/disconnected/truncated contexts, provenance, existing endpoint compatibility, read-only methods/no shell.
- Frontend tests in `tests/` covering parsing/filtering/labels/query deep links, Worktrees/Agents rendering, idle not-safe messaging, degraded states, themes/compact conventions, and absence of mutation/agent-control actions.
- Manual acceptance criteria documented in tasks/README/docs: on host with real publisher/collector isolation, verify real worktrees show correct integration branch/merge/unpushed/dirty/conflict/activity states; verify cleanup candidates remain read-only with explainable blockers; verify idle agents block readiness and are not labeled safe to terminate; verify disabled/unavailable/stale task/agent/project contexts show unknown/blocked; verify deep links/filters and themes; verify no processes/listeners left and no repository/ref/task/agent mutation.

## Risks / Trade-offs

- **Incorrect integration branch resolution could mislabel merge status** → Require explicit override first, deterministic documented fallback, unresolved refs become `unknown` (never ready), and tests cover non-`main` branches and conflicting sources.
- **Stale or shallow local refs could mislead merge/unpushed status** → Never fetch; detect shallow/missing refs/timeouts as unknown; require fresh snapshots for `ready`; preserve snapshot freshness/provenance.
- **Conservative readiness may block candidates when task/agent context is disabled** → Intended safety trade-off: never claim ready without evidence; UI explains exact blocker and how to enable context manually.
- **Abandonment heuristics could be mistaken for proof** → Label as `potentially_abandoned`, require inactivity threshold plus fresh absence of active signals, show reasons/timestamps, never offer deletion.
- **Lifecycle data could bloat snapshots/computation** → Reuse existing discovery bounds, cap graph traversal, add bytes validation/trimming, keep additive optional fields and existing truncation semantics.
- **Query deep links could be abused or mis-handle paths** → Validate against canonical discovered paths and allowlisted filters; encode paths; never treat params as commands or mutations.
- **Idle agents could be accidentally treated as idle-safe** → Explicit API blocker and UI label/message plus regression tests asserting idle blocks cleanup readiness and no terminate control exists.

## Migration Plan

1. Land additive core contracts with optional/default lifecycle fields and strict bridge validation; keep schema-v1 compatibility so old/new snapshots decode with unknown lifecycle where absent.
2. Extend shared discovery with bounded local lifecycle collection and tests; publisher/collector passthrough without changing isolation, permissions, or service units/config requirements (aside from optional validated integration-branch override if configured).
3. Add API assessment module/endpoint and read-only task context access; test fail-closed disabled/unavailable/stale paths and compatibility.
4. Add frontend lifecycle parsing/store/helpers and extend Worktrees/Agents pages + target query filtering; add regression tests.
5. Update documentation (README, `docs/architecture.md`, deployment/security notes as needed) and run `just check`, `just build`, `just test-workspace`, `just openspec-validate add-workspace-lifecycle-management`, plus non-destructive `just worktree-check`/manual smoke as appropriate. No production deployment, cleanup, or mutation is part of this change.

## Open Questions

- None requiring changes to specs, approach, or task breakdown. Exact active/abandonment threshold values (24h/14d defaults) are documented constants for this change and can be adjusted later without changing the classification contract or safety rules.

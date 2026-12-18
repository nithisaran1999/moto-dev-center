# Design

## Context

See `proposal.md` for motivation and the capability specs for observable contracts. The collector (`crates/collector`) already discovers configured-root Git repositories and linked worktrees with bounded, read-only inspection (`discovery.rs`), collects opt-in agent metadata, and serves version 1 newline-delimited JSON over a Unix domain socket. `crates/core` owns the shared snapshot, protocol, and status contracts. The API (`crates/api`) owns per-domain snapshot caches, refresh tasks on one collector cadence, and read-only endpoints for host status, projects, and agents. The frontend (`web/`) uses typed Svelte 5 stores and a `SectionPlaceholder` on `/openspec`.

Constraints carried into this design:

- No OpenSpec CLI, shell, external program, network, Docker/tmux socket, or repository/OpenSpec file writes in collector runtime.
- Collector reads remain bounded and confined to explicitly configured project roots; symlink traversal outside those roots is forbidden.
- Protocol version 1 stays additive and backward compatible; the response limit remains `MAX_RESPONSE_BYTES = 65_536`.
- Existing Projects, Agents, host status, health, and version behavior must remain intact.
- Snapshot metadata must not include task descriptions, specification/proposal/design text, credentials, or private documents.
- Completed tasks and archived state do not prove a branch was merged or deployed.

## Goals / Non-Goals

**Goals:**

- Reuse project discovery results as the authority for authorized project paths, linked worktrees, and branch/detached state, so OpenSpec inspection never performs an independent filesystem search.
- Parse the fixed OpenSpec directory layout and Markdown task checkboxes directly with deterministic counts, states, association, archived deduplication, bounds, and failure isolation.
- Extend the existing protocol, cache, endpoint, and Svelte store patterns symmetrically with the existing projects and agents implementations.
- Make all failure and degraded states (malformed files, symlinks, truncation, disconnected collector, stale snapshot, unavailable data) truthful and testable with temporary fixtures.

**Non-Goals:**

- Running or reproducing the full OpenSpec CLI implementation, schema validation, or lifecycle commands.
- Reading or returning proposal, design, spec, or task text beyond counting task checkboxes and probing artifact existence.
- Detecting Git branch merges, archive state consistency across branches, or deployment status.
- Adding persistence, background indexing, or a single combined collector request for all snapshots.
- Adding frontend filtering, sorting preferences, task management, change editing, archival, or deployment actions.

## Decisions

### Collector module and configuration

- Add `crates/collector/src/openspec.rs` exposing `OpenSpecCollectionConfig`, `OpenSpecCollectionError`, `collect_openspec`, and a time-injectable helper for tests. It receives the existing `ProjectDiscoveryConfig` and first calls `collect_projects`; it does not add new roots or scan arbitrary directories.
- OpenSpec inspection never needs a second root configuration. It inspects only the canonical project main worktree and each linked worktree returned by project discovery, re-checking that each canonical workspace path starts with a canonicalized configured root as defense in depth.
- Add bounded OpenSpec settings, wired through collector `Config` and `ServerConfig`:
  - `MOTO_OPENSPEC_MAX_CHANGES` (default `200`): maximum change directories processed across the snapshot.
  - `MOTO_OPENSPEC_MAX_FILE_BYTES` (default `32768`): maximum bytes read from `tasks.md`; known artifact files are only probed for regular-file availability, not read for content.
  - `MOTO_OPENSPEC_TIMEOUT_MS` (default `750`): overall OpenSpec collection budget, including the nested project discovery call.
- Validate these values as positive like existing discovery/agent bounds; invalid values fail collector startup. Clone the project discovery config for the nested call with its timeout clamped to the remaining OpenSpec deadline, so total OpenSpec work stays bounded below the default 1000 ms API request timeout.

### Shared contracts and protocol extension

- Add to `crates/core`:
  - `OpenSpecChangeState` (`planning`, `implementation`, `tasks_complete`, `archived`) and `OpenSpecWorkspaceKind` (`main_worktree`, `linked_worktree`).
  - `OpenSpecArtifactAvailability` with booleans for `proposal`, `design`, `specs`, and `tasks`.
  - `OpenSpecWorkspaceAssociation` with owning `project_name`, `project_path`, `workspace_path`, `workspace_kind`, optional `branch`, and `detached_head`.
  - `OpenSpecChange` with `name`, `state`, artifact availability, `total_tasks`, `completed_tasks`, `progress_percent`, and workspace association.
  - `OpenSpecSnapshot` with `collected_at_unix_ms`, `environment`, `changes`, and `truncated`.
  - `OpenSpecStatusResponse` with collector connectivity, freshness, snapshot age, and optional snapshot.
- Extend `ProtocolMethod` with a variant serialized exactly as `get_openspec`, `ProtocolResult::Ok` with an optional `openspec` payload omitted when absent, and `ProtocolResponse::ok_openspec`. Keep all existing constructors and payload omission behavior compatible.
- Add collector handling for `get_openspec`; unrecoverable collection errors return structured `collection_failed` without terminating the collector. Add deterministic response trimming (`fit_openspec_response`): serialize the response, pop trailing changes and set `truncated = true` until it fits the response limit. Trailing changes are removed whole, never partially serialized.
- Extend protocol logging with counts, provenance, and truncation only; do not log change text or artifact contents.

### OpenSpec layout, parsing, and progress semantics

- From each authorized workspace, the collector probes the fixed layout without following symlinks:
  - `openspec` must be a non-symlink directory; `openspec/changes` must be a non-symlink directory.
  - Active changes are non-hidden direct child directories of `openspec/changes`, excluding `archive`; files and symlinks are ignored.
  - Archived changes are non-hidden direct child directories of `openspec/changes/archive`; files and symlinks are ignored.
  - Known artifacts inside a change directory are `proposal.md`, `design.md`, `tasks.md`, and `specs/`; availability checks require non-symlink regular files, and `specs` requires a non-symlink directory containing at least one bounded direct child directory with a non-symlink regular `spec.md`.
- Only `tasks.md` content is read, using a bounded read capped at `MOTO_OPENSPEC_MAX_FILE_BYTES`. Task parsing scans Markdown list checkbox lines with optional indentation and unordered (`-`, `*`, `+`) or ordered list markers followed by `[ ]`, `[x]`, or `[X]` and a following space or line end. Other lines are ignored. `total_tasks` counts all recognized checkboxes and `completed_tasks` counts checked ones. Missing, unreadable, oversized, or invalid-UTF-8 task files are treated safely as zero counts rather than aborting the change or snapshot.
- `progress_percent` is computed as floor(`completed_tasks * 100 / total_tasks`), and `0` when `total_tasks == 0`. `tasks_complete` requires at least one task and all tasks checked; active changes with zero completed tasks (or no tasks) are `planning`, active changes with partial completion are `implementation`, and anything under `changes/archive` is `archived` regardless of counts.
- Artifact availability is metadata only (`proposal`, `design`, `specs`, `tasks` booleans); file contents other than `tasks.md` are never read.

### Bounds, symlink containment, and failure isolation

- Reject symlinks at `openspec`, `changes`, `archive`, each change directory, `specs`, and each probed artifact file. Check `symlink_metadata` before opening/reading; reject non-regular files for artifacts and non-directories for change directories. Because project discovery already canonicalizes and confines workspaces, re-check canonical workspace containment under canonical configured roots before any OpenSpec probe.
- Enforce maximum change count, maximum task-file bytes, maximum `specs` directory entries probed per change (small fixed cap), and the overall deadline. Hitting a bound sets `truncated = true` and returns the partial snapshot already collected. Individual unreadable/malformed/invalid entries are skipped with debug/warn logging without its path contents, and do not stop other workspaces.
- Never open files for write, create directories, call external programs, or deserialize repository/OpenSpec config that could trigger helpers. All probes use direct standard-library filesystem metadata/read APIs.

### Association, deduplication, and ordering

- Build workspace entries from project discovery: main worktree plus every linked worktree, each carrying project name/path, workspace path/kind, branch or detached state.
- Active changes are collected per workspace and are never deduplicated across worktrees, because branches can have different progress. Archived changes are deduplicated per owning project when archived directory name and artifact/task metadata are equivalent; the representative association prefers the main worktree, then the lexicographically smallest canonical workspace path. Archived entries with differing metadata remain separate.
- Sort final changes deterministically by `project_path`, `workspace_path`, `name`, then `state` and task counts so response trimming is stable. Empty discovery returns an empty valid snapshot with `truncated = false`.

### API cache and endpoint

- Mirror the existing `ProjectCache`/`AgentCache` pattern in `crates/api/src/openspec.rs` with `OpenSpecCache`, `refresh_openspec_once`, and `spawn_openspec_refresh_task`, sharing the existing collector refresh interval, request timeout, and stale threshold. Failed refreshes retain the last successful snapshot, mark OpenSpec connectivity false, and record the latest error.
- Add `CollectorClient::fetch_openspec()` using the existing bounded request/response/version/id checks and structured error mapping.
- Add `GET /api/openspec` returning `OpenSpecStatusResponse` with HTTP 200 for fresh, stale, disconnected, and unavailable states. Add the cache to router state, `run()` refresh/shutdown wiring, and a full-cache router constructor; preserve existing router helper signatures and endpoint behavior for health, version, collector status, projects, and agents.
- No new API environment configuration is introduced; OpenSpec refresh uses the existing collector socket, refresh cadence, timeout, and staleness settings.

### Dashboard integration

- Add `web/src/lib/openspec.svelte.ts` as a typed Svelte 5 store mirroring the projects/agents stores: validate response shape defensively, fetch `${PUBLIC_API_BASE_URL}/api/openspec`, use a request timeout/abort, poll on the existing cadence, and expose loading/error/status state with no mock fallback.
- Replace `web/src/routes/openspec/+page.svelte` placeholder with a read-only page:
  - Header badges for host/container provenance and freshness, Refresh button, and summary counts computed from real data.
  - Distinct loading, API error, unavailable snapshot, empty snapshot, disconnected-with-cache, stale, and truncated states, plus provenance banner for container data.
  - Changes grouped or listed with owning project, workspace path/kind, branch or detached label, state badge, artifact availability badges, `completed / total` task counts, and an accessible progress bar driven by `progress_percent` (clamped 0–100). `tasks_complete` is labeled distinctly and not as merged/deployed; archived changes are labeled archived.
  - Only Refresh/Retry controls; no mutation or deployment actions.

### Testing strategy

- Collector unit tests use temporary workspaces/fixtures to cover active/archived detection, artifact availability, task counting (checked/unchecked/malformed/zero tasks), progress rounding, all four states, linked-worktree association, archived deduplication including differing metadata, symlink escape rejection, oversized/unreadable files, bounds/truncation, deterministic ordering, no-content serialization, unchanged files after collection, and host/container provenance.
- Collector integration tests use real temporary Unix sockets and temporary Git repositories/worktrees with direct OpenSpec fixtures (no OpenSpec CLI) for `get_openspec`, existing `get_snapshot`/`get_projects`/`get_agents` compatibility, malformed/unknown/oversized requests, and response-size trimming.
- API unit tests cover `OpenSpecCache` freshness boundaries, failure retention, and endpoint statuses; integration tests use fake Unix socket collectors for fresh, stale, disconnected, unavailable, timeout, malformed, oversized, unsupported-method, and cached-retention cases while asserting existing endpoints remain unchanged.
- Frontend verification uses `svelte-check`, formatting/lint/build checks, and a smoke run of the dashboard against real API responses and the unavailable state. No frontend test framework is introduced.

## Risks / Trade-offs

- [Markdown task parsing may diverge from future OpenSpec task syntax] → Parse only the documented checkbox subset, tolerate malformed/unknown lines, keep counts deterministic, and add explicit fixture tests; the tracker is progress metadata, not authoritative lifecycle management.
- [Archived content differs across linked worktrees] → Deduplicate only identical archived directory names with equivalent metadata and keep differing entries; duplicates with same name but different progress remain truthful rather than silently merged.
- [Nested project discovery plus OpenSpec reads could approach the API request timeout] → Use an overall OpenSpec deadline, clamp nested discovery timeout to the remaining budget, enforce small change/file bounds, and return a truncated partial snapshot; default 750 ms budget leaves margin under the default 1000 ms API timeout.
- [Path race between metadata validation and read] → Reject symlinks on every probed component and verify canonical containment; bounded reads limit exposure, and this single-user local collector already relies on restricted filesystem ownership. No privileged or write access is added.
- [Additional collector snapshot request increases background socket traffic] → Reuse the existing cadence and bounded protocol; each domain remains isolated so one failure or older collector does not break Projects/Agents/OpenSpec peers. A future combined snapshot can be considered if traffic becomes a concern.
- [Response trimming drops later changes] → Remove only whole trailing changes, mark `truncated`, and surface the notice in the UI; ordering is deterministic so repeated snapshots trim consistently.

## Migration Plan

- Additive protocol and shared types require no data migration. If the API is upgraded before the collector, `get_openspec` returns `unsupported_method` and only the OpenSpec endpoint reports unavailable/disconnected while all existing endpoints continue. If the collector is upgraded first, older API clients simply do not call the new method.
- Deploy the API, collector, and static frontend together for full functionality; restart processes to pick up the new collector configuration defaults. Rollback is a code/process rollback only: no repository, OpenSpec, or database files are modified or persisted by this feature.

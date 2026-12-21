# Spec Delta

## ADDED Requirements

### Requirement: Read-only workspace lifecycle endpoint
The API SHALL expose read-only `GET /api/workspace-lifecycle` returning lifecycle context, linked-worktree assessments, agent lifecycle assessments, and conservative cleanup readiness with structured reasons/blockers. It SHALL derive results only from existing cached project/agent snapshots, publisher status, and read-only task associations, MUST NOT read repositories or execute Git/shell/network/agent operations, and MUST preserve all existing endpoint contracts.

#### Scenario: Lifecycle endpoint returns assessments from cached snapshots
- **WHEN** a client requests `GET /api/workspace-lifecycle` while fresh project and agent snapshots and available task context are cached
- **THEN** the API returns HTTP 200 with worktree lifecycle classifications, resolved integration branch information, agent lifecycle associations, cleanup readiness and reasons, and source freshness/provenance

#### Scenario: Existing endpoints remain unchanged
- **WHEN** the lifecycle endpoint is queried, disabled, or unavailable
- **THEN** `/api/projects`, `/api/agents`, `/api/openspec`, task endpoints, health, version, collector status, and unknown `/api` JSON 404 behavior retain their existing contracts and status codes

#### Scenario: Lifecycle endpoint is strictly read-only
- **WHEN** a client uses GET/HEAD or attempts other methods on lifecycle routes
- **THEN** no repository, task, agent, worktree, branch, session, file, or configuration state changes, and no unsupported mutation route is introduced

### Requirement: Task association context in lifecycle API
Lifecycle assessment SHALL read task associations without mutating task storage and SHALL report task context as available, disabled, unavailable, or incompatible. When task context is unavailable it MUST NOT fabricate zero tasks or open disabled/invalid storage, and MUST NOT classify affected worktrees as cleanup-ready. Responses/logs SHALL omit task descriptions and sensitive task content beyond bounded identifiers/status/association context.

#### Scenario: Associated tasks are accounted for conservatively
- **WHEN** task storage is available and an active non-archived task references a worktree
- **THEN** the worktree assessment includes the task association context and a blocker that prevents cleanup-readiness `ready` without modifying the task

#### Scenario: Disabled or unavailable task storage fails closed
- **WHEN** tasks are disabled by default, misconfigured, schema-incompatible, or temporarily unavailable
- **THEN** lifecycle reports explicit task context unavailable/disabled, does not return an empty task context as proof of no tasks, and prevents cleanup-ready classification

#### Scenario: Task errors and logs are sanitized
- **WHEN** task lookup fails or lifecycle responses/logs are produced
- **THEN** no task title/description, SQL, storage path, secret, or stack detail is leaked and existing task API security behavior remains unchanged

### Requirement: Lifecycle API state, freshness, and blocker semantics
Lifecycle API responses SHALL preserve collector connectivity, project/agent/snapshot freshness and age, publisher/bridge status, truncation, host/container provenance, and explicit unknown reasons. Stale, disconnected, unavailable, disabled, unsupported, truncated, or partial inputs MUST be distinguishable and MUST prevent any affected worktree from being reported cleanup-ready.

#### Scenario: Degraded inputs are explicit and never ready
- **WHEN** project/agent snapshots are stale, unavailable, disconnected, truncated, unsupported, or agent monitoring is disabled
- **THEN** the API reports those states with reasons and affected cleanup readiness is `unknown` or `blocked`, never `ready` or an empty success implying no work

#### Scenario: Idle agents block cleanup in API
- **WHEN** a worktree assessment includes an associated fresh idle agent
- **THEN** the API reports a blocking reason for the idle agent and does not mark the worktree ready or label the agent safe to terminate

#### Scenario: Provenance is preserved through lifecycle response
- **WHEN** source snapshots report host or container provenance
- **THEN** lifecycle responses preserve the source provenance and never relabel container data as host data

### Requirement: Lifecycle API regression tests
Lifecycle API tests SHALL use temporary task storage, fixture caches, and deterministic clocks/snapshots to cover ready/blocked/unknown/not-applicable states, all blockers, stale/truncated/disabled contexts, task disabled/unavailable behavior, agent idle/stale/unknown blocking, provenance, read-only method semantics, existing endpoint compatibility, and no filesystem/Git/shell access.

#### Scenario: Lifecycle API fixture matrix passes
- **WHEN** lifecycle API tests run
- **THEN** they verify every assessment/blocker/degraded/compatibility/read-only case without reading real repositories, task databases, agent directories, or production services

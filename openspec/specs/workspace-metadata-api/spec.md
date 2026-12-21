# workspace-metadata-api Specification

## Purpose

Defines additive workspace publisher and bridge status on the existing read-only API contracts so consumers can distinguish disabled, unavailable, stale, partial, and genuinely empty published workspace metadata without breaking existing endpoint fields or provenance.

## Requirements

### Requirement: Additive publisher status on workspace endpoints
The API SHALL preserve existing fields and HTTP status behavior of `GET /api/projects`, `GET /api/agents`, and `GET /api/openspec` while exposing additive workspace publisher/bridge metadata status when the collector supplies it or when bridge mode is reported. Endpoints MUST continue returning HTTP 200 with existing collector connectivity, freshness, snapshot age, error, snapshot, truncation, and provenance fields.

#### Scenario: Existing response fields remain compatible
- **WHEN** a client consumes a workspace endpoint from the updated API
- **THEN** all previously documented fields retain their meaning and additive workspace publisher status does not replace or remove them

#### Scenario: Older collector remains supported
- **WHEN** an older collector does not support publisher bridge metadata
- **THEN** workspace endpoints continue serving existing responses and report publisher bridge status as disabled or unavailable rather than failing

### Requirement: Workspace states are distinct in API responses
API workspace responses SHALL expose explicit publisher and domain states that distinguish disabled bridge configuration, unavailable publisher/bridge data, stale publisher data with age, partial or truncated collection, and an available fresh empty result. It MUST NOT represent an unavailable or disabled publisher as a successful empty project, agent, or OpenSpec list.

#### Scenario: Disabled bridge is not empty data
- **WHEN** the collector reports bridge mode disabled
- **THEN** the API exposes publisher status disabled and does not present the missing data as zero projects, zero agents, or zero changes

#### Scenario: Unavailable publisher is not zero
- **WHEN** the collector reports the bridge snapshot missing, unsafe, malformed, or rejected
- **THEN** the API exposes unavailable publisher status with the sanitized reason and no fabricated empty snapshot

#### Scenario: Stale publisher data remains stale
- **WHEN** the collector reports a readable snapshot whose publisher age exceeds the stale threshold
- **THEN** the API preserves the snapshot while exposing stale publisher freshness and age

#### Scenario: Partial or truncated state is preserved
- **WHEN** the collector reports partial domain failure or `truncated: true`
- **THEN** the API preserves that partial/truncated status alongside any returned data

#### Scenario: Genuine empty data is represented as empty
- **WHEN** a fresh publisher snapshot reports an available domain with an empty list and no truncation or partial failure
- **THEN** the API returns a successful available empty snapshot distinguishable from disabled or unavailable states

### Requirement: Publisher and collector freshness remain distinguishable
The API SHALL keep collector connectivity/cache freshness separate from publisher snapshot availability and freshness. A collector disconnect with cached workspace data SHALL retain previous behavior and cached snapshots visibly connected-false/stale as before, while a connected collector reporting unavailable or stale publisher metadata SHALL not be mislabeled as a disconnected collector.

#### Scenario: Connected collector reports unavailable publisher
- **WHEN** the collector socket is reachable and returns a valid callback reporting publisher unavailable
- **THEN** collector connectivity remains true while publisher availability is unavailable

#### Scenario: Disconnected collector with cached snapshot
- **WHEN** the collector socket becomes unreachable after a successful workspace refresh
- **THEN** existing connectivity false, retained snapshot, latest error, and freshness behavior are preserved alongside any last publisher status

### Requirement: Published provenance preserved through API
API workspace responses SHALL preserve the environment provenance and collection/publication timestamps from the publisher snapshot through the collector, including host provenance for native production data and container provenance for development fixture data. The API MUST NOT overwrite provenance with its own environment.

#### Scenario: Native published data remains host provenance
- **WHEN** the collector returns a published workspace snapshot with host provenance
- **THEN** `GET /api/projects`, `GET /api/agents`, and `GET /api/openspec` return host provenance unchanged

#### Scenario: Container test data remains container provenance
- **WHEN** the collector returns a published workspace snapshot with container provenance
- **THEN** API responses preserve container provenance and never relabel it as host data

### Requirement: Worktree metadata served from project snapshots
The API SHALL serve linked worktree metadata only as part of the existing project discovery snapshot contract, including owning project, canonical path, branch or detached-HEAD state, commit, working-tree summary, and conflict state. It MUST NOT introduce a separate repository-reading endpoint or duplicate discovery path.

#### Scenario: Linked worktrees accessible through projects API
- **WHEN** a fresh published project snapshot contains projects with linked worktrees
- **THEN** `GET /api/projects` returns those worktrees attached to their owning projects with existing metadata fields

#### Scenario: No linked worktrees is genuinely empty
- **WHEN** a fresh available project snapshot contains a project with an empty worktree list and no truncation
- **THEN** the API reports no linked worktrees for that project without fabricating worktree entries

### Requirement: Workspace API integration tests
Automated API tests SHALL use fixture collector responses over temporary Unix domain sockets to verify additive publisher status, existing field compatibility, disabled/unavailable/stale/partial/empty distinctions, collector-disconnect retention, worktree passthrough, and host/container provenance without external services.

#### Scenario: Workspace API state matrix is tested
- **WHEN** the API workspace test suite runs
- **THEN** it verifies every required publisher state, existing contract compatibility, and provenance case using deterministic fixtures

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

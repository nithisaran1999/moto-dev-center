# workspace-lifecycle Specification

## Purpose

Defines safe, read-only visibility into Git worktree and coding-agent lifecycle state across all discovered projects, including conservative cleanup readiness, blocker explanations, explicit unknown/stale handling, and strict no-mutation boundaries that can support future orchestration.

## Requirements

### Requirement: Read-only lifecycle assessment
The system SHALL derive worktree and agent lifecycle visibility only from published project snapshots, published agent snapshots, and read-only task associations. It MUST NOT read repository files, execute Git or shell commands, use the network, control agents, or mutate worktrees, branches, sessions, tasks, OpenSpec changes, or files.

#### Scenario: Lifecycle assessment reads only published and task context
- **WHEN** a lifecycle assessment is requested
- **THEN** every classification and reason is derived from cached project/agent snapshots and existing task associations without repository, process, network, or mutation operations

#### Scenario: No cleanup or agent control action exists
- **WHEN** a consumer views lifecycle assessments, cleanup candidates, or blockers
- **THEN** the lifecycle API/presentation exposes no worktree/branch/session/file/task deletion, cleanup execution, agent termination/prompt, or creation action; manual CLI guidance is separate and the Dashboard remains read-only

### Requirement: Worktree lifecycle classification
Each discovered linked worktree SHALL be classified with explicit Git state (`clean`, `dirty`, `conflicted`, or `unknown`), merge state (`merged`, `unmerged`, or `unknown`), unpushed state (`none`, `some`, or `unknown`), activity state (`active`, `inactive`, `potentially_abandoned`, or `unknown`), and bounded reasons for non-obvious classifications.

#### Scenario: Clean merged worktree is classified
- **WHEN** a linked worktree has no staged, unstaged, untracked, or conflicted changes and its HEAD is merged into the resolved integration branch
- **THEN** it reports Git state `clean` and merge state `merged` with its resolved integration branch source

#### Scenario: Dirty or conflicted worktree is classified
- **WHEN** a linked worktree has staged, unstaged, or untracked changes or unresolved conflicts
- **THEN** its Git state is `dirty` or `conflicted` respectively and the change summary is preserved

#### Scenario: Detached or malformed state is explicit
- **WHEN** a linked worktree is on a detached HEAD or its branch/ref metadata is malformed or unreadable
- **THEN** the worktree is still reported when discovered and its affected lifecycle states are `unknown` with explicit reasons rather than guessed

### Requirement: Project-specific integration branch merge status
Merge status SHALL be evaluated only against the resolved integration branch for the owning project, never a hardcoded branch name. Resolution SHALL report the chosen integration branch and resolution source, and unresolved or unavailable integration refs SHALL report merge state `unknown` with a reason.

#### Scenario: Non-main integration branch is used
- **WHEN** a project resolves its integration branch to `develop` or another configured branch
- **THEN** merge status for its worktrees is evaluated against that resolved branch rather than `main`

#### Scenario: Missing integration ref is unknown
- **WHEN** the resolved integration branch ref does not exist locally, the repository is shallow, inspection times out, or branch resolution fails
- **THEN** merge state is `unknown` with a sanitized reason and is never reported as merged or unmerged

#### Scenario: Merge check uses local metadata only
- **WHEN** integration branch and worktree status are assessed
- **THEN** only local read-only Git metadata is inspected, no fetch or network operation occurs, and repository refs/index/worktree files remain unchanged

### Requirement: Untracked and unpushed work reporting
Worktree lifecycle metadata SHALL report untracked file counts from the existing working-tree summary and local unpushed commit state against the branch's configured upstream tracking ref when that ref is resolvable. It MUST report `unknown` with a reason when no upstream is configured, the upstream ref is missing, or comparison is unsupported, rather than reporting zero unpushed work.

#### Scenario: Unpushed commits detected locally
- **WHEN** a branch has a configured upstream whose local remote-tracking ref is present and HEAD contains commits not reachable from that ref
- **THEN** unpushed state is `some` with a bounded commit count and the upstream ref name

#### Scenario: Missing upstream is unknown, not zero
- **WHEN** a worktree branch has no configured upstream, a missing local upstream ref, or detached HEAD
- **THEN** unpushed state is `unknown` with an explicit reason and no network fetch is attempted

#### Scenario: Untracked files remain visible
- **WHEN** a worktree contains untracked files
- **THEN** the untracked count is reported and the worktree is not classified as clean or cleanup-ready

### Requirement: Activity and potential abandonment heuristics
Worktree activity SHALL be derived from explicit positive signals and a read-only last-observed-activity timestamp. `active` requires a working/waiting associated agent, an in-progress/review associated task, or recent observed activity within a documented window. `potentially_abandoned` is a heuristic for inactive linked worktrees with no competing active signals and activity older than a documented longer threshold, and MUST never be presented as proof of abandonment.

#### Scenario: Active agent keeps worktree active
- **WHEN** a fresh associated agent is working or waiting in a linked worktree
- **THEN** the worktree activity state is `active` regardless of its last commit time

#### Scenario: Old inactive worktree is potentially abandoned
- **WHEN** a linked worktree has no active agent/task signal, fresh context, and last observed activity older than the documented abandonment threshold
- **THEN** activity state is `potentially_abandoned` with the age and heuristic reason, and no deletion or cleanup action is offered

#### Scenario: Unknown activity context is not inactive
- **WHEN** agent context, task context, or last-observed-activity metadata is missing, stale, truncated, or unavailable so inactivity cannot be established
- **THEN** activity state is `unknown` with explicit reasons rather than `inactive` or `potentially_abandoned`

### Requirement: Agent lifecycle grouping and canonical association
Agent lifecycle assessment SHALL preserve reported and effective states, distinguish at minimum `working`, `idle`, `stale`, `unknown`, `waiting`, `completed`, and `error`, and associate agents with projects or linked worktrees only by exact canonical workspace path equality. Unmatched agents SHALL remain explicitly unassociated without prefix or heuristic matching.

#### Scenario: Working, idle, stale, and unknown agents remain distinct
- **WHEN** an agent snapshot contains fresh working, fresh idle, expired-heartbeat stale, and unrecognized/unsupported unknown agent records
- **THEN** each record retains its distinct state and reported state, and none is collapsed into another lifecycle state

#### Scenario: Canonical workspace association only
- **WHEN** an agent reports a canonical workspace path matching a discovered project main path or linked worktree path exactly
- **THEN** it is associated with that project and optional worktree; non-matching or differently-cased/non-canonical paths remain unassociated

### Requirement: Idle agents are not safe to terminate
Idle agents SHALL NOT be treated as safe to terminate, cleared, or excluded from cleanup blockers. Cleanup readiness SHALL treat associated `working`, `waiting`, `idle`, `stale`, and `unknown` agents as blockers requiring manual review, while preserving terminal `completed`/`error` state as distinct informational context.

#### Scenario: Idle agent blocks cleanup readiness
- **WHEN** a linked worktree is otherwise clean and merged but has an associated fresh idle agent
- **THEN** cleanup readiness is `blocked` with an idle-agent blocker and the UI does not label the agent or worktree as safe to terminate

#### Scenario: Stale or unknown agent blocks cleanup readiness
- **WHEN** a linked worktree has an associated stale or unknown agent
- **THEN** cleanup readiness is `blocked` or `unknown` with an explicit reason and is never `ready`

### Requirement: Read-only cleanup readiness with blockers and reasons
Each linked worktree SHALL expose a conservative cleanup readiness classification (`ready`, `blocked`, `unknown`, or `not_applicable` for main worktrees) with structured, human-readable reasons for every non-ready classification. `ready` SHALL require fresh, complete project and agent context, available task context, clean working tree, resolved merge state `merged`, resolved unpushed state `none`, no unresolved blockers, and no blocking associated agent or active task.

#### Scenario: Ready candidate is read-only and fully explained
- **WHEN** a linked worktree has clean status, resolved merged state, no unpushed commits, fresh non-truncated project/agent context, available task context with no associated active task, and no blocking agents
- **THEN** it is reported as a read-only cleanup candidate with readiness `ready`, reasons listed, and no automatic deletion or mutation occurs

#### Scenario: Dirty, conflicted, or unmerged worktree is blocked
- **WHEN** a linked worktree has uncommitted/untracked changes, conflicts, unmerged commits, or unresolved merge/unpushed state
- **THEN** readiness is `blocked` or `unknown` as appropriate with specific blocker codes and messages for each condition

#### Scenario: Associated task blocks cleanup readiness
- **WHEN** a non-archived task is associated with the linked worktree
- **THEN** readiness is `blocked` with an associated-task blocker and navigation to the filtered task view, without modifying the task or worktree

#### Scenario: Task context unavailable prevents ready classification
- **WHEN** task management is disabled, unavailable, incompatible, or fails closed
- **THEN** task context is reported as explicitly unavailable and cleanup readiness is never `ready`, without opening disabled storage or fabricating zero tasks

### Requirement: Explicit unknown, stale, unavailable, and truncated states
Lifecycle responses SHALL preserve source freshness, connectivity, staleness, truncation, provenance, and publisher status from existing project, agent, and task context. Stale, disconnected, unavailable, partially truncated, or unsupported inputs SHALL be surfaced explicitly and SHALL prevent any affected worktree from being classified as cleanup-ready or any agent state from being presented as fresh live data.

#### Scenario: Stale or truncated project context prevents ready
- **WHEN** the project snapshot is stale, disconnected without fresh data, unavailable, or truncated
- **THEN** affected worktree classifications report unknown/stale reasons and cleanup readiness is never `ready`

#### Scenario: Disabled agent monitoring prevents ready
- **WHEN** agent monitoring is disabled, unavailable, unsupported, or truncated so absence of agents cannot be proven
- **THEN** cleanup readiness is not `ready` and the response explains that agent context is unavailable rather than claiming zero active agents

#### Scenario: Provenance preserved
- **WHEN** lifecycle data originates from host or container snapshots
- **THEN** the response preserves the source provenance and never presents container-collected data as host workspace data

### Requirement: Lifecycle safety and regression coverage
Lifecycle collection, API, bridge, and UI changes SHALL preserve existing collector/publisher/API isolation, disabled-by-default task behavior, existing endpoint contracts, and read-only presentation. Automated tests SHALL use temporary Git, bridge, snapshot, task, and API fixtures only and SHALL cover all classifications, blockers, degraded states, compatibility, and no-mutation guarantees.

#### Scenario: Isolation and compatibility are preserved
- **WHEN** lifecycle features are enabled or queried
- **THEN** no collector/publisher/API process gains shell, network, Docker, tmux, home, Pi-content, or repository-write access, and existing project/agent/OpenSpec/task API contracts remain backward compatible

#### Scenario: Fixture matrix covers lifecycle behavior
- **WHEN** lifecycle regression tests run
- **THEN** they verify worktree states, integration branch resolution, unpushed/untracked reporting, activity/abandonment heuristics, agent states/association, idle-agent blocking, task association/disabled context, every cleanup readiness state, stale/truncated/unavailable inputs, UI filters/navigation, and absence of mutation controls without touching host data

### Requirement: Cached lifecycle readiness is never authorization
Lifecycle cleanup readiness SHALL remain informational and strictly read-only. A `ready` assessment MUST NOT authorize, enqueue, create an executable cleanup plan, trigger cleanup preview/execution, or substitute for any future separately approved cleanup safety proof. Degraded cached context MUST NOT be treated as proof of safety.

#### Scenario: Ready assessment cannot bypass read-only cleanup boundary
- **WHEN** a worktree was previously reported `ready` in cached lifecycle data
- **THEN** no cleanup execution route/control/action exists and no cleanup or deletion is triggered

#### Scenario: Lifecycle degradation is never overridden by cached readiness
- **WHEN** project, agent, or task context is stale, disconnected, truncated, partial, container-provenance, disabled, or unavailable in cached lifecycle data
- **THEN** the UI/API continues to report those degraded states truthfully and never fabricates readiness or success

### Requirement: Manual CLI creation stays separate from lifecycle assessment
Lifecycle APIs and UI SHALL NOT invoke, wrap, or expose the manual workspace-creation CLI. Creation remains an explicit manual operator action outside lifecycle monitoring; after manual creation, only subsequent read-only publisher/collector discovery may show the new worktree.

#### Scenario: Lifecycle never triggers creation
- **WHEN** lifecycle endpoints or Worktrees page are used
- **THEN** no CLI process/endpoint is invoked, no branch/worktree is created, and only existing published metadata is shown

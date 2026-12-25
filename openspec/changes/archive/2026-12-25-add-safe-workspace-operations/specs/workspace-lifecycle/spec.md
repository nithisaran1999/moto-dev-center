# Spec Delta

## MODIFIED Requirements

### Requirement: Read-only lifecycle assessment
The system SHALL derive worktree and agent lifecycle visibility only from published project snapshots, published agent snapshots, and read-only task associations. It MUST NOT read repository files, execute Git or shell commands, use the network, control agents, or mutate worktrees, branches, sessions, tasks, OpenSpec changes, or files.

#### Scenario: Lifecycle assessment reads only published and task context
- **WHEN** a lifecycle assessment is requested
- **THEN** every classification and reason is derived from cached project/agent snapshots and existing task associations without repository, process, network, or mutation operations

#### Scenario: No cleanup or agent control action exists
- **WHEN** a consumer views lifecycle assessments, cleanup candidates, or blockers
- **THEN** the lifecycle API/presentation exposes no worktree/branch/session/file/task deletion, cleanup execution, agent termination/prompt, or creation action; manual CLI guidance is separate and the Dashboard remains read-only

## ADDED Requirements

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

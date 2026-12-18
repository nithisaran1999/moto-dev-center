# openspec-dashboard Specification

## Purpose

Defines the read-only OpenSpec dashboard page backed by real `GET /api/openspec` data, including progress bars, change lifecycle states, project and worktree associations, freshness, provenance, and degraded UI states without demo data.

## Requirements

### Requirement: OpenSpec page uses real API data
The OpenSpec page SHALL fetch `GET /api/openspec` using `PUBLIC_API_BASE_URL` when configured or same-origin requests otherwise, and MUST NOT display mock changes, placeholder counts, or demo-data badges. The page SHALL show real returned data and expose a retry action when the request fails.

#### Scenario: Changes are loaded from the API
- **WHEN** the OpenSpec page opens while the API returns an OpenSpec snapshot
- **THEN** the page renders the returned changes and does not show a demo-data badge or placeholder change names

#### Scenario: API request fails
- **WHEN** the `/api/openspec` request fails or times out
- **THEN** the page shows an unavailable state with an error and retry action rather than placeholder or stale-looking demo content

### Requirement: OpenSpec loading state
The OpenSpec page SHALL display a clear loading state while the initial request is in progress.

#### Scenario: Initial load is pending
- **WHEN** the OpenSpec page has started its first request and no response has arrived
- **THEN** the page shows a visible loading indicator and does not claim there are no changes

### Requirement: OpenSpec empty and unavailable states
The OpenSpec page SHALL distinguish an available snapshot with no changes from an unavailable snapshot or unreachable collector. It SHALL explain that discovery requires configured project roots and existing OpenSpec workspaces rather than claiming no changes exist.

#### Scenario: Available snapshot has no changes
- **WHEN** the API returns a fresh OpenSpec snapshot with an empty changes list
- **THEN** the page shows an empty state explaining that no OpenSpec changes were discovered in configured workspaces

#### Scenario: No snapshot is available
- **WHEN** the API returns `freshness: unavailable` with no snapshot
- **THEN** the page shows an unavailable state with a retry action and does not present empty data as a successful scan

### Requirement: Disconnected and stale indicators
The OpenSpec page SHALL visibly report a disconnected collector and a stale snapshot, including the latest error when available and the snapshot age when stale. Cached changes MUST remain visibly labeled as cached or stale rather than presented as live data.

#### Scenario: Collector disconnected with cached data
- **WHEN** the API reports collector connectivity false together with a cached OpenSpec snapshot
- **THEN** the page displays the cached changes with a disconnected indicator and does not present them as freshly connected

#### Scenario: Stale snapshot displayed
- **WHEN** the API reports freshness `stale` with a cached snapshot
- **THEN** the page shows the changes with a stale badge and snapshot age

### Requirement: Progress and lifecycle state display
The OpenSpec page SHALL display each change's name, lifecycle state, completed task count out of total tasks, and a progress bar reflecting the reported progress percentage. Archived changes, tasks-complete active changes, implementation changes, and planning changes SHALL be visibly distinct, and tasks-complete active changes MUST NOT be labeled as merged.

#### Scenario: Implementation progress rendered
- **WHEN** a change reports state `implementation` with two of four tasks completed and progress percentage `50`
- **THEN** the page shows the implementation state, `2 / 4` task counts, and a half-filled progress bar

#### Scenario: Tasks complete is not shown as merged
- **WHEN** an active change reports state `tasks_complete`
- **THEN** the page labels it as tasks complete and does not claim the branch is merged or deployed

#### Scenario: Archived changes are distinct
- **WHEN** a change reports state `archived`
- **THEN** the page shows an archived indicator separate from active planning, implementation, and tasks-complete states

### Requirement: Project, worktree, and branch association display
The OpenSpec page SHALL display each change's owning project name and path, workspace or linked worktree path, workspace kind, and branch or detached-HEAD state. Multiple projects and worktrees SHALL be displayable, and changes associated with linked worktrees MUST be visibly attributed to their owning project.

#### Scenario: Linked worktree association rendered
- **WHEN** a change is associated with a linked worktree and branch `feat-tracker`
- **THEN** the page shows the owning project and linked worktree path together with branch `feat-tracker`

#### Scenario: Detached workspace rendered truthfully
- **WHEN** a change is associated with a detached-HEAD workspace
- **THEN** the page displays detached HEAD and does not invent a branch name

### Requirement: Provenance, truncation, and read-only presentation
The OpenSpec page SHALL display snapshot host-or-container provenance and collection timestamp, show a truncation notice when `truncated: true`, and remain strictly read-only with no change creation, editing, task toggling, archival, merge, deployment, or other mutation actions.

#### Scenario: Container provenance shown clearly
- **WHEN** the OpenSpec snapshot reports `environment: "container"`
- **THEN** the page displays a container provenance label and does not label the data as actual host data

#### Scenario: Truncated snapshot displayed
- **WHEN** the API returns an OpenSpec snapshot with `truncated: true`
- **THEN** the page displays a notice that OpenSpec results were truncated by collector bounds

#### Scenario: No mutation actions are exposed
- **WHEN** a developer views the OpenSpec page
- **THEN** no actions are provided to modify changes, toggle tasks, archive changes, or deploy work

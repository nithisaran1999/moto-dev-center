# projects-dashboard Specification

## Purpose

Defines the Projects dashboard page backed by the real projects API, including loading, empty, unavailable, stale, truncated, and provenance-aware presentation of discovered repositories and linked worktrees.

## Requirements

### Requirement: Projects page uses real API data
The Projects page SHALL fetch `GET /api/projects` from the backend using `PUBLIC_API_BASE_URL` when configured or same-origin requests otherwise, and MUST NOT display mock projects or demo-data project metrics.

#### Scenario: Projects are loaded from the API
- **WHEN** the Projects page opens while the API returns a project snapshot
- **THEN** the page renders the projects returned by the API and does not show a demo-data badge or placeholder project names

#### Scenario: API request fails
- **WHEN** the `/api/projects` request fails or times out
- **THEN** the page shows an unavailable state rather than placeholder or stale-looking demo content

### Requirement: Projects loading state
The Projects page SHALL display a clear loading state while the initial project request is in progress.

#### Scenario: Initial load is pending
- **WHEN** the Projects page has started its first request and no response has arrived
- **THEN** the page shows a visible loading indicator and does not claim there are no projects

### Requirement: Projects empty state
The Projects page SHALL distinguish an available but empty project list from an unavailable collector, and SHALL explain that discovery requires configured project roots.

#### Scenario: Collector returns no projects
- **WHEN** the API returns a fresh project snapshot with an empty project list
- **THEN** the page shows an empty state explaining that no repositories were discovered in configured roots

### Requirement: Projects unavailable and disconnected states
The Projects page SHALL clearly report unavailable or disconnected states, including the last error when available and a way to retry, while keeping any cached project data visibly labeled with its freshness rather than presenting it as live.

#### Scenario: No project snapshot available
- **WHEN** the API returns freshness `unavailable` with no snapshot
- **THEN** the page shows an unavailable state and a retry action

#### Scenario: Collector disconnected with cached data
- **WHEN** the API reports disconnected collector connectivity together with a cached project snapshot
- **THEN** the page displays the cached projects with a disconnected indicator and freshness status

### Requirement: Projects stale and truncated indicators
The Projects page SHALL show a visible stale indicator when project freshness is `stale`, including snapshot age, and SHALL show a truncation notice when the snapshot reports `truncated: true`.

#### Scenario: Stale snapshot displayed
- **WHEN** the API reports freshness `stale` with a cached snapshot
- **THEN** the page shows the projects with a stale badge and snapshot age

#### Scenario: Truncated discovery displayed
- **WHEN** the API returns a project snapshot with `truncated: true`
- **THEN** the page displays a notice that discovery results were truncated

### Requirement: Project and worktree presentation
The Projects page SHALL display each project's name, branch or detached-HEAD state, HEAD commit, working-tree and merge-conflict status, remote provider, and sanitized remote URL when present. Linked worktrees SHALL appear as associated entries under their owning project rather than as separate projects.

#### Scenario: Project details rendered
- **WHEN** a project has a branch, head commit, dirty status, conflict status, provider, and sanitized remote URL
- **THEN** the page shows those fields with clear clean, dirty, detached, and conflicted labels

#### Scenario: Linked worktrees rendered under project
- **WHEN** a project response includes linked worktrees
- **THEN** the worktrees are shown within that project card or row and are not counted as additional projects

### Requirement: Discovery provenance display
The Projects page SHALL display the snapshot's host-or-container provenance and collection timestamp, and MUST NOT present container fixture data as actual host data.

#### Scenario: Container provenance shown clearly
- **WHEN** the project snapshot reports `environment: "container"`
- **THEN** the page displays a container provenance label and does not label the data as host data

#### Scenario: Host provenance shown
- **WHEN** the project snapshot reports `environment: "host"`
- **THEN** the page displays a host provenance label together with the collection timestamp

# workspace-metadata-ui Specification

## Purpose

Defines read-only workspace metadata presentation across Projects, Worktrees, Agents, OpenSpec, and Overview dashboards so real published data is shown with truthful disabled, unavailable, stale, partial, empty, and provenance states.

## Requirements

### Requirement: Projects page published metadata states
The Projects page SHALL render real project and linked-worktree metadata from `GET /api/projects` and SHALL visibly distinguish publisher/bridge disabled, unavailable, stale with age, partial/truncated, and genuinely empty fresh results. It MUST NOT display demo data, fabricated zero counts, or claim no projects exist when publisher metadata is disabled or unavailable.

#### Scenario: Fresh available projects render
- **WHEN** the API returns a fresh available publisher snapshot containing projects and linked worktrees
- **THEN** the page renders those projects and worktrees with existing project metadata and no demo-data badge

#### Scenario: Publisher disabled or unavailable is not empty
- **WHEN** the API reports publisher bridge disabled or unavailable with no snapshot
- **THEN** the page explains that workspace publication is not reporting rather than claiming zero projects

#### Scenario: Stale or partial projects remain labeled
- **WHEN** the API reports stale publisher freshness or a partial/truncated project domain with cached projects
- **THEN** the page displays the projects with visible stale age or partial/truncated notices rather than complete fresh totals

#### Scenario: Genuine empty project snapshot
- **WHEN** the API returns a fresh available non-truncated snapshot with an empty project list
- **THEN** the page shows a truthful empty state for the configured roots

### Requirement: Worktrees page uses published project worktrees
The Worktrees page SHALL render real linked worktree metadata derived from `GET /api/projects` grouped under their owning projects, including path, branch or detached-HEAD state, HEAD commit, working-tree status, and conflict state. It SHALL use the same publisher state distinctions as the Projects page and MUST NOT display placeholder worktree content or standalone worktrees without project association.

#### Scenario: Linked worktrees are listed under owning projects
- **WHEN** a fresh available project snapshot contains linked worktrees for projects
- **THEN** the Worktrees page lists each worktree with its owning project, path, branch or detached state, commit, and working-tree/conflict status

#### Scenario: Worktrees page respects unavailable states
- **WHEN** publisher metadata is disabled, unavailable, stale, partial, or truncated
- **THEN** the Worktrees page shows the corresponding state without placeholder data or false zero worktrees

#### Scenario: Project with no worktrees is genuinely empty
- **WHEN** a fresh available non-truncated snapshot contains a project with no linked worktrees
- **THEN** the page represents that project with no linked worktrees rather than fabricating entries

### Requirement: Agents page published metadata and opt-in visibility
The Agents page SHALL render real published agent lifecycle metadata from `GET /api/agents`, preserve integration statuses, association with projects/worktrees, reported/effective states, heartbeat/staleness context, and publisher state distinctions. It MUST NOT claim visibility of agents in projects that did not opt into the status bridge and MUST NOT show unavailable/disabled monitoring as zero agents.

#### Scenario: Published opted-in agents render
- **WHEN** a fresh available published agent snapshot contains opted-in Pi agents across multiple projects
- **THEN** the page shows each agent with state, session metadata, association, and timing information

#### Scenario: Disabled or unavailable agent monitoring is explained
- **WHEN** publisher status is unavailable or the Pi integration reports disabled or unavailable
- **THEN** the page explains that agent monitoring is not reporting rather than showing zero active agents

#### Scenario: Non-opted-in projects are not claimed
- **WHEN** only some discovered projects have opted into the status bridge
- **THEN** the page describes visibility as limited to participating projects and does not assert other projects have no agents

#### Scenario: Genuine empty published agents
- **WHEN** a fresh available publisher snapshot has an active Pi bridge integration, an empty agent list, and no truncation
- **THEN** the page shows a truthful empty published agent state for participating projects

### Requirement: OpenSpec page published progress states
The OpenSpec page SHALL render real published OpenSpec change metadata and task progress from `GET /api/openspec` with project/worktree association, lifecycle state, truncation, and publisher/bridge availability distinctions. It MUST NOT present unavailable or disabled publisher data as zero changes and MUST remain strictly read-only.

#### Scenario: Published changes and progress render
- **WHEN** the API returns a fresh available OpenSpec snapshot with active and archived changes
- **THEN** the page renders change names, lifecycle states, task counts, progress bars, and workspace associations

#### Scenario: Unavailable or stale OpenSpec data is labeled
- **WHEN** publisher metadata is disabled, unavailable, stale, partial, or truncated for OpenSpec
- **THEN** the page shows the corresponding state with age or reason and does not fabricate zero changes

#### Scenario: No mutation actions are exposed
- **WHEN** any OpenSpec state is displayed
- **THEN** the page provides no change creation, editing, task toggling, archival, merge, deployment, or other mutation controls

### Requirement: Overview aggregates published workspace metadata
The Overview dashboard SHALL aggregate real published project/worktree, agent, and OpenSpec metadata into its summaries, Active development, and Attention sections, using the same publisher state distinctions and provenance labels as the detail pages. It MUST distinguish disabled, unavailable, stale, partial/truncated, and genuine zero data and MUST retain existing independent source loading and retry behavior.

#### Scenario: Fresh published metadata summarized
- **WHEN** fresh available publisher snapshots provide projects, worktrees, agents, and OpenSpec changes
- **THEN** Overview shows derived project/worktree, agent, and OpenSpec summaries and active-development entries from those snapshots

#### Scenario: Publisher unavailable does not show zero metrics
- **WHEN** publisher metadata is disabled or unavailable for a domain
- **THEN** the corresponding Overview card or section shows the unavailable/disabled state with reason rather than numeric zero values

#### Scenario: Partial or truncated summaries are labeled
- **WHEN** a publisher domain snapshot reports partial or `truncated: true`
- **THEN** affected Overview counts and lists are labeled partial or truncated and stale data is visibly marked stale with age

### Requirement: Workspace provenance and read-only presentation
Workspace pages and Overview SHALL display snapshot provenance and collection/publication timestamps, clearly identifying native host data as host data and container test data as container data. All workspace views SHALL remain read-only with navigation, refresh, and retry controls only.

#### Scenario: Host published data is labeled host
- **WHEN** workspace snapshots report host provenance from the native publisher
- **THEN** the pages display host provenance with collection/publication context

#### Scenario: Container published data is labeled container
- **WHEN** workspace snapshots report container provenance from development testing
- **THEN** the pages label the data as container-collected and never present it as native host workspace data

### Requirement: Workspace UI test coverage
Automated frontend tests SHALL cover Projects, Worktrees, Agents, OpenSpec, and Overview rendering across fresh, disabled, unavailable, stale, partial/truncated, genuine-empty, and host/container provenance states, including ensuring Worktrees derives from projects data and no mutation controls appear.

#### Scenario: Workspace UI state matrix is tested
- **WHEN** the frontend test suite runs
- **THEN** it verifies all required workspace page states, Worktrees grouping, Overview aggregation, read-only controls, and provenance labels

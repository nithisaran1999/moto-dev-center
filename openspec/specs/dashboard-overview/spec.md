# dashboard-overview Specification

## Purpose

Defines the read-only Overview dashboard that aggregates existing health, system, containers, project, agent, and OpenSpec API data into summary metrics, active-development, infrastructure, and attention sections with explicit availability, freshness, provenance, and degradation states.

## Requirements

### Requirement: Overview uses real API data and existing stores
The Overview page SHALL aggregate existing read-only `/api/health`, `/api/system`, `/api/containers`, `/api/projects`, `/api/agents`, and `/api/openspec` data through the existing typed frontend stores and helpers. It MUST NOT display mock metrics, placeholder activity, demo badges, or fabricated values, and SHALL offer only navigation, refresh, and retry actions.

#### Scenario: Real dashboard loads
- **WHEN** the Overview page opens while the existing APIs return system, container, project, agent, and OpenSpec status
- **THEN** the page renders those real values through the existing stores and shows no demo-data badge, mock metric, or placeholder activity

#### Scenario: Existing stores and components are reused
- **WHEN** the browser renders Overview data
- **THEN** it uses the existing typed stores and shared formatting/UsageBar helpers without a new backend endpoint, direct Docker or filesystem access, or duplicate collection logic

#### Scenario: Read-only controls only
- **WHEN** a developer views the Overview page
- **THEN** the only interactive controls are navigation links and refresh or retry actions, with no container start/stop/log/environment access or start, stop, merge, archive, task-toggle, agent-control, or worktree-mutation actions

#### Scenario: Provider-neutral presentation
- **WHEN** discovered projects have GitHub, GitLab, other, or unknown remotes
- **THEN** the Overview shows only the existing provider classification and does not introduce provider-specific API calls or behavior

### Requirement: Project and worktree summary calculation
The summary SHALL report the count of discovered projects excluding linked worktrees, the total number of linked worktrees, and the number of linked worktrees with uncommitted changes, using only available project snapshot fields.

#### Scenario: Projects and worktrees counted
- **WHEN** a project snapshot contains two projects with one linked worktree each, and one linked worktree is dirty
- **THEN** the summary shows two projects, two linked worktrees, and one dirty worktree

#### Scenario: Linked worktrees are not projects
- **WHEN** a project has multiple linked worktrees and no other projects are discovered
- **THEN** the project total is one rather than the total number of project and worktree paths

#### Scenario: Clean linked worktrees are not dirty
- **WHEN** a project snapshot contains linked worktrees whose working trees are all clean
- **THEN** the dirty worktree count is genuinely zero and is presented as zero, not unavailable

### Requirement: Agent summary calculation
The summary SHALL report working, idle, and stale agent counts from effective agent states in the available snapshot, plus the total reported agent count. It SHALL distinguish working agents from total agents and treat only effective `working`, `idle`, and `stale` states as those respective counts.

#### Scenario: Agent states are counted separately
- **WHEN** an available agent snapshot contains working, idle, stale, waiting, completed, error, and unknown agents
- **THEN** the summary counts only the working agents as working, the idle agents as idle, the stale agents as stale, and reports the total agent count separately

#### Scenario: Working agents are distinct from total agents
- **WHEN** a snapshot contains one working agent and three idle agents
- **THEN** the summary shows one working agent while clearly reporting four total agents

#### Scenario: Genuine zero agents
- **WHEN** an available snapshot reports an active status bridge and an empty agent list without truncation
- **THEN** working, idle, stale, and total counts are shown as genuine zero values rather than unavailable or disabled

### Requirement: OpenSpec summary calculation
The summary SHALL count non-archived OpenSpec changes as active changes and report aggregated completed and total task counts and derived percentage progress across those active changes only, excluding archived changes.

#### Scenario: Active changes and task progress aggregated
- **WHEN** non-archived changes report two of four tasks and one of two tasks completed alongside an archived change with tasks
- **THEN** the summary shows two active changes and three of six tasks completed with fifty percent progress, excluding the archived tasks

#### Scenario: Active changes without tasks
- **WHEN** non-archived changes exist but report zero total tasks
- **THEN** the summary shows the active change count and reports zero of zero tasks without displaying a misleading positive progress percentage

#### Scenario: Archived-only changes
- **WHEN** a snapshot contains only archived changes
- **THEN** the active change count is genuinely zero and archived tasks are not included in task progress

### Requirement: Container summary uses real inventory
The summary SHALL report running and unhealthy container counts from the available container snapshot when Docker status is `available`, counting `running` state and `unhealthy` health. It SHALL distinguish Docker `disabled`, `unsupported`, `unavailable`, missing snapshots, and truncation from genuine zero counts.

#### Scenario: Running and unhealthy containers counted
- **WHEN** a fresh container snapshot has Docker `available` with two running containers and one unhealthy container
- **THEN** the summary shows two running containers and one unhealthy container

#### Scenario: Available Docker with no containers is genuinely zero
- **WHEN** a fresh snapshot reports Docker `available` with an empty container inventory
- **THEN** running and unhealthy counts are shown as genuine zeros rather than unavailable or unsupported

#### Scenario: Disabled or unsupported Docker is not zero
- **WHEN** the container snapshot reports Docker `disabled` or `unsupported`
- **THEN** the container summary labels that state with its reason instead of showing zero running or zero unhealthy containers

#### Scenario: Docker unavailable is not empty inventory
- **WHEN** the container snapshot reports Docker `unavailable`
- **THEN** the container summary shows the unavailable Docker state and reason rather than zero containers

#### Scenario: Truncated container inventory is partial
- **WHEN** an available Docker snapshot reports `truncated: true`
- **THEN** the running and unhealthy counts are labeled partial rather than complete totals

#### Scenario: Container snapshot or request unavailable
- **WHEN** the containers request failed or no container snapshot is available
- **THEN** the container summary shows an unavailable or error state rather than numeric counts

### Requirement: Active development section
The Active development section SHALL list projects and linked worktrees with uncommitted changes, active agents with their associated project or worktree metadata, and non-archived OpenSpec changes in progress, using available source data and linking to existing detail pages.

#### Scenario: Dirty projects listed
- **WHEN** a project snapshot includes projects with uncommitted changes
- **THEN** the section lists those dirty projects with their change or conflict indicators and links to the Projects page

#### Scenario: Dirty linked worktree listed
- **WHEN** a project snapshot includes a linked worktree with uncommitted changes
- **THEN** the section lists the linked worktree with its owning project, path, and branch or detached-HEAD state

#### Scenario: Active agents with associated worktrees
- **WHEN** available agent data contains working, waiting, or idle agents matched to projects or linked worktrees
- **THEN** the section lists those agents with their state, owning project, worktree path when applicable, and branch or detached-HEAD state, and links to the Agents page

#### Scenario: Unmatched active agent shown truthfully
- **WHEN** an active agent workspace path does not match a discovered project or worktree
- **THEN** the section marks the agent as unassociated without inventing a project, worktree, or branch

#### Scenario: OpenSpec changes in progress listed
- **WHEN** an OpenSpec snapshot contains planning, implementation, or tasks-complete changes
- **THEN** the section lists those changes with task progress and owning project or workspace association and links to the OpenSpec page

#### Scenario: Archived changes excluded from active development
- **WHEN** an OpenSpec snapshot contains archived changes
- **THEN** archived changes are not listed as changes in progress

### Requirement: Active development previews and ordering
Each Active development list SHALL preview at most five items while preserving its full total count and link to the corresponding detail page. The OpenSpec preview SHALL order incomplete (`planning`, `implementation`) changes before `tasks_complete` changes without dropping completed changes from the model or detail view.

#### Scenario: Preview capped at five items
- **WHEN** an active-development source contains seven items
- **THEN** the preview renders at most five items and shows the full total with a link to the detail page

#### Scenario: Incomplete OpenSpec changes prioritized
- **WHEN** active OpenSpec changes include planning, implementation, and tasks-complete entries
- **THEN** planning and implementation entries appear before tasks-complete entries while all active changes remain present in data and detail views

#### Scenario: Counts remain complete when preview is capped
- **WHEN** active development previews are limited to five items
- **THEN** summary and list counts still reflect the real full totals, truncated flags, and provenance

### Requirement: Agent monitoring availability distinctions
The Active development agent section SHALL distinguish disabled, unavailable, or unsupported Pi status bridge monitoring from genuine zero active agents and MUST NOT claim no active agents when monitoring is inactive or no snapshot exists.

#### Scenario: Bridge disabled or unavailable
- **WHEN** the agent snapshot reports the Pi status bridge as disabled or unavailable
- **THEN** the section explains that agent monitoring is not reporting instead of showing an empty active-agent list as zero activity

#### Scenario: Unsupported native status
- **WHEN** the agent snapshot reports Workmux native status as unsupported
- **THEN** the section labels that integration as unsupported and does not present it as live agent data

#### Scenario: No agent snapshot
- **WHEN** the agents endpoint has no available snapshot or its request failed
- **THEN** the agent section shows its own unavailable or error state without claiming zero active agents

### Requirement: Infrastructure overview uses real system metrics
The Infrastructure overview SHALL display host identity, OS/version, uptime, CPU utilization, load averages, CPU model/logical cores, CPU temperature when available, RAM and swap usage, configured disk mount utilization, and sampling timestamps from the available system snapshot.

#### Scenario: System resources rendered
- **WHEN** the system snapshot reports identity, CPU utilization and load, RAM, swap, and configured mount utilization
- **THEN** the infrastructure section renders those numeric values and usage bars with the system provenance and collection/sample timing

#### Scenario: CPU temperature unsupported
- **WHEN** the system snapshot reports temperature `unsupported` with a reason
- **THEN** the section labels CPU temperature unsupported with the reason and does not show a zero-degree value or hide valid CPU utilization

#### Scenario: Unsupported, unavailable, or not-applicable metrics are distinct
- **WHEN** a system metric reports `unavailable`, `unsupported`, or `not_applicable`
- **THEN** only that metric shows its availability label and reason rather than a numeric zero, and other valid metrics remain visible

#### Scenario: Swap is not configured
- **WHEN** total swap is zero and swap utilization reports `not_applicable`
- **THEN** the section shows that no swap is configured rather than a misleading zero or full usage bar

#### Scenario: Configured disk failure is isolated
- **WHEN** one configured mount reports unavailable while other mounts and system metrics are valid
- **THEN** the section identifies only that mount as unavailable with its reason and continues rendering other disks and metrics

#### Scenario: No configured mounts
- **WHEN** the system snapshot reports no configured mount points
- **THEN** the section shows that no mount points are configured rather than treating disk usage as zero or unavailable

#### Scenario: Truncated system snapshot
- **WHEN** the system snapshot reports `truncated: true`
- **THEN** the infrastructure section labels affected or total results as partial rather than complete

### Requirement: Infrastructure connectivity, freshness, and unavailable states
The Infrastructure overview SHALL display collector connectivity, snapshot freshness, and snapshot age for system data, and SHALL show independent unavailable, error, stale, disconnected, or loading states without placeholder host values.

#### Scenario: Fresh connected system data
- **WHEN** the system endpoint reports connected true and freshness fresh with a snapshot age
- **THEN** the infrastructure section displays fresh connectivity and age without stale or disconnected warnings

#### Scenario: System snapshot unavailable
- **WHEN** the system endpoint has no snapshot or its request failed
- **THEN** the infrastructure section shows an unavailable or error state with retry rather than placeholder host or zero resource values

#### Scenario: Disconnected collector with cached resources
- **WHEN** the system endpoint reports collector connected false with a cached snapshot
- **THEN** the section keeps the cached resource values visible with a disconnected notice and latest error while preserving their freshness

#### Scenario: Stale system snapshot
- **WHEN** the system endpoint reports freshness stale with cached resources
- **THEN** the section shows a stale indicator and snapshot age while retaining the cached metrics visibly stale

### Requirement: Attention required items
The Attention required section SHALL report disconnected collectors, stale snapshots with age, Git conflicts, stale agents, and unhealthy containers from available data. It SHALL show explicit disabled, unsupported, unavailable, or truncated notices instead of an all-clear when a source cannot be fully evaluated.

#### Scenario: Disconnected collector reported
- **WHEN** a data source reports collector connectivity false
- **THEN** the attention section shows a disconnected-collector item for that source including its latest error when available

#### Scenario: Stale snapshot reported
- **WHEN** a data source reports freshness stale
- **THEN** the attention section shows a stale-snapshot item with the snapshot age and preserves any cached data as stale

#### Scenario: Git conflict reported
- **WHEN** any available project or linked worktree reports unresolved merge conflicts
- **THEN** the attention section identifies the conflicted project or worktree and links to the Projects page

#### Scenario: Stale agent reported
- **WHEN** an available agent snapshot contains an agent with effective state stale
- **THEN** the attention section identifies that agent with its reported state or heartbeat context and links to the Agents page

#### Scenario: Unhealthy container reported
- **WHEN** an available Docker snapshot contains a container with health `unhealthy`
- **THEN** the attention section identifies the unhealthy container and links to the Containers page without exposing container controls or private metadata

#### Scenario: Docker cannot be evaluated
- **WHEN** Docker reports `disabled`, `unsupported`, or `unavailable`, or the container request failed or has no snapshot
- **THEN** the attention section shows that container health cannot be determined rather than claiming there are no unhealthy containers

#### Scenario: Truncated container inventory
- **WHEN** the available Docker inventory reports `truncated: true`
- **THEN** the attention section labels container-health findings as partial rather than complete

#### Scenario: No concerns in fully available sources
- **WHEN** available sources report no disconnected collectors, stale snapshots, conflicts, stale agents, or unhealthy containers and container health is available without truncation
- **THEN** the attention section reports no concerns from available sources

### Requirement: Dashboard layout and card presentation
The Overview SHALL place Attention required directly below the summary cards and before Active development and Infrastructure overview. Card grids SHALL use independent card heights without stretching cards to match the tallest card and responsive multi-column widths with dense spacing.

#### Scenario: Attention required follows summary cards
- **WHEN** the Overview renders its sections
- **THEN** Attention required appears immediately below the summary cards and before Active development and Infrastructure overview

#### Scenario: Cards keep independent heights
- **WHEN** cards in the same responsive row have different content lengths
- **THEN** each card keeps its own content height rather than stretching to match the tallest card

#### Scenario: Responsive width and density
- **WHEN** the Overview is viewed at narrow and wide viewport widths
- **THEN** summary and section grids reflow responsively without horizontal overflow and use the wider page width at large viewports

### Requirement: Independent loading, error, and partial availability
Each data source SHALL have independent loading, error, and retry presentation so a failure or pending request in one source does not block or zero-fill other sources, and other available sections MUST remain usable.

#### Scenario: One endpoint fails
- **WHEN** one API request among health, system, containers, projects, agents, or OpenSpec fails or times out while other requests return data
- **THEN** the affected section or metrics show an error or unavailable state with retry while the other sections still render their real data

#### Scenario: Initial loading remains independent
- **WHEN** any source request is still pending on first load
- **THEN** each pending section shows a loading state without claiming zero values or blocking already-loaded sections

#### Scenario: Existing data retained during refresh
- **WHEN** a source has already loaded data and a later refresh is pending or fails
- **THEN** the existing data remains visible with its error or freshness state rather than being replaced by zero values

### Requirement: Availability and degradation states are distinct
The Overview SHALL visibly distinguish unavailable data, disabled integration, truncated snapshots, unsupported capability, not-applicable metrics, and genuine zero values in summaries and sections.

#### Scenario: Unavailable source versus genuine zero
- **WHEN** one source has no snapshot and another returns an available empty snapshot
- **THEN** the first is labeled unavailable while the second shows genuine zero counts

#### Scenario: Truncated snapshot marked partial
- **WHEN** a system, container, project, agent, or OpenSpec snapshot reports `truncated: true`
- **THEN** the derived counts and affected sections are labeled partial or truncated rather than presented as complete totals

#### Scenario: Disabled or unsupported is not zero
- **WHEN** Docker is disabled, agent monitoring is disabled, or an integration or metric is unsupported or not applicable
- **THEN** the Overview labels that state with its reason and does not display a genuine zero measurement

### Requirement: Freshness and stale age reporting
The Overview SHALL show freshness and snapshot age where the API reports them, SHALL label stale data as stale, and SHALL preserve disconnected connectivity independently from freshness.

#### Scenario: Fresh data shown
- **WHEN** a source reports freshness fresh with a snapshot age
- **THEN** the Overview shows the fresh state and age without a stale warning

#### Scenario: Stale data shown with age
- **WHEN** a source reports freshness stale with cached data
- **THEN** the Overview shows the stale state and snapshot age and keeps the cached data visibly labeled stale

#### Scenario: Disconnected collector with fresh cache
- **WHEN** a source reports collector disconnected while freshness remains fresh
- **THEN** the Overview shows the disconnected state without mislabeling the snapshot as stale

### Requirement: Host and container provenance preserved
The Overview SHALL display provenance for data derived from each snapshot and MUST clearly distinguish container-scoped resource or container data from native host data.

#### Scenario: Container system snapshot labeled
- **WHEN** the system snapshot reports environment container
- **THEN** the Overview labels CPU, memory, swap, and disk values as container-scoped data and never as actual host resources

#### Scenario: Host system snapshot labeled
- **WHEN** the system snapshot reports environment host
- **THEN** the Overview labels the resource values as native host data with its collection and sampling context

#### Scenario: Container inventory provenance labeled
- **WHEN** the container snapshot reports environment container
- **THEN** the Overview labels that snapshot as container-collected data and does not present it as native host Docker data

#### Scenario: Mixed provenance preserved
- **WHEN** different endpoints return a mix of host and container snapshots
- **THEN** provenance is preserved per source or shown as mixed with container data clearly identified rather than applying a single host label

### Requirement: Non-overlapping refresh behavior
The Overview SHALL start and stop polling for system, containers, projects, agents, and OpenSpec with the page lifecycle, SHALL rely on the existing health polling, and SHALL reuse each store's in-flight guard so refresh never overlaps duplicate requests for the same source.

#### Scenario: Rapid refresh does not overlap
- **WHEN** the user triggers refresh while a source request is already in flight
- **THEN** no second concurrent request is issued for that source and the active request's result updates the view

#### Scenario: Refresh all sources
- **WHEN** the user activates dashboard refresh
- **THEN** each source refreshes independently through its existing in-flight guard without blocking other sources

#### Scenario: Page teardown stops polling
- **WHEN** the Overview page is left or destroyed
- **THEN** dashboard-managed polling stops for its stores while layout-owned health polling remains unchanged

### Requirement: Navigation and responsive presentation
The Overview SHALL link to existing detail routes using existing navigation targets, and SHALL use existing dashboard UI components including UsageBar in a responsive layout suitable for narrow and wide viewports.

#### Scenario: Detail links resolve to existing pages
- **WHEN** a user selects a dashboard link for projects, agents, OpenSpec, worktrees, server, or containers
- **THEN** the target corresponds to an existing route in the application and navigation succeeds

#### Scenario: Responsive sections
- **WHEN** the Overview is viewed at narrow and wide viewport widths
- **THEN** summary cards and sections arrange responsively using existing Card, Badge, Button, and UsageBar components without horizontal overflow

### Requirement: Overview automated test coverage
The repository SHALL include automated frontend tests covering summary calculations, partial failures, freshness, navigation, preview limits, OpenSpec ordering, layout order, independent card heights, and degraded states, runnable through the existing test workflow without new dependencies.

#### Scenario: Summary and degraded-state tests run
- **WHEN** the project test workflow runs
- **THEN** automated tests verify system/container/project/agent/OpenSpec summary calculations, working-versus-total agents, genuine-zero and unavailable distinctions, Docker and metric availability states, truncated snapshots, disabled and unsupported states, and provenance

#### Scenario: Failure, freshness, and navigation tests run
- **WHEN** the project test workflow runs
- **THEN** automated tests verify independent partial-failure behavior, freshness and stale-age handling, read-only presentation, preview caps and ordering, attention placement, and that every dashboard navigation target maps to an existing route

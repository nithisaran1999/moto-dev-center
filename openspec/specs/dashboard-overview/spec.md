# dashboard-overview Specification

## Purpose
Defines the read-only Overview dashboard that aggregates existing health, system, containers, project, agent, and OpenSpec API data into summary metrics, active-development, infrastructure, and attention sections with explicit availability, freshness, provenance, and degradation states.

## Requirements

### Requirement: Overview uses real API data and existing stores
The Overview SHALL aggregate existing read-only health, system, containers, projects, agents, OpenSpec, tasks, and AI usage API data through existing typed stores, parsers, and helpers, or read-only sources that reuse those contracts. It MUST NOT display mock metrics, demo badges, fabricated values, or unsupported service data, and SHALL offer only navigation, refresh, and retry actions.

#### Scenario: Real dashboard loads
- **WHEN** the Overview page opens while the existing APIs return health, system, container, project, agent, OpenSpec, task, and AI usage status
- **THEN** the page renders those real values through existing stores/parsers or read-only sources using the same contracts and shows no demo-data badge, mock metric, or placeholder activity

#### Scenario: Existing stores and components are reused
- **WHEN** the browser renders Overview data
- **THEN** it reuses existing typed stores, task/AI usage parsing and formatting helpers, infrastructure helpers, and shared UI components without a new backend endpoint, direct Docker or filesystem access, or duplicate collection logic

#### Scenario: Read-only controls only
- **WHEN** a developer views the Overview page
- **THEN** the only interactive controls are navigation links and refresh or retry actions, with no task create/edit/transition/archive, container start/stop/log/environment access, agent control, OpenSpec mutation, merge, or worktree-mutation actions

#### Scenario: Provider-neutral presentation
- **WHEN** discovered projects have GitHub, GitLab, other, or unknown remotes, or AI usage reports OpenCode Go Plus and ChatGPT/Codex providers
- **THEN** the Overview shows only existing provider classifications and labels and does not introduce provider-specific API calls or behavior beyond the existing AI usage provider fields

### Requirement: Project and worktree summary calculation
The Overview's Active Development metrics SHALL report the count of discovered projects excluding linked worktrees, the total number of linked worktrees, the number of dirty projects and linked worktrees, and active worktree branches using only available project snapshot fields.

#### Scenario: Projects and worktrees counted
- **WHEN** a project snapshot contains two projects with one linked worktree each, and one linked worktree is dirty
- **THEN** the Active Development view shows two projects, two linked worktrees, and one dirty worktree

#### Scenario: Linked worktrees are not projects
- **WHEN** a project has multiple linked worktrees and no other projects are discovered
- **THEN** the project total is one rather than the total number of project and worktree paths

#### Scenario: Clean linked worktrees are not dirty
- **WHEN** a project snapshot contains linked worktrees whose working trees are all clean
- **THEN** the dirty worktree count is genuinely zero and is presented as zero, not unavailable

#### Scenario: Branches and detached HEAD are truthful
- **WHEN** a project or linked worktree is on a branch or detached HEAD
- **THEN** Active Development shows the branch name or an explicit Detached HEAD state without inventing a branch

### Requirement: Agent summary calculation
The Overview's Active Development agent activity SHALL report working, idle, and stale counts from effective states plus total reported agents, and list working, waiting, idle, and stale agents in state order with branch-first location labels. Working, idle, and stale states SHALL be clearly distinguished in text, and only effective `working`, `idle`, and `stale` states count in those buckets.

#### Scenario: Agent states are counted separately
- **WHEN** an available agent snapshot contains working, idle, stale, waiting, completed, error, and unknown agents
- **THEN** the active agent activity counts only the working agents as working, the idle agents as idle, the stale agents as stale, and reports the total agent count separately

#### Scenario: Working agents are distinct from total agents
- **WHEN** a snapshot contains one working agent and three idle agents
- **THEN** the view shows one working agent while clearly reporting four total agents

#### Scenario: Genuine zero agents
- **WHEN** an available snapshot reports an active status bridge and an empty agent list without truncation
- **THEN** working, idle, stale, and total counts are shown as genuine zero values rather than unavailable or disabled

#### Scenario: Agent association is shown
- **WHEN** an active agent is matched to a project or linked worktree
- **THEN** Active Development shows its branch or Detached HEAD state prominently with its state, worktree/project context, and association, or explicitly marks it unassociated when unmatched

#### Scenario: Working, idle, and stale agents are clearly distinguished
- **WHEN** an available agent snapshot contains working, idle, and stale agents
- **THEN** working agents are listed before waiting/idle/stale entries and each state is labeled distinctly in text without relying on color alone

### Requirement: OpenSpec summary calculation
The Overview's Active Development OpenSpec progress SHALL group non-archived changes by canonical project identity plus change name, count those groups as active changes, and separately report workspace occurrences and unique workspaces. It SHALL aggregate completed/total task counts once per project/change group rather than double-counting the same change across worktrees, preserve workspace-qualified identities, and surface divergent worktree progress without hiding it.

#### Scenario: Active changes and task progress aggregated
- **WHEN** non-archived changes report two of four tasks and one of two tasks completed alongside an archived change with tasks
- **THEN** the view shows two active changes and three of six tasks completed with fifty percent progress, excluding the archived tasks

#### Scenario: Active changes without tasks
- **WHEN** non-archived changes exist but report zero total tasks
- **THEN** the view shows the active change count and reports zero of zero tasks without displaying a misleading positive progress percentage

#### Scenario: Archived-only changes
- **WHEN** a snapshot contains only archived changes
- **THEN** the active change count is genuinely zero and archived tasks are not included in task progress

#### Scenario: Incomplete changes prioritized
- **WHEN** active OpenSpec changes include planning, implementation, and tasks-complete entries
- **THEN** planning and implementation entries appear before tasks-complete entries while all active changes remain available to the detail view

#### Scenario: Repeated changes across worktrees do not double-count totals
- **WHEN** the same active change name appears in multiple workspaces of the same canonical project with task progress
- **THEN** active-change and task totals count that project/change group once, workspace occurrences and unique workspaces are reported separately, and each occurrence retains a workspace-qualified identity and branch/worktree label

#### Scenario: Same change name in different projects remains separate
- **WHEN** the same active change name appears in two different canonical projects
- **THEN** it is counted as two active change groups rather than merged by name alone

#### Scenario: Divergent progress across worktrees is visible
- **WHEN** workspace occurrences of the same project/change group report different task progress
- **THEN** the group reports a progress range and per-workspace progress instead of hiding divergence behind one representative value

### Requirement: Container summary uses real inventory
The Overview's Infrastructure container status SHALL report running, stopped, and unhealthy container counts from the available container snapshot when Docker status is `available`, counting `running` state and `unhealthy` health. It SHALL distinguish Docker `disabled`, `unsupported`, `unavailable`, missing snapshots, stale/partial bridge metadata, and truncation from genuine zero counts.

#### Scenario: Running and unhealthy containers counted
- **WHEN** a fresh container snapshot has Docker `available` with two running containers and one unhealthy container
- **THEN** Infrastructure shows two running containers, stopped containers, and one unhealthy container

#### Scenario: Available Docker with no containers is genuinely zero
- **WHEN** a fresh snapshot reports Docker `available` with an empty container inventory
- **THEN** running, stopped, and unhealthy counts are shown as genuine zeros rather than unavailable or unsupported

#### Scenario: Disabled or unsupported Docker is not zero
- **WHEN** the container snapshot reports Docker `disabled` or `unsupported`
- **THEN** Infrastructure labels that state with its reason instead of showing zero running or zero unhealthy containers

#### Scenario: Docker unavailable is not empty inventory
- **WHEN** the container snapshot reports Docker `unavailable`
- **THEN** Infrastructure shows the unavailable Docker state and reason rather than zero containers

#### Scenario: Truncated container inventory is partial
- **WHEN** an available Docker snapshot reports `truncated: true`, partial bridge metadata, or stale bridge metadata
- **THEN** running, stopped, and unhealthy counts are labeled partial or stale rather than complete live totals

#### Scenario: Container snapshot or request unavailable
- **WHEN** the containers request failed or no container snapshot is available
- **THEN** Infrastructure shows an unavailable or error state rather than numeric counts

### Requirement: Active development section
The Active Development section SHALL show active projects/worktrees with branch-first labels, prioritize conflicted, dirty, and agent-active worktrees, show working/idle/stale agents distinctly, and list non-archived OpenSpec changes by branch/worktree with progress, divergent-progress visibility, and workspace-qualified identities. Each source SHALL keep independent loading, error, retry, freshness, partial, disabled, and provenance states.

#### Scenario: Dirty projects listed
- **WHEN** a project snapshot includes projects with uncommitted changes
- **THEN** the section lists those dirty projects with their change or conflict indicators and links to the Projects page

#### Scenario: Dirty linked worktree listed
- **WHEN** a project snapshot includes a linked worktree with uncommitted changes
- **THEN** the section lists the linked worktree with its branch or detached-HEAD state emphasized and its worktree/path context, prioritizing conflicted and dirty entries ahead of clean entries

#### Scenario: Branch-first presentation avoids repeated project names
- **WHEN** multiple worktrees belong to the same project
- **THEN** branch names are the primary row labels and the project name is not repeated for every worktree

#### Scenario: OpenSpec changes identified by branch/worktree
- **WHEN** active OpenSpec changes are listed
- **THEN** each change is identified by branch and worktree/main context while preserving workspace-qualified identity rather than repeated project names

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

#### Scenario: One Active Development source fails
- **WHEN** projects, agents, or OpenSpec data is unavailable, stale, partial, disabled, or loading while other sources succeed
- **THEN** only the affected Active Development subsection shows its own state and the other subsections remain usable

### Requirement: Active development previews and ordering
The Daily Focus and Active Development lists SHALL preview a bounded number of items (at most five per list or group) while preserving full source totals, partial/truncation indicators, and links to the corresponding detail pages. The OpenSpec preview SHALL order incomplete (`planning`, `implementation`) changes before `tasks_complete` changes without dropping completed changes from the model or detail view.

#### Scenario: Preview capped at five items
- **WHEN** a Daily Focus category or Active Development list contains more than five items
- **THEN** the preview renders at most five items and shows the real total and a link to the relevant detail page

#### Scenario: Incomplete OpenSpec changes prioritized
- **WHEN** active OpenSpec changes include planning, implementation, and tasks-complete entries
- **THEN** planning and implementation entries appear before tasks-complete entries while all active changes remain present in data and detail views

#### Scenario: Counts remain complete when preview is capped
- **WHEN** previews are limited to five items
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
The Infrastructure section SHALL present a compact view of CPU utilization, load averages when available, CPU temperature when available, RAM and swap usage, configured disk mount utilization, container inventory status, and service health from available snapshots. It SHALL preserve system identity/uptime and sampling timestamps where useful without duplicating full Server or Containers page detail.

#### Scenario: System resources rendered
- **WHEN** the system snapshot reports CPU utilization and load, RAM, swap, and configured mount utilization
- **THEN** Infrastructure renders those numeric values and usage bars with the system provenance and collection/sample timing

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
- **THEN** the Infrastructure section labels affected or total results as partial rather than complete

#### Scenario: Container and service health included
- **WHEN** the container snapshot reports Docker availability and inventory and the health/collector sources report connectivity
- **THEN** Infrastructure shows container running/stopped/unhealthy status and service health for the backend API, collector domains, and Docker availability without probing new services or systemd units

### Requirement: Infrastructure connectivity, freshness, and unavailable states
The Infrastructure section SHALL display collector connectivity, snapshot freshness, snapshot age, backend API health, and Docker availability, and SHALL show independent unavailable, error, stale, disconnected, disabled, unsupported, or loading states without placeholder host values or fabricated healthy service claims.

#### Scenario: Fresh connected system data
- **WHEN** the system endpoint reports connected true and freshness fresh with a snapshot age
- **THEN** Infrastructure displays fresh connectivity and age without stale or disconnected warnings

#### Scenario: System snapshot unavailable
- **WHEN** the system endpoint has no snapshot or its request failed
- **THEN** Infrastructure shows an unavailable or error state with retry rather than placeholder host or zero resource values

#### Scenario: Disconnected collector with cached resources
- **WHEN** the system endpoint reports collector connected false with a cached snapshot
- **THEN** the section keeps the cached resource values visible with a disconnected notice and latest error while preserving their freshness

#### Scenario: Stale system snapshot
- **WHEN** the system endpoint reports freshness stale with cached resources
- **THEN** the section shows a stale indicator and snapshot age while retaining the cached metrics visibly stale

#### Scenario: Service health is truthful
- **WHEN** backend health, collector connectivity, or Docker availability is unavailable, disconnected, disabled, unsupported, or unknown
- **THEN** the service health view reports that exact state and does not show a healthy all-clear for that service

### Requirement: Attention required items
The Overview SHALL highlight genuine warnings and unavailable data without redundant all-clear cards. It SHALL report backend unavailability, disconnected collectors, stale snapshots, Git conflicts, stale agents, unhealthy containers, partial/truncated data, and genuinely unavailable integrations. Intentionally disabled integrations SHALL be informational inline states and MUST NOT appear as actionable warnings.

#### Scenario: Disconnected collector reported
- **WHEN** a data source reports collector connectivity false
- **THEN** the warning view shows a disconnected-collector item for that source including its latest error when available

#### Scenario: Stale snapshot reported
- **WHEN** a data source reports freshness stale
- **THEN** the warning view shows a stale-snapshot item with the snapshot age and preserves any cached data as stale

#### Scenario: Git conflict reported
- **WHEN** any available project or linked worktree reports unresolved merge conflicts
- **THEN** the warning view identifies the conflicted project or worktree and links to the Projects page

#### Scenario: Stale agent reported
- **WHEN** an available agent snapshot contains an agent with effective state stale
- **THEN** the warning view identifies that agent with its reported state or heartbeat context and links to the Agents page

#### Scenario: Unhealthy container reported
- **WHEN** an available Docker snapshot contains a container with health `unhealthy`
- **THEN** the warning view identifies the unhealthy container and links to the Containers page without exposing container controls or private metadata

#### Scenario: Docker cannot be evaluated
- **WHEN** Docker reports `unavailable`, or the container request failed or has no snapshot
- **THEN** the warning view shows that container health cannot be determined rather than claiming there are no unhealthy containers

#### Scenario: Intentionally disabled integrations are informational
- **WHEN** Docker is disabled/unsupported, tasks are disabled, agent monitoring is disabled/unsupported, the workspace publisher is disabled, or AI usage is disabled
- **THEN** the integration state is shown inline as informational and does not appear in the actionable warning list

#### Scenario: Truncated container inventory
- **WHEN** the available Docker inventory reports `truncated: true`
- **THEN** the warning view labels container-health findings as partial rather than complete

#### Scenario: No concerns in fully available sources
- **WHEN** available sources report no disconnected collectors, stale snapshots, conflicts, stale agents, unhealthy containers, or unavailable/partial data and container health is available without truncation
- **THEN** the Overview does not render a warning callout and may show a compact no-warnings status without a redundant card

#### Scenario: Disabled integrations do not create false warnings
- **WHEN** the only degraded states are intentionally disabled integrations
- **THEN** the actionable warning list is empty while the affected sections still label their disabled states truthfully

### Requirement: Dashboard layout and card presentation
The Overview SHALL present a compact actionable workspace ordered Daily Focus, Active Development, AI Usage, and Infrastructure, with genuine warnings/unavailable data highlighted near the top or inline. It SHALL use clear hierarchy, aligned dense rows, flat divided lists instead of nested cards, minimal badges/status repetition, independent card heights, responsive widths, existing theme tokens, and shared components.

#### Scenario: Attention required follows summary cards
- **WHEN** the Overview renders its sections
- **THEN** genuine warnings and unavailable data appear near the top or inline, and Daily Focus appears before Active Development, AI Usage, and Infrastructure as the primary actionable area

#### Scenario: Active Development and AI Usage follow
- **WHEN** the Overview renders on a wide viewport
- **THEN** Active Development and AI Usage arrange compactly with responsive columns and keep independent content heights

#### Scenario: Cards keep independent heights
- **WHEN** cards or panels in the same responsive row have different content lengths
- **THEN** each keeps its own content height rather than stretching to match the tallest item

#### Scenario: Responsive width and density
- **WHEN** the Overview is viewed at narrow, medium, and wide viewport widths
- **THEN** sections reflow responsively without horizontal overflow, use the available page width at large viewports, align dense rows consistently, and avoid nested cards, redundant badges, or repeated status labels

#### Scenario: Themes preserved
- **WHEN** the user selects light, dark, or system theme
- **THEN** all Overview sections, charts, badges, borders, and warnings remain legible and use the existing theme tokens without introducing a separate theme

### Requirement: Independent loading, error, and partial availability
Each Overview source SHALL have independent loading, error, retry, and partial presentation so a failure, disabled state, or pending request in one source does not block or zero-fill other sources, and other available sections MUST remain usable. Already-loaded data SHALL remain visible during refresh or after a refresh error.

#### Scenario: One endpoint fails
- **WHEN** one API request among health, system, containers, projects, agents, OpenSpec, tasks, or AI usage fails or times out while other requests return data
- **THEN** the affected section or metrics show an error or unavailable state with retry while the other sections still render their real data

#### Scenario: Initial loading remains independent
- **WHEN** any source request is still pending on first load
- **THEN** each pending section shows a loading state without claiming zero values or blocking already-loaded sections

#### Scenario: Existing data retained during refresh
- **WHEN** a source has already loaded data and a later refresh is pending or fails
- **THEN** the existing data remains visible with its error or freshness state rather than being replaced by zero values

#### Scenario: Disabled source is not an empty result
- **WHEN** tasks, AI usage, Docker, or an agent integration is disabled or misconfigured
- **THEN** the affected section shows its explicit disabled/configuration state rather than an empty or zero result

### Requirement: Availability and degradation states are distinct
The Overview SHALL visibly distinguish unavailable data, disabled integration, truncated snapshots, unsupported capability, not-applicable metrics, partial/stale data, and genuine zero values in Daily Focus, Active Development, AI Usage, Infrastructure, and warnings.

#### Scenario: Unavailable source versus genuine zero
- **WHEN** one source has no snapshot and another returns an available empty snapshot
- **THEN** the first is labeled unavailable while the second shows genuine zero counts

#### Scenario: Truncated snapshot marked partial
- **WHEN** a system, container, project, agent, OpenSpec, task, or AI usage response reports truncation or a bounded result is incomplete
- **THEN** the derived counts and affected sections are labeled partial or truncated rather than presented as complete totals

#### Scenario: Disabled or unsupported is not zero
- **WHEN** Docker is disabled, agent monitoring is disabled, tasks are disabled/configuration-invalid, AI usage is disabled, or an integration or metric is unsupported or not applicable
- **THEN** the Overview labels that state with its reason and does not display a genuine zero measurement

#### Scenario: Task feature errors are explicit
- **WHEN** the task API reports disabled-by-default access, invalid origin/configuration, incompatible schema, or unavailable storage
- **THEN** Daily Focus shows that exact state and does not claim there are no tasks

### Requirement: Freshness and stale age reporting
The Overview SHALL show freshness and snapshot age where the API reports them, SHALL label stale data as stale, and SHALL preserve disconnected connectivity independently from freshness. For sources without snapshot freshness (tasks), it SHALL show last-updated or error context without fabricating a freshness state.

#### Scenario: Fresh data shown
- **WHEN** a source reports freshness fresh with a snapshot age
- **THEN** the Overview shows the fresh state and age without a stale warning

#### Scenario: Stale data shown with age
- **WHEN** a source reports freshness stale with cached data
- **THEN** the Overview shows the stale state and snapshot age and keeps the cached data visibly labeled stale

#### Scenario: Disconnected collector with fresh cache
- **WHEN** a source reports collector disconnected while freshness remains fresh
- **THEN** the Overview shows the disconnected state without mislabeling the snapshot as stale

#### Scenario: Task source freshness is not fabricated
- **WHEN** the task API succeeds or fails
- **THEN** Daily Focus shows its own last-updated/error context and does not invent a snapshot freshness or age

### Requirement: Host and container provenance preserved
The Overview SHALL display provenance for data derived from each snapshot and MUST clearly distinguish container-scoped resource or container data from native host data. AI usage metadata source and local coverage SHALL be labeled separately, and tasks SHALL be labeled as API task data rather than host/container snapshot data.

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

#### Scenario: AI usage scopes and metadata labeled
- **WHEN** AI usage data is displayed
- **THEN** account-wide provider limits, locally observed project usage, metadata source, freshness, and opt-in coverage are labeled separately and never combined into one total

### Requirement: Non-overlapping refresh behavior
The Overview SHALL start and stop polling for its page-owned sources with the page lifecycle, SHALL rely on the existing layout-owned health polling, and SHALL reuse each source's in-flight guard so refresh never overlaps duplicate requests for the same source. Countdown and calendar-date updates SHALL be local timers and MUST NOT issue additional API requests.

#### Scenario: Rapid refresh does not overlap
- **WHEN** the user triggers refresh while a source request is already in flight
- **THEN** no second concurrent request is issued for that source and the active request's result updates the view

#### Scenario: Refresh all sources
- **WHEN** the user activates dashboard refresh
- **THEN** each source refreshes independently through its existing in-flight guard without blocking other sources

#### Scenario: Page teardown stops polling
- **WHEN** the Overview page is left or destroyed
- **THEN** dashboard-managed polling and local countdown/date timers stop for its sources while layout-owned health polling remains unchanged

#### Scenario: No duplicate requests for one source
- **WHEN** the Overview loads or polls
- **THEN** it issues at most one request per source endpoint through one store or read-only source and does not duplicate fetches for the same data

### Requirement: Navigation and responsive presentation
The Overview SHALL link to existing detail routes using existing navigation targets, and SHALL use existing dashboard UI components including UsageBar in a responsive layout suitable for narrow, medium, and wide viewports. Links SHALL be actionable from each section without adding mutation controls.

#### Scenario: Detail links resolve to existing pages
- **WHEN** a user selects a dashboard link for tasks, projects, agents, OpenSpec, worktrees, server, containers, or AI usage
- **THEN** the target corresponds to an existing route in the application and navigation succeeds

#### Scenario: Responsive sections
- **WHEN** the Overview is viewed at narrow and wide viewport widths
- **THEN** sections arrange responsively using existing Card, Badge, Button, UsageBar, and Lucide components without horizontal overflow

#### Scenario: Actionable navigation
- **WHEN** a section has more items than its preview or an unavailable/degraded state
- **THEN** it provides a clear link to the relevant detail page or retry action without offering mutation controls

### Requirement: Overview automated test coverage
The repository SHALL include automated frontend tests covering Daily Focus categorization and date boundaries, Active Development metrics and ordering, AI usage scope separation and countdowns, Infrastructure warnings/unavailable states, independent loading/error/disabled/stale/partial states, provenance, navigation, accessibility/responsive presentation, read-only presentation, and regression checks runnable through the existing test workflow without new dependencies.

#### Scenario: Summary and degraded-state tests run
- **WHEN** the project test workflow runs
- **THEN** automated tests verify task categories, overdue/approaching date boundaries, done/archived exclusion, bounded-result partial state, task disabled/configuration errors, branch prioritization for conflicted/dirty/active worktrees, working/idle/stale agent distinction, OpenSpec project/change grouping, separate occurrence and unique-workspace counts, divergent progress visibility, and workspace-qualified identities, preview caps, account-wide versus local AI usage separation without summing, provider limit/remaining/reset countdown states, informational disabled states versus actionable warnings, unavailable/disabled/partial/stale states, CPU/RAM/disk/container/service-health metrics, and warning/unavailable distinctions

#### Scenario: Failure, freshness, and navigation tests run
- **WHEN** the project test workflow runs
- **THEN** automated tests verify independent partial failures, freshness/stale-age handling, section order, branch-first/flat-list presentation, detail navigation, theme tokens, responsive/keyboard accessibility expectations, meaningful chart/progress usage, existing theme-token usage, every dashboard navigation target maps to an existing route, no demo/fabricated content, and only read-only navigation/refresh/retry controls

### Requirement: Daily Focus task categories
The Overview SHALL provide a Daily Focus section for tasks in progress, awaiting review, overdue, and approaching their due dates. It SHALL read active non-archived tasks from the existing read-only task API through one bounded request using the existing parser, derive categories using calendar-date due-date semantics without timezone conversion, exclude done and archived tasks, preserve full totals and partial state when the bounded response is incomplete, and link to the Tasks page.

#### Scenario: Tasks are categorized for today
- **WHEN** active tasks include an in-progress task, a review task, a task due before today, and a task due from today through seven calendar days ahead
- **THEN** Daily Focus shows the in-progress task under In progress, the review task under Awaiting review, the earlier task under Overdue, and the near-due task under Due soon

#### Scenario: Done and archived tasks are excluded
- **WHEN** the task data contains done or archived tasks with due dates
- **THEN** Daily Focus excludes them from all four focus categories

#### Scenario: Date boundaries are deterministic
- **WHEN** a task due date equals today or is seven calendar days ahead
- **THEN** it is classified as approaching its due date, while a task due yesterday is overdue and a task due eight calendar days ahead is not approaching

#### Scenario: Bounded task response is partial
- **WHEN** the task API reports a total greater than the bounded returned items
- **THEN** Daily Focus marks its counts/lists partial rather than claiming complete results and links to the Tasks page for the full list

#### Scenario: Task API is disabled or fails
- **WHEN** the task API reports disabled/configuration/storage errors, times out, or has no data
- **THEN** Daily Focus shows the explicit disabled/error/unavailable state with retry where applicable and does not present zero tasks as a successful empty result

#### Scenario: Daily Focus is read-only
- **WHEN** a developer views Daily Focus
- **THEN** it offers only navigation to the Tasks page and refresh/retry controls, with no task creation, status change, edit, archive, or agent execution action

### Requirement: AI Usage limits and scope separation
The Overview SHALL present a compact AI Usage section for OpenCode Go Plus and ChatGPT/Codex usage limits, remaining allowance, and reset countdowns, plus a separately labeled locally observed usage scope. Account-wide provider limits/usage and locally observed project usage SHALL remain separate accounting scopes and MUST NOT be summed or displayed as one total.

#### Scenario: OpenCode Go Plus limits render
- **WHEN** the API provides OpenCode Go Plus subscription windows with used percentage, remaining percentage, and reset time
- **THEN** the section shows the provider plan/status, each window's usage and remaining allowance, and a reset countdown derived from the reset time

#### Scenario: ChatGPT/Codex limits render
- **WHEN** the API provides ChatGPT/Codex rate-limit windows with used/remaining percentage and reset time
- **THEN** the section shows those returned windows and countdowns without assuming windows the provider did not return

#### Scenario: Unavailable provider limits remain truthful
- **WHEN** a provider is disabled, unauthenticated, unavailable, partial, stale, or returns no limit windows
- **THEN** its row shows the explicit provider/metadata state and error or reason without fabricated `0%`, reset time, or remaining allowance

#### Scenario: Account-wide and local scopes stay separate
- **WHEN** both account-wide provider usage and locally observed project usage are present
- **THEN** the section labels them as separate account-wide and local scopes and does not compute or display a combined total

#### Scenario: Local scope is truthful
- **WHEN** local project usage is disabled, unavailable, partial, stale, empty, or available for participating projects
- **THEN** the local scope shows that exact state, labels coverage as limited to opted-in participating projects, and does not claim uninstrumented projects have zero usage

#### Scenario: Reset countdown updates without extra requests
- **WHEN** the reset countdown or current date changes while the Overview is open
- **THEN** the displayed countdown/relative date updates from local time without issuing additional API requests

#### Scenario: AI usage controls are read-only
- **WHEN** a developer views AI Usage on the Overview
- **THEN** only navigation to the AI Usage page and refresh/retry controls are available, with no credential, login, reset-credit, or provider-mutation controls

### Requirement: Accessibility and keyboard/screen-reader behavior
The Overview SHALL be keyboard and screen-reader accessible, with semantic headings and landmarks, discernible link/button names, focus-visible styling, text or accessible labels for status that is not conveyed by color alone, accessible progress bars for utilization/limits/progress, and predictable responsive reading order. It SHALL preserve usable touch targets and avoid horizontal scrolling at narrow viewports.

#### Scenario: Keyboard navigation reaches sections and actions
- **WHEN** a keyboard-only user tabs through the Overview
- **THEN** refresh/retry buttons and section navigation links receive visible focus and activate with standard keyboard controls in a logical order

#### Scenario: Progress and status are exposed to assistive technology
- **WHEN** a screen reader inspects CPU/RAM/disk bars, subscription limits, or OpenSpec progress
- **THEN** each progress indicator has an accessible name and value, and warnings/statuses expose textual labels rather than relying only on color

#### Scenario: Headings and regions are structured
- **WHEN** a screen reader navigates by headings or landmarks
- **THEN** the Overview exposes a clear heading hierarchy for Daily Focus, Active Development, AI Usage, Infrastructure, and warning content without skipping or duplicating primary headings

#### Scenario: Narrow viewport remains usable
- **WHEN** the Overview is viewed on a narrow mobile viewport
- **THEN** content reflows without horizontal scrolling, links and controls remain operable, and no information is available only on hover

### Requirement: Meaningful charts and visualizations
The Overview SHALL use meaningful visualizations only where they clarify real data: utilization bars for CPU/RAM/disk, progress bars for subscription limits and OpenSpec task progress, and compact status indicators for containers/service health. It MUST NOT add decorative charts, fabricated time series, sparklines without history data, or a new chart dependency.

#### Scenario: Utilization and limit bars show real values
- **WHEN** CPU, RAM, disk, subscription limit, or OpenSpec progress values are available
- **THEN** the section renders an accessible bar with the real percentage/value and textual context

#### Scenario: Unavailable metrics do not render fake charts
- **WHEN** a metric, limit, or progress value is unavailable, unsupported, not applicable, disabled, or stale
- **THEN** the section shows the availability label/reason or stale indicator instead of a zero-filled or fabricated chart

#### Scenario: No decorative charts for counts
- **WHEN** the Overview displays counts such as projects, worktrees, agents, containers, or tasks
- **THEN** it uses compact numeric/status presentation rather than inventing trend charts or sparklines without historical data

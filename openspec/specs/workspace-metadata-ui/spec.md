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
Workspace pages and Overview SHALL display provenance and collection/publication timestamps, labeling host data as host and container data as container. Presentation SHALL remain read-only by default with navigation/refresh/retry only; manual operator CLI guidance may appear as static informational content, never as executable Dashboard create/cleanup controls or automatic/inline destructive actions.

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

### Requirement: Worktrees page lifecycle visibility and filters
The Worktrees page SHALL render published worktrees with read-only lifecycle classifications, reasons, cleanup readiness/blockers, task/agent context, filters, and truthful provenance/freshness/degraded states. It MAY show static manual operator CLI guidance. It MUST NOT expose create/cleanup execution, force, branch deletion, session removal, automatic cleanup, arbitrary shell, or Git mutation controls.

#### Scenario: Worktree lifecycle details render
- **WHEN** the lifecycle API returns linked-worktree assessments with clean/dirty/conflicted, merged/unmerged/unknown, unpushed, active/inactive/potentially-abandoned/unknown, and cleanup readiness states
- **THEN** the Worktrees page renders each worktree with textual badges and reasons, integration branch context, associated agents/tasks, and explicit unknown/stale explanations

#### Scenario: Lifecycle filters narrow displayed worktrees
- **WHEN** a user selects Git, merge, unpushed, activity, or cleanup-readiness filters
- **THEN** the page displays only matching worktrees, preserves total/filtered context, and provides a clear reset/empty state without fabricating data

#### Scenario: Cleanup candidates are read-only
- **WHEN** a worktree is classified `ready` or has blockers
- **THEN** the page displays read-only candidate/blocker information and no cleanup preview or cleanup execution action; static manual CLI guidance does not provide Dashboard execution

### Requirement: Agents page lifecycle visibility and filters
The Agents page SHALL extend existing agent metadata with lifecycle grouping and filters that distinguish working, idle, stale, unknown, waiting, completed, and error agents, canonical project/worktree association, and cleanup impact. It MUST label idle and unverifiable agents as not safe to terminate/cleanup blockers, preserve existing integration/provenance/truncation states, and expose no agent control actions.

#### Scenario: Agent lifecycle states and filters render
- **WHEN** the agent snapshot contains working, idle, stale, unknown, waiting, completed, and error agents across associated and unassociated workspaces
- **THEN** the page distinguishes each state/reported state, shows exact canonical association or explicit unassociated status, and filters by lifecycle state and association

#### Scenario: Idle agent is not presented as safe to terminate
- **WHEN** an agent is fresh and idle and associated with a worktree
- **THEN** the page labels it idle and indicates it blocks/requires manual review for cleanup rather than calling it safe to terminate

#### Scenario: Agent monitoring degraded states remain truthful
- **WHEN** the agent snapshot is stale, truncated, disconnected, or the Pi bridge is disabled/unavailable/unsupported
- **THEN** the page shows those existing degraded states and does not claim zero agents or cleanup-ready worktrees

### Requirement: Lifecycle navigation and query-parameter deep links
Worktrees and Agents pages SHALL provide read-only deep links using allowlisted query parameters to filtered Worktrees, Agents, and Tasks views. Target pages SHALL validate and apply safe filters on load, support clearing them, and MUST NOT treat malformed or unknown parameters as trusted paths or mutations.

#### Scenario: Worktree card navigates to filtered agents or tasks
- **WHEN** a user selects the agents or tasks link on a worktree assessment
- **THEN** the browser navigates to the corresponding read-only filtered view with the canonical path encoded and the target page applies the matching filter

#### Scenario: Invalid or unknown query parameters are handled safely
- **WHEN** a deep link contains an unknown filter, malformed encoding, control characters, or a path not present in current snapshots
- **THEN** the page shows a safe empty/ignored filter state with no error mutation, path guessing, or fabricated results

### Requirement: Lifecycle UI degraded states and design consistency
Lifecycle UI additions SHALL remain compact and use the existing Svelte 5/Tailwind/shadcn-svelte/Lucide design system and existing themes without adding a new theme system, login/identity controls, or destructive mutation controls. Lifecycle request loading, errors, retries, stale/unavailable/disabled/partial states, host/container provenance, and non-color-only accessible labels SHALL be explicit.

#### Scenario: Lifecycle API failure or degraded state is truthful
- **WHEN** the lifecycle API request fails, times out, returns unavailable/disabled data, or reports stale/truncated context
- **THEN** the pages show a visible error/retry or degraded notice, preserve any existing base worktree/agent metadata already available, and never present lifecycle readiness as ready

#### Scenario: Compact accessible lifecycle controls use existing themes
- **WHEN** lifecycle filters, badges, blocker lists, or navigation links render
- **THEN** they use existing design-system components and theme tokens, show text/accessible labels rather than color alone, keep layout compact and responsive, and add no delete/terminate/merge/checkout/cleanup or identity controls

### Requirement: Lifecycle UI regression tests
Frontend tests SHALL cover strict parsing of lifecycle API responses, lifecycle/filter/query helpers, Worktrees and Agents rendering states, blocker/reason labels, idle-agent not-safe-to-terminate messaging, deep-link parsing/validation, degraded/disabled/stale/truncated states, provenance, compact/theme conventions, and absence of forbidden mutation or agent-control actions.

#### Scenario: Lifecycle frontend fixture matrix passes
- **WHEN** frontend tests run
- **THEN** they verify parsing, filters, navigation query encoding/validation, all lifecycle/cleanup/agent label states, degraded/unknown handling, and forbidden-control absence using deterministic fixtures

### Requirement: Read-only Dashboard manual guidance without operation controls
Projects and Worktrees SHALL display static manual CLI guidance clearly separate from existing read-only metadata/lifecycle. Dashboard code SHALL NOT include old operation stores/dialogs/history, execute creation/cleanup, fetch operation endpoints, invoke arbitrary commands, or imply automatic creation/fallback.

#### Scenario: Guidance does not become an execution surface
- **WHEN** Dashboard source/rendering is inspected
- **THEN** guidance contains no forms, buttons, click handlers, fetch/API calls, or browser-to-host invocation and clearly says creation requires manual non-root operator CLI

#### Scenario: Existing read-only features remain
- **WHEN** manual guidance is present on Projects and Worktrees
- **THEN** existing refresh/navigation/lifecycle filters/table/provenance/freshness behavior and corresponding tests remain intact

#### Scenario: Static guidance preserves design and accessibility
- **WHEN** manual operator guidance renders in light/dark themes and desktop/mobile layouts
- **THEN** it reuses existing components/tokens, remains readable without overflow, uses text labels, and adds no execution/identity controls

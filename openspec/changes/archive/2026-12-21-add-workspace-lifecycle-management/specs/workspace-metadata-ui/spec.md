# Spec Delta

## ADDED Requirements

### Requirement: Worktrees page lifecycle visibility and filters
The Worktrees page SHALL extend the existing published project/worktree view with read-only lifecycle classifications, integration branch/merge/unpushed/activity reasons, cleanup readiness and blockers, associated task/agent context, and filters for Git, merge, unpushed, activity, and cleanup-readiness states. It MUST preserve existing publisher/provenance/freshness/degraded states and MUST NOT expose deletion, cleanup execution, branch/worktree/session removal, or Git mutation controls.

#### Scenario: Worktree lifecycle details render
- **WHEN** the lifecycle API returns linked-worktree assessments with clean/dirty/conflicted, merged/unmerged/unknown, unpushed, active/inactive/potentially-abandoned/unknown, and cleanup readiness states
- **THEN** the Worktrees page renders each worktree with textual badges and reasons, integration branch context, associated agents/tasks, and explicit unknown/stale explanations

#### Scenario: Lifecycle filters narrow displayed worktrees
- **WHEN** a user selects Git, merge, unpushed, activity, or cleanup-readiness filters
- **THEN** the page displays only matching worktrees, preserves total/filtered context, and provides a clear reset/empty state without fabricating data

#### Scenario: Cleanup candidates are read-only
- **WHEN** a worktree is classified `ready` or has blockers
- **THEN** the page displays it as a read-only candidate with reasons/blockers and provides no cleanup, delete, branch removal, or execution action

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
Lifecycle UI additions SHALL remain compact and use the existing Svelte 5/Tailwind/shadcn-svelte/Lucide design system and existing themes without adding a new theme system, login/identity controls, or mutation controls. Lifecycle request loading, errors, retries, stale/unavailable/disabled/partial states, host/container provenance, and non-color-only accessible labels SHALL be explicit.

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

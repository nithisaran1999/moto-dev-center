# Spec Delta

## MODIFIED Requirements

### Requirement: Workspace provenance and read-only presentation
Workspace pages and Overview SHALL display provenance and collection/publication timestamps, labeling host data as host and container data as container. Presentation SHALL remain read-only by default with navigation/refresh/retry only; manual operator CLI guidance may appear as static informational content, never as executable Dashboard create/cleanup controls or automatic/inline destructive actions.

#### Scenario: Host published data is labeled host
- **WHEN** workspace snapshots report host provenance from the native publisher
- **THEN** the pages display host provenance with collection/publication context

#### Scenario: Container published data is labeled container
- **WHEN** workspace snapshots report container provenance from development testing
- **THEN** the pages label the data as container-collected and never present it as native host workspace data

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

### Requirement: Lifecycle UI degraded states and design consistency
Lifecycle UI additions SHALL remain compact and use the existing Svelte 5/Tailwind/shadcn-svelte/Lucide design system and existing themes without adding a new theme system, login/identity controls, or destructive mutation controls. Lifecycle request loading, errors, retries, stale/unavailable/disabled/partial states, host/container provenance, and non-color-only accessible labels SHALL be explicit.

#### Scenario: Lifecycle API failure or degraded state is truthful
- **WHEN** the lifecycle API request fails, times out, returns unavailable/disabled data, or reports stale/truncated context
- **THEN** the pages show a visible error/retry or degraded notice, preserve any existing base worktree/agent metadata already available, and never present lifecycle readiness as ready

#### Scenario: Compact accessible lifecycle controls use existing themes
- **WHEN** lifecycle filters, badges, blocker lists, or navigation links render
- **THEN** they use existing design-system components and theme tokens, show text/accessible labels rather than color alone, keep layout compact and responsive, and add no delete/terminate/merge/checkout/cleanup or identity controls

## ADDED Requirements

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

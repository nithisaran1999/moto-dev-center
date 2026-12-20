# tasks-dashboard Specification

## Purpose

Defines the API-backed single-operator Tasks dashboard with Kanban and list views, search, filtering, quick creation, task details, accessible status management, context presentation, truthful disabled/configuration/origin/error/conflict/degraded states, and no implicit identity claims.

## Requirements

### Requirement: Real task data replaces the placeholder
The Tasks page SHALL fetch task data from the task API using `PUBLIC_API_BASE_URL` when configured or same-origin otherwise and MUST NOT retain placeholder metrics, demo items/badges, or fabricated counts. It SHALL show initial loading, preserve the last known view during background refreshes, expose retry/refresh on failure without claiming an empty list, and render explicit opt-in/configuration states for disabled-by-default access or missing/invalid trusted-origin configuration.

#### Scenario: Tasks load from the API
- **WHEN** the Tasks page opens while the task API returns stored tasks
- **THEN** the page renders those tasks and shows no demo-data label, placeholder count, or invented task title

#### Scenario: Initial load or request failure is explicit
- **WHEN** the first task request is pending or a task request fails or times out
- **THEN** the page shows a visible loading or error-with-retry state and does not present zero tasks as a successful result

#### Scenario: Disabled, misconfigured, or incompatible task access is not empty
- **WHEN** the task API reports disabled-by-default access, missing/invalid trusted-origin configuration, unavailable storage, incompatible schema, or unsafe storage
- **THEN** the page displays that exact state with actionable operator guidance and does not present an empty board as if no tasks exist

### Requirement: Kanban and list views
The Tasks page SHALL provide a Kanban view with columns for Backlog, Todo, In Progress, Review, and Done and a list view showing task status, priority, title, due date, associations, and timestamps. Users SHALL be able to switch between views, search tasks, filter by status, priority, project, worktree, and archived selection, sort or paginate the list using API-supported parameters, and see clear empty states for genuinely empty filtered or unfiltered results.

#### Scenario: Kanban renders status columns
- **WHEN** active tasks exist across statuses
- **THEN** each active task appears in the column matching its stored status and archived tasks are omitted unless the archived filter is selected

#### Scenario: List view supports search, filters, sorting, and pagination
- **WHEN** a user enters search text or selects filters, sort, or next/previous pagination in list view
- **THEN** the client requests the matching API query, renders the returned page and total, and does not fabricate results locally

#### Scenario: Genuine empty result is distinguished from errors
- **WHEN** a valid request succeeds with zero tasks or zero matches for the selected filters
- **THEN** the page shows an appropriate empty state and offers clearing the filters where applicable

### Requirement: Quick creation and task details editing
The page SHALL provide quick task creation (title plus optional initial status/priority/associations) and a details view to edit mutable fields and associations, archive, restore, and manage status. Details SHALL show identifiers, status, priority, due date, timestamps, revision, associations, and read-only context; archived tasks SHALL be discoverable via archived filters and remain restorable with edit/transition disabled until restored.

#### Scenario: Quick create adds a task to the board
- **WHEN** a user submits a valid title through quick creation
- **THEN** the client sends a create request and, on success, displays the returned task in the correct status column/list with no optimistic fabricated row on failure

#### Scenario: Edit and archive/restore use current revision
- **WHEN** a user edits, transitions, archives, or restores a task from the details view
- **THEN** the client sends the task's current revision and updates the displayed task only from the successful server response

#### Scenario: Archived tasks remain restorable
- **WHEN** the user selects archived tasks in the filtered views and opens an archived task
- **THEN** the details view shows its archived timestamp and prior status with a restore action and disables edit/transition controls until restored

### Requirement: Accessible status management and interaction
Status changes and task actions SHALL be keyboard and screen-reader operable, not drag-only. Controls SHALL have accessible names, status/priority/archived state SHALL be conveyed by text or accessible labels rather than color alone, focus SHALL move predictably for details/dialogs, and actions SHALL name their effect. Any drag-and-drop MUST retain an equivalent explicit status control.

#### Scenario: Keyboard user moves a task status
- **WHEN** a keyboard-only user opens a task and changes status using the explicit status control
- **THEN** the status transition request is sent and focus remains in a predictable location with the new state announced or visible

#### Scenario: Controls are labeled and not color-only
- **WHEN** a screen reader inspects task cards, columns, filters, and details
- **THEN** task status, priority, archived state, and actions expose textual accessible names and the board does not rely on color alone

### Requirement: Conflict and retry handling for mutations
When a task mutation returns a revision or state conflict, the client MUST NOT silently retry, overwrite, or discard the conflicting change. It SHALL show a clear conflict notice with the server's current task state, refresh or offer refresh of the task, and let the user retry after reviewing the latest revision. Validation, forbidden-origin, unavailable-storage, and network errors SHALL be shown without partially applying form changes to the visible task state.

#### Scenario: Stale edit shows conflict instead of overwriting
- **WHEN** an edit or status change fails with HTTP 409 because another client updated the task
- **THEN** the UI displays the conflict, presents or refreshes the current server state, and does not apply the rejected edit locally

#### Scenario: Failed mutation does not fabricate success
- **WHEN** a create, edit, transition, archive, or restore request fails validation or network/storage availability
- **THEN** the page retains the last server-confirmed task state and shows an actionable error message

### Requirement: Read-only development context presentation
Task details SHALL show associated project/worktree metadata, related agent status, linked OpenSpec progress, and project/worktree-level locally observed AI usage as read-only context from existing stores/APIs. It SHALL preserve source freshness, staleness, disabled, unavailable, disconnected, truncated, and provenance semantics, link by canonical paths without guessing, and MUST NOT expose execution, agent-control, OpenSpec, or repository mutation actions or claim task-level token attribution.

#### Scenario: Associated project and worktree context is shown
- **WHEN** a task references a currently resolved project or linked worktree
- **THEN** the details view shows the canonical project/worktree association, branch or detached-HEAD state when available, and stale/missing/unavailable markers when resolution is not current

#### Scenario: Agent and OpenSpec context is read-only
- **WHEN** related agents or a linked OpenSpec change are available
- **THEN** the page displays their existing states and progress as contextual information without assign, message, execute, toggle, archive, or any other mutation action

#### Scenario: AI usage context is not task-attributed
- **WHEN** local AI usage data is available for the task's associated project or worktree
- **THEN** the page labels it as project/worktree-level locally observed context with existing scope/coverage labels and does not allocate or claim a task-specific token count

#### Scenario: Degraded context is truthful
- **WHEN** contextual snapshots are stale, disconnected, disabled, unavailable, or truncated
- **THEN** the corresponding context section shows the existing degraded state and provenance rather than zeros or fresh claims

### Requirement: Existing design system and UI regression coverage
The Tasks page SHALL use existing SvelteKit/Svelte 5, strict TypeScript, Tailwind, shadcn-svelte, and Lucide conventions and SHALL NOT add login, profile, owner/assignee, role, or multi-user controls. Automated frontend tests SHALL cover parsing, query building, state/label helpers, placeholder removal, Kanban/list and accessible status controls, conflict/error logic, disabled/configuration states, context labeling, and absence of forbidden execution/OpenSpec/Git/Docker and identity controls.

#### Scenario: Shared UI conventions are followed
- **WHEN** the Tasks page is inspected or built
- **THEN** it uses the existing design-system components and passes project formatting, lint, type-check, and build gates with no placeholder import left behind

#### Scenario: Frontend regression tests cover task behaviors
- **WHEN** the frontend test suite runs
- **THEN** it verifies task parsing, filtering/query construction, accessible control labels, conflict and degraded states, disabled/configuration origin states, real-data rendering expectations, absence of implicit identity/multi-user controls, and absence of forbidden mutation controls using deterministic fixtures

### Requirement: Global toast notification system
The dashboard SHALL mount one reusable global toast notification system in the root layout using the existing design system, supporting success, error, warning, and info notifications with visible titles/messages, accessible live-region semantics, dismiss controls, a bounded visible queue, and automatic dismissal. Notifications SHALL be reserved for explicit user-triggered operations and outcomes; background polling and ordinary read/refresh requests MUST NOT emit repeated notifications.

#### Scenario: Root layout exposes accessible notification kinds
- **WHEN** the application shell renders
- **THEN** one global notification region is mounted with live-region/status-or-alert semantics, supports success/error/warning/info notifications with text labels and icons, and provides an accessible dismiss control for each notification

#### Scenario: Background polling does not create toast spam
- **WHEN** existing context stores or task background/read refreshes poll or fail repeatedly
- **THEN** no toast notifications are emitted for those polling/read failures and the last inline degraded state remains truthful

#### Scenario: Queue bounds and dismissal
- **WHEN** notifications exceed the configured visible bound or a user dismisses one or a notification's duration elapses
- **THEN** the oldest/excess or dismissed notification is removed cleanly without leaving timers that re-add or duplicate notifications

### Requirement: Task mutation feedback and conflict draft preservation
Task create, update, status transition, archive, restore, and revision/state conflict operations SHALL emit at most one appropriate toast per explicit operation outcome while preserving existing inline error and conflict state. Revision conflicts MUST preserve unsaved edit field values without automatic reload or overwrite and SHALL provide explicit choices to reuse the latest revision while keeping edits or to discard edits and reload after confirmation.

#### Scenario: Successful task mutations notify once
- **WHEN** a user successfully creates, updates, transitions, archives, or restores a task
- **THEN** exactly one appropriate success/info toast is added for that explicit operation and the task UI updates only from the server response

#### Scenario: Failed mutations preserve inline state
- **WHEN** a task creation, edit, transition, archive, or restore request fails validation, network, or storage checks
- **THEN** one error toast is emitted for that explicit operation while the inline error remains visible and no optimistic task update is fabricated

#### Scenario: Revision conflict keeps unsaved edits
- **WHEN** a task edit conflicts with a newer revision
- **THEN** one warning toast and inline conflict are shown, the form's unsaved draft field values remain intact without automatic task replacement, and the user can explicitly reuse the latest revision while keeping edits or choose discard-edits-and-reload

### Requirement: Accessible confirmation dialogs
Consequential task actions and destructive conflict-resolution choices SHALL use reusable accessible confirmation dialogs with modal semantics, labelled title and description, confirm and cancel actions, keyboard/Escape cancellation, predictable focus, and explicit destructive styling where applicable. Archiving a task and discarding unsaved edits to reload SHALL require confirmation before changing state.

#### Scenario: Archive requires confirmation
- **WHEN** a user chooses to archive an active task
- **THEN** an accessible confirmation dialog opens with labelled title/description and cancel/confirm actions; cancel leaves the task unchanged and confirm performs the archive action

#### Scenario: Discard conflict edits requires confirmation
- **WHEN** a user chooses to discard unsaved edits and reload the latest task state
- **THEN** an accessible confirmation dialog opens before the draft fields are replaced, cancel preserves the draft, and confirm reloads the current server task state

#### Scenario: Keyboard and screen-reader dialog behavior
- **WHEN** a confirmation dialog is open
- **THEN** it exposes modal dialog semantics with `aria-labelledby`/`aria-describedby`, clearly named cancel/confirm buttons, Escape cancellation, and predictable focus behavior

# workspace-operations-ui Specification

## Purpose

Defines the read-only Dashboard experience for the manual operator CLI MVP: static safe operator guidance, no executable/browser-to-host controls, preserved lifecycle/metadata presentation, accessibility/themes, and regression coverage.

## Requirements

### Requirement: Static manual operator guidance on Projects and Worktrees
The Dashboard SHALL render static guidance on Projects/Worktrees as a compact collapsed-by-default native disclosure after primary discovery/worktree tables. The summary SHALL show a short manual CLI description; expanded content SHALL show full preview/confirmed create commands with explicit release binary path, non-root owner requirement, safety/recovery notes, and deferred executor notice. It MUST remain execution-free.

#### Scenario: Operator sees compact collapsed guidance prioritizing data tables
- **WHEN** Projects or Worktrees renders with tabular/project content
- **THEN** primary discovery/worktree tables appear first, guidance is a native `<details>` disclosure collapsed by default, the summary shows a short manual CLI description, and full preview/create commands appear only inside the expandable guide

#### Scenario: Expanded guidance shows commands and safety boundary
- **WHEN** the operator expands the disclosure
- **THEN** it shows explicit release-binary preview/create command guidance, requirement to run as non-root workspace owner, no PATH assumption or service/account/ACL/chown/wildcard/global config, no automatic launch, no retry/delete recovery, read-only cleanup, and deferred dedicated executor notice

#### Scenario: Guidance is clearly not automatic Dashboard operation
- **WHEN** a user reads the guidance
- **THEN** it explicitly states the Dashboard/API do not execute workspace creation, arbitrary shell, or browser-to-host actions and no executable endpoint or automatic fallback exists

#### Scenario: Disclosure preserves accessibility, responsiveness, and themes
- **WHEN** the disclosure is used with keyboard/screen readers or viewed on desktop/mobile in light/dark themes
- **THEN** native summary/details semantics provide accessible expansion, code blocks scroll without overflow, existing theme tokens/components are used, and text labels do not rely on color alone

### Requirement: No executable or destructive Dashboard operation controls
The Dashboard SHALL remain read-only for workspace operations: no Create Workspace execution dialog, cleanup preview/execution dialog, operation history client, arbitrary command form/input, buttons/onclick/fetch for execution, browser-to-host invocation, force/branch-delete/agent/Workmux/tmux/container controls, authentication/identity controls, or misleading enabled states. Existing read-only refresh/navigation controls remain.

#### Scenario: Component and page audit finds no execution controls
- **WHEN** Projects, Worktrees, and guidance source are inspected or rendered
- **THEN** there are no executable operation endpoints, forms, execution buttons/handlers, old operation dialogs/history store, destructive controls, or misleading enabled status

#### Scenario: Existing lifecycle filters/navigation stay read-only
- **WHEN** a user interacts with Worktrees/Projects
- **THEN** only existing read-only refresh/navigation/filter/detail interactions are available and cleanup execution remains unavailable/deferred

### Requirement: Preserve read-only lifecycle and metadata presentation
Existing read-only project/worktree discovery, lifecycle summary/filters/table/details, cleanup readiness and blockers, task/agent links, provenance/freshness/stale/partial/disabled states, and dark/light responsive design system SHALL remain intact alongside manual guidance.

#### Scenario: Lifecycle and metadata still render truthfully
- **WHEN** fixture collector/publisher data is available or stale/unavailable/degraded
- **THEN** existing provenance/freshness/lifecycle/cleanup-ready states render truthfully without fabricating execution capability or success

#### Scenario: Guidance fits existing design system accessibly
- **WHEN** guidance renders on desktop/mobile in light/dark themes
- **THEN** it reuses existing Card/Badge/Lucide/Tailwind tokens, avoids horizontal overflow via scrollable code blocks, has readable textual labels (not color-only), and preserves keyboard/screen-reader access

### Requirement: UI and architecture audit regression tests
Frontend tests SHALL assert static manual guidance content/presence on Projects/Worktrees, absence of executable controls/handlers/old operation client/routes, preserved lifecycle/metadata behavior, and theme/accessibility conventions using source-fixture assertions only.

#### Scenario: UI fixture audit verifies safety presentation
- **WHEN** frontend tests run
- **THEN** they assert collapsed-by-default disclosure/summary/full-command placement, guidance after primary discovery/tables, release-path invocation/PATH non-assumption, non-automatic/deferred notices, no executable controls or APIs, and preserved lifecycle tests pass without real backend/host mutation

#### Scenario: Tests require no real services or repositories
- **WHEN** UI tests run
- **THEN** they use static source fixtures/mocked state only and never contact real executor/API/repositories

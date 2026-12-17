# Spec Delta

## Purpose

Defines the initial operator-facing dashboard: a static single-page shell with responsive navigation, theme support, real backend connectivity feedback, and honest labeling of placeholder content.

## ADDED Requirements

### Requirement: Static SPA output
The frontend SHALL build to static SPA assets that can be served by a static file server without a Node.js runtime, including client-side routing fallback to the application entry point.

#### Scenario: Production build produces static SPA
- **WHEN** the production frontend build completes
- **THEN** the output directory contains static HTML, JavaScript, and CSS assets and no server-side rendering runtime is required

### Requirement: Responsive dashboard shell
The dashboard SHALL provide a responsive application shell with sidebar navigation for Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, and Settings. Navigation SHALL remain usable on desktop and mobile viewports.

#### Scenario: All navigation sections are present
- **WHEN** the dashboard renders
- **THEN** the sidebar lists Overview, Projects, Tasks, Agents, Worktrees, OpenSpec, Containers, Server, AI Usage, and Settings

#### Scenario: Mobile navigation remains usable
- **WHEN** the viewport is narrow
- **THEN** the shell adapts so navigation can still be opened and used without horizontal overflow

### Requirement: Theme support
The dashboard SHALL support dark, light, and system theme modes, allowing the operator to switch modes and applying the system preference when system mode is selected.

#### Scenario: Operator switches theme
- **WHEN** the operator selects dark, light, or system mode
- **THEN** the interface updates immediately to the corresponding appearance and retains the choice across reloads

#### Scenario: System theme follows OS preference
- **WHEN** system mode is active and the operating system color scheme changes
- **THEN** the dashboard appearance follows the updated preference

### Requirement: Real backend connection status
The dashboard SHALL determine backend connection status by calling the real backend health endpoint and SHALL display connected, checking, or unavailable states based on the result. It SHALL NOT display a connected state when the health request fails.

#### Scenario: Backend reachable
- **WHEN** the dashboard loads and the health endpoint returns HTTP 200 with status `"ok"`
- **THEN** the dashboard displays a connected backend status

#### Scenario: Backend unreachable
- **WHEN** the health endpoint is unreachable or returns an error status
- **THEN** the dashboard displays an unavailable backend status

### Requirement: Demo data labeling
Any mock or placeholder data shown in the dashboard SHALL be clearly and visibly marked as demo data and SHALL NOT be presented as live server or project state.

#### Scenario: Placeholder metrics are displayed
- **WHEN** the dashboard shows placeholder metrics or lists before real data sources exist
- **THEN** those elements carry a visible demo-data label

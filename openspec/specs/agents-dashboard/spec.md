# agents-dashboard Specification

## Purpose

Defines the Agents dashboard page backed by real `GET /api/agents` data, including truthful loading, empty, unavailable, disconnected, stale, unsupported, unknown, and genuinely idle states with project and worktree association.

## Requirements

### Requirement: Agents page uses real API data
The Agents page SHALL fetch `GET /api/agents` from the backend using `PUBLIC_API_BASE_URL` when configured or same-origin requests otherwise, and MUST NOT display mock agents, placeholder metrics, or demo-data badges. The page SHALL expose a loading state while the initial request is pending and a retry action when the API request fails.

#### Scenario: Agents are loaded from the API
- **WHEN** the Agents page opens while the API returns an agent snapshot
- **THEN** the page renders the returned agents and does not show demo data badges or placeholder agent names

#### Scenario: API request fails
- **WHEN** the `/api/agents` request fails or times out
- **THEN** the page shows an unavailable state with an error and retry action rather than placeholder or stale-looking demo content

#### Scenario: Initial load is pending
- **WHEN** the Agents page has started its first request and no response has arrived
- **THEN** the page shows a visible loading indicator and does not claim there are no agents

### Requirement: Empty and unavailable states
The Agents page SHALL distinguish an available snapshot with no agents from an unavailable collector or unavailable snapshot. It SHALL explain when the Pi status bridge is disabled or unavailable rather than presenting an empty list as proof that no agents exist.

#### Scenario: Monitoring active with no agents
- **WHEN** the API returns a fresh snapshot with an active bridge, no agents, and no truncation
- **THEN** the page shows an empty agent state

#### Scenario: No snapshot or disabled bridge
- **WHEN** the API returns `freshness: unavailable` with no snapshot, or reports the bridge integration as disabled or unavailable
- **THEN** the page explains that agent monitoring is not currently reporting and does not claim there are zero running agents

### Requirement: Disconnected, stale, unsupported, and idle distinctions
The Agents page SHALL visibly distinguish collector disconnect, stale snapshot freshness, unsupported integration status, stale agents, unknown agent states, and genuinely idle agents with fresh heartbeats. Unsupported or unknown integrations and records MUST NOT be presented as live or idle workers.

#### Scenario: Collector disconnected with cached data
- **WHEN** the API reports collector connectivity false with a cached agent snapshot
- **THEN** the page shows the cached agents with a disconnected indicator and does not present them as freshly connected

#### Scenario: Stale snapshot or agent
- **WHEN** the API reports snapshot freshness `stale` or an agent state `stale` due to expired heartbeat
- **THEN** the page shows a stale indicator with the relevant snapshot age or heartbeat age

#### Scenario: Unsupported integration or unknown state
- **WHEN** the snapshot reports Workmux native status as `unsupported` or an agent state as `unknown`
- **THEN** the page labels the integration/agent as unsupported or unknown rather than working, idle, or completed

#### Scenario: Genuinely idle agent
- **WHEN** the page receives a fresh snapshot containing an agent in state `idle` with a fresh heartbeat
- **THEN** the page shows that agent as idle without a stale, disconnected, unsupported, or unknown label

### Requirement: Agent metadata and workspace association display
The Agents page SHALL display each agent's type, session identifier, state, status timestamp, heartbeat timestamp or age, workspace path, and associated project name, project path, linked worktree path when applicable, and branch or detached-HEAD state. Multiple agents across multiple projects and worktrees SHALL be displayable, and unmatched agents SHALL be visibly marked as unassociated.

#### Scenario: Agent association rendered
- **WHEN** an agent record includes a matched project or linked worktree and branch
- **THEN** the page shows the project, branch, and worktree path alongside the agent metadata

#### Scenario: Unmatched agent rendered truthfully
- **WHEN** an agent record has a workspace path that did not match discovered projects
- **THEN** the page shows the workspace path and marks the agent as unassociated without implying a project or branch

### Requirement: Provenance and truncation display
The Agents page SHALL display the snapshot's host-or-container provenance and collection timestamp, and SHALL show a truncation notice when the snapshot reports `truncated: true`. Container-collected agent data MUST NOT be presented as actual host data.

#### Scenario: Container provenance shown clearly
- **WHEN** the agent snapshot reports `environment: "container"`
- **THEN** the page displays a container provenance label and does not label the data as host data

#### Scenario: Truncated snapshot displayed
- **WHEN** the API returns an agent snapshot with `truncated: true`
- **THEN** the page displays a notice that agent results were truncated by collector bounds

### Requirement: Read-only presentation only
The Agents page SHALL be read-only and MUST NOT offer agent assignment, prompt sending, termination, control actions, or mutation requests in this change.

#### Scenario: No control actions are exposed
- **WHEN** a developer views the Agents page
- **THEN** no buttons or actions are provided to assign, message, stop, or otherwise control an agent

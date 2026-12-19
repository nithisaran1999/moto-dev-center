# containers-dashboard Specification

## Purpose

Replaces the Containers placeholder with a read-only, API-backed Docker dashboard that accurately presents inventory, health, resource usage, availability, and freshness.

## Requirements

### Requirement: Containers page uses real API data
The Containers page SHALL fetch `GET /api/containers` through the configured public API base URL or same origin and MUST NOT display placeholder container names, counts, or demo metrics. It SHALL provide periodic refresh and explicit retry behavior.

#### Scenario: Container inventory loads
- **WHEN** the page opens and the API returns a Docker snapshot
- **THEN** the page renders the returned inventory with no demo badge or placeholder containers

#### Scenario: Container API request fails
- **WHEN** the request fails, times out, or returns invalid data
- **THEN** the page shows an actionable request error and does not substitute example inventory

### Requirement: Docker availability and empty states are distinct
The page SHALL distinguish loading, collector unavailable, Docker `disabled`, `unsupported`, `unavailable`, available-empty, and available-populated states. It SHALL show the Docker-level reason separately from collector connectivity errors.

#### Scenario: Docker is disabled
- **WHEN** a fresh snapshot reports Docker `disabled`
- **THEN** the page explains that native-host Docker monitoring is not enabled and does not claim no containers exist

#### Scenario: Docker is unavailable
- **WHEN** a fresh snapshot reports Docker `unavailable`
- **THEN** the page displays the sanitized Docker error while keeping collector connectivity and freshness indicators accurate

#### Scenario: Available Docker has no containers
- **WHEN** a fresh snapshot reports Docker `available` with an empty inventory
- **THEN** the page shows a genuine no-containers empty state

### Requirement: Container identity, state, and health
The page SHALL list running and stopped containers with name, image, normalized state, health, creation time, and uptime where available. Unknown or absent health and uptime SHALL be labeled rather than inferred from image or status text.

#### Scenario: Mixed inventory is rendered
- **WHEN** the snapshot contains running, exited, paused, healthy, unhealthy, starting, and no-health-check containers
- **THEN** the page shows visually distinct state and health labels for each returned record

#### Scenario: Stopped container has no uptime
- **WHEN** a non-running container has no valid running uptime
- **THEN** the page shows uptime as not applicable or unavailable rather than zero

### Requirement: Container usage and classification
The page SHALL display container-scoped CPU and memory usage bars with numeric values where available and mark individual metrics unavailable when absent. It SHALL badge DevContainers and configured shared services, including explicit PostgreSQL and Redis kinds.

#### Scenario: Container resource statistics are rendered
- **WHEN** a container has valid CPU and memory statistics
- **THEN** the page displays its usage as container-scoped and does not combine it with host resource bars

#### Scenario: Classified services are rendered
- **WHEN** records include a DevContainer, configured PostgreSQL service, and configured Redis service
- **THEN** the page displays the corresponding classification badges without exposing labels, environment, mounts, or secrets

### Requirement: Container freshness and degradation are visible
The page SHALL show collection timestamp, host-or-container provenance, freshness and snapshot age, disconnected state, latest collector error, and truncation where applicable. Cached data MUST NOT appear live when disconnected or stale.

#### Scenario: Cached inventory is stale
- **WHEN** the API returns a stale container snapshot
- **THEN** the page retains the inventory with a stale badge and age

#### Scenario: Inventory was truncated
- **WHEN** the snapshot reports `truncated`
- **THEN** the page displays a notice that not all containers are shown

### Requirement: Containers page is read-only and privacy-preserving
The page SHALL provide no start, stop, restart, exec, deletion, log, environment, mount, or secret-viewing controls. Refresh and retry SHALL be the only container-related actions.

#### Scenario: User reviews an unhealthy container
- **WHEN** an unhealthy container is displayed
- **THEN** the user can inspect its allowlisted status and metrics but receives no container mutation or sensitive-data action

### Requirement: Existing dashboard behavior is preserved
Adding the Containers dashboard SHALL preserve navigation, backend health indication, theming, and all existing Projects, Agents, OpenSpec, and Server behavior regardless of Docker availability.

#### Scenario: Docker integration is absent or failing
- **WHEN** Docker is disabled, unsupported, unavailable, or its collector request fails
- **THEN** users can continue using every other dashboard page with unchanged behavior

### Requirement: Dashboard displays container ports and counts
The Containers page SHALL display each container's bounded allowlisted port entries and explicit running and stopped container counts returned by the API. Ports SHALL show container port, protocol, and optional published host port without displaying host bind addresses, and counts SHALL be labeled as lower bounds when the inventory is truncated.

#### Scenario: Port mappings and counts are rendered
- **WHEN** the page receives a snapshot with port mappings and running and stopped containers
- **THEN** it shows the port numbers/protocols and published host ports, displays explicit running and stopped counts, and omits host bind addresses

#### Scenario: Truncated inventory counts are labeled
- **WHEN** the snapshot is marked truncated
- **THEN** the page retains the existing truncation notice and presents counts as collected lower bounds rather than complete totals

#### Scenario: Counts or ports are absent in legacy data
- **WHEN** an older response omits additive ports or counts
- **THEN** the page displays an explicit unavailable/not reported label rather than fabricating zero counts or example ports

### Requirement: Dashboard shows Docker bridge source and freshness
The Containers page SHALL show Docker metadata source, publication/freshness state and age separately from collector connectivity and API cache freshness when provided by the API. Fresh, stale, unavailable, daemon-unavailable, and partial states SHALL be visually distinct, and stale cached inventory MUST NOT appear live.

#### Scenario: Bridge snapshot is stale
- **WHEN** the API reports fresh collector connectivity but stale Docker bridge freshness with inventory
- **THEN** the page retains the inventory with a visible stale badge and snapshot age without presenting it as live Docker data

#### Scenario: Partial or daemon-unavailable bridge state is shown
- **WHEN** the bridge snapshot reports Docker daemon unavailable or partial container metric failures
- **THEN** the page shows the sanitized Docker-level reason and per-container unavailable metrics without converting them to zero values or a healthy empty inventory

#### Scenario: Existing dashboard behavior is preserved
- **WHEN** Docker bridge data is disabled, stale, partial, unavailable, or absent
- **THEN** navigation, health indication, theming, Projects, Agents, OpenSpec, Server, and workspace metadata/Pi states continue with unchanged read-only behavior

### Requirement: Container port and bridge visibility tests
Frontend tests and static checks SHALL verify strict reconstruction of additive ports, counts, and bridge freshness fields, rejection or discarding of unexpected sensitive fields and host bind addresses, truthful truncated/stale/partial/unavailable rendering, and the absence of container control actions.

#### Scenario: Frontend fixtures cover additive states
- **WHEN** the frontend container tests run
- **THEN** they verify ports, counts, bridge freshness, stale inventory labeling, sensitive-field exclusion, and read-only Refresh/Retry-only controls using fixture responses only

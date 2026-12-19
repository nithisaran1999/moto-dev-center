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

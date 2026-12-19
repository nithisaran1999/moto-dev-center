# Spec Delta

## ADDED Requirements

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

# server-dashboard Specification

## Purpose

Replaces the Server placeholder with a read-only, API-backed resource dashboard that communicates measurement scope, availability, and data freshness accurately.

## Requirements

### Requirement: Server page uses real system data
The Server page SHALL fetch `GET /api/system` through the configured public API base URL or same origin and MUST NOT display placeholder or demo resource values. It SHALL refresh periodically without replacing valid cached content with fabricated data during failures.

#### Scenario: System data loads successfully
- **WHEN** the Server page opens and the API returns a system snapshot
- **THEN** the page renders that snapshot with no demo badge, placeholder metrics, or example host data

#### Scenario: API request fails
- **WHEN** the system API request fails, times out, or returns an invalid shape
- **THEN** the page reports the request failure and provides retry while retaining only clearly labeled cached data, if any

### Requirement: Server loading and unavailable states
The page SHALL distinguish initial loading, an available empty resource result, and unavailable system data. It MUST NOT interpret loading or missing data as zero utilization.

#### Scenario: Initial system request is pending
- **WHEN** no system response has arrived yet
- **THEN** the page displays a loading state rather than empty or zero-valued resource charts

#### Scenario: No snapshot is available
- **WHEN** the API reports freshness `unavailable` with a null snapshot
- **THEN** the page displays an unavailable explanation, collector error when present, and a retry action

### Requirement: Host identity and resource visualization
The page SHALL display hostname, OS, uptime, CPU model and logical cores, load averages, CPU utilization, memory and swap values, and each configured disk mount. Utilization bars SHALL use returned percentages and accompany readable numeric values and units.

#### Scenario: Resource snapshot is rendered
- **WHEN** CPU, memory, swap, and disk values are available
- **THEN** the page shows their usage bars and byte or percentage values without deriving host usage from container statistics

#### Scenario: Swap is not configured
- **WHEN** the snapshot reports zero total swap and not-applicable swap utilization
- **THEN** the page shows no swap configured rather than a misleading full, empty, or broken usage bar

### Requirement: Unsupported and partial metrics are explicit
The page SHALL label unsupported, unavailable, and not-applicable metrics distinctly and show safe reasons where supplied. Missing numeric values SHALL NOT render as zero or cause unrelated valid metrics to disappear.

#### Scenario: Temperature is unsupported
- **WHEN** the snapshot reports CPU temperature `unsupported`
- **THEN** the page shows that temperature is unsupported on this system and no zero-degree value

#### Scenario: One disk is unavailable
- **WHEN** one mount has no capacity data while other mounts and CPU metrics are valid
- **THEN** the page identifies only that mount as unavailable and continues rendering the valid metrics

### Requirement: System freshness and sampling are visible
The page SHALL display collection and sample timing, snapshot freshness and age, disconnected state, and truncation where applicable. Cached stale data SHALL remain visibly stale rather than appearing live.

#### Scenario: Collector disconnects with cached resources
- **WHEN** the API returns a cached snapshot with collector connected false
- **THEN** the page displays a disconnected warning and latest error alongside the cached resources

#### Scenario: Snapshot becomes stale
- **WHEN** the API reports freshness `stale`
- **THEN** the page displays a stale indicator and snapshot age without hiding the last valid metrics

### Requirement: System provenance and scope are visible
The page SHALL prominently distinguish native host measurements from container-scoped development data and MUST NOT describe container readings as actual host resources.

#### Scenario: Container-provenance snapshot is displayed
- **WHEN** the snapshot environment is `container`
- **THEN** the page labels the metrics as container-scoped development data

#### Scenario: Host-provenance snapshot is displayed
- **WHEN** the snapshot environment is `host`
- **THEN** the page labels the metrics as native host data and shows its collection timestamp

### Requirement: Existing dashboard behavior is preserved
Adding the Server dashboard SHALL preserve navigation, backend health indication, theming, and all existing Projects, Agents, OpenSpec, and Containers behavior. The page SHALL remain read-only and require no Docker socket or host filesystem access in the browser.

#### Scenario: Other dashboard pages remain usable
- **WHEN** system data is loading, stale, unsupported, or unavailable
- **THEN** users can still navigate to and use every pre-existing dashboard page without altered data or controls

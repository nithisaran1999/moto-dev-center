# Proposal

## Why

The Server and Containers pages currently show placeholder data, while the collector exposes only basic host identity and cannot provide the resource or Docker visibility needed to operate the development environment. Extending the existing read-only collector provides useful infrastructure visibility without giving the API or DevContainer direct host or Docker access.

## What Changes

- Add read-only Linux system collection for CPU model, logical cores, sampled utilization and load averages; memory, available memory and swap; configured mount-point capacity; hostname, OS and uptime; and supported CPU temperature sensors.
- Represent unsupported, unavailable and partially sampled metrics explicitly, with accurate collection/sample timestamps and no zero-valued substitutes for missing data.
- Add opt-in Docker inventory to the native host collector, covering running and stopped containers, identity, image, lifecycle state, health, uptime, and CPU/memory statistics when available.
- Classify DevContainers from standard metadata and configured shared services by exact configuration, including explicit PostgreSQL and Redis service kinds.
- Extend shared contracts and protocol v1 additively with `get_system` and `get_containers`; preserve `get_snapshot` and all existing protocol and HTTP behavior.
- Add `GET /api/system` and `GET /api/containers`, each using the established independent cache, connectivity, last-error, snapshot-age and freshness model.
- Replace the Server and Containers placeholders with API-backed, read-only dashboards showing resource bars, metric availability, container state/health, Docker status, provenance, collection time, staleness and disconnection.
- Add deterministic host-source fixtures and a mock Docker API Unix socket for tests; no real Docker daemon or host infrastructure is required by automated tests.
- Document native-host enablement, configuration, fixture-based development, and the elevated privilege inherent in Docker socket access. The API and DevContainer receive no Docker socket mount, and no container control, logs, environment, secrets, mounts, arbitrary shell execution, or deployment capability is added.

## Capabilities

### New Capabilities

- `system-monitoring`: Read-only host resource sampling, configured disk mounts, metric availability and timestamps, and the additive collector system-snapshot operation.
- `docker-inventory`: Opt-in native-host Docker discovery and statistics, DevContainer/shared-service classification, bounded read-only Docker API access, and degraded-state reporting.
- `system-api`: The cached, freshness-aware `GET /api/system` endpoint and its isolated collector refresh behavior.
- `containers-api`: The cached, freshness-aware `GET /api/containers` endpoint and its distinction between collector connectivity and Docker availability.
- `server-dashboard`: The real API-backed Server page, including resource visualization and explicit unsupported/unavailable/stale states.
- `containers-dashboard`: The real API-backed Containers page, including Docker status, inventory, health, usage, provenance and freshness presentation.

### Modified Capabilities

- `host-collector`: Extend shared protocol models and the fixed-read safety boundary to include system sources and a narrowly allowlisted, explicitly enabled native-host Docker integration while retaining all unrelated prohibitions and compatibility guarantees.
- `development-tooling-workflow`: Document and verify the new collector configuration and testing workflow without changing existing quality gates or automating host/Docker setup.

## Impact

- **Shared contracts:** `crates/core` gains system, Docker, API response and protocol payload models; protocol v1 remains additive and bounded.
- **Collector:** `crates/collector` gains system-source parsers/samplers and a bounded Docker API Unix-socket client, configuration, response trimming, logging and fixture-driven tests. Any new dependencies remain collector-side and support read-only local collection.
- **API:** `crates/api` gains two clients/cache refresh domains and routes; existing health, collector status, Projects, Agents and OpenSpec routes and caches remain operational and unchanged in contract.
- **Frontend:** `web/` gains typed polling stores and real Server/Containers views while retaining navigation, health indication, theming and all existing pages.
- **Documentation and workflow:** `README.md`, `AGENTS.md`, `docs/architecture.md` and relevant Just/test wiring describe opt-in host operation, security limits and mock-based verification.
- **Operations:** Native host Docker access is a manual prerequisite and is disabled by default. No host mounts, packages, service configuration, infrastructure changes, commits, deployment or container mutations are automated.

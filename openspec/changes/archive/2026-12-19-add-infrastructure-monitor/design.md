# Design

## Context

See `proposal.md` for motivation. The collector currently performs synchronous fixed-file host reads and serves newline-delimited protocol v1 over a user-only Unix socket. The API has one client and independent host, project, agent, and OpenSpec caches using the same receive-time freshness policy. The Server and Containers routes are placeholders. Existing protocol responses are limited to 65,536 bytes, collector connections have a 2-second I/O deadline, and API requests default to a 1-second timeout.

The new Docker capability is a deliberate exception to the existing prohibition on collector Docker access. It must not weaken the API/container boundary: only a native host collector may open `/var/run/docker.sock`, and only after explicit opt-in. Development tests run with injected fixture paths rather than production environment overrides.

## Goals / Non-Goals

**Goals:**

- Keep existing wire contracts and API routes compatible while adding two independent monitoring domains.
- Make sampling math, timestamps, partial availability, and provenance deterministic and testable.
- Bound every Docker operation by operation allowlists, deadlines, concurrency, response size, inventory size, and protocol size.
- Reduce rich Docker responses immediately to shared allowlisted contracts and keep sensitive values out of responses and logs.
- Reuse established API and frontend degradation patterns rather than introducing a second freshness or transport model.

**Non-Goals:**

- Historical metrics, durable storage, alerting, per-core charts, process inspection, network statistics, or host service management.
- Docker auto-discovery over TCP, arbitrary Docker socket configuration, API/DevContainer socket mounts, or production enablement by repository automation.
- Generic HTTP proxying, container controls, logs, environment inspection, mount browsing, secret access, or arbitrary Docker labels in output.
- Host setup, service-manager configuration, deployment, or changes to the collector socket's current `0600` policy.

## Decisions

### 1. Add separate system and container snapshots without changing `get_snapshot`

Add `SystemSnapshot`, `ContainerSnapshot`, their metric/inventory records, and `SystemStatusResponse` / `ContainersStatusResponse` to `crates/core`. `SystemSnapshot` flattens the existing `HostSnapshot` identity fields and adds sample start/completion timestamps, CPU, memory, swap, temperature, mounts, and `truncated`. `ContainerSnapshot` contains collection timestamp, provenance, a Docker availability object, containers, and `truncated`.

Extend `ProtocolMethod` with `get_system` and `get_containers`, and `ProtocolResult::Ok` with optional, skip-when-none `system` and `containers` fields. Missing optional fields deserialize as `None`, preserving older response JSON. Existing constructors continue emitting their old shapes; only the new constructors emit the new payload names. `HostSnapshot`, `CollectorStatusResponse`, and `GET /api/collector/status` remain unchanged.

**Rationale:** Separate snapshots avoid weakening old deserializers with newly required host fields and allow Docker failures to have Docker-level semantics rather than failing basic host collection.

**Alternatives considered:** Adding resource fields directly to `HostSnapshot` would couple optional resource failures to a stable legacy contract. Returning one combined infrastructure snapshot would make Docker availability and large inventories affect system refresh size and failure behavior. A protocol v2 is unnecessary because these changes are additive.

### 2. Use explicit metric availability instead of sentinel numbers

Use a shared generic metric representation with `value`, `status`, and optional sanitized `reason`; statuses are `available`, `unavailable`, `unsupported`, and `not_applicable`. Numeric values are finite JSON numbers only when available. Group related counters where their availability is shared, but keep CPU utilization, temperature, each mount, and each container's statistics independently fallible. Swap utilization uses `not_applicable` when total swap is zero.

System sample timestamps cover the complete resource sampling operation. The flattened host collection timestamp is taken after sampling, while uptime is read at that final collection point. Docker statistics retain the daemon's sample timestamp where valid; API snapshot age continues to use API receive time and is not conflated with either measurement time.

**Rationale:** Null plus a typed state prevents unsupported sensors, zero swap, and failed samples from appearing as real zero values. Separate measurement and cache times make stale diagnosis possible without misrepresenting when counters were read.

**Alternatives considered:** Nullable numbers alone cannot distinguish unsupported from temporarily unavailable. Zero, negative numbers, NaN, and infinity are invalid or misleading sentinel choices.

### 3. Read fixed Linux sources and calculate utilization from deltas

System collection uses only:

- `/proc/stat` for aggregate CPU counters;
- `/proc/cpuinfo` for model name and logical CPU records;
- `/proc/loadavg` for 1/5/15-minute load;
- `/proc/meminfo` for memory and swap counters;
- `statvfs` on each configured absolute mount path;
- bounded, non-recursive reads below `/sys/class/thermal` for recognized CPU sensor types;
- existing hostname, OS release, uptime, and provenance sources.

Take two aggregate `/proc/stat` reads approximately 100 ms apart using Tokio time rather than blocking a runtime thread. Compute `100 * busy_delta / total_delta`, where busy includes user, nice, system, IRQ, softirq, and steal and total includes all standard fields including idle and iowait. Reject counter regression, a non-positive total delta, non-finite results, or malformed counters; clamp only tiny floating-point boundary error into 0–100. Record the actual start/end timestamps, not a nominal interval.

Memory used is `MemTotal - MemAvailable`; swap used is `SwapTotal - SwapFree`. Guard subtraction against inconsistent fixtures. Disk used is `total - available`, with byte counts derived from `statvfs` block/fragment values and overflow checked. Mount results preserve deduplicated configuration order. CPU temperature uses recognized types such as `x86_pkg_temp`, `k10temp`, `coretemp`, and `cpu_thermal`, sorted deterministically, converts millidegrees Celsius, and rejects implausible or non-finite readings.

Use small collector-side dependencies for `statvfs` and async local HTTP rather than a broad system-information crate whose sources and sampling behavior are harder to fixture. Refactor request dispatch so the socket handler can await CPU and Docker operations inside its existing connection deadline; parsing and legacy compatibility tests remain deterministic.

**Rationale:** Fixed sources honor the collector's read-only boundary, delta sampling measures actual utilization, and injectable path/source abstractions make arithmetic and failures reproducible.

**Alternatives considered:** Load average is not a CPU percentage. One-shot counters cannot provide utilization without a prior persisted sample, which would complicate independent refreshes and restarts. External commands such as `top`, `free`, `df`, or `sensors` are prohibited.

### 4. Keep infrastructure configuration narrow and validated

Add these collector environment variables:

| Variable | Default | Behavior |
| --- | --- | --- |
| `MOTO_SYSTEM_MOUNTS` | `/` | Colon-separated absolute mount paths; blank disables disk entries; duplicates are removed while preserving first occurrence |
| `MOTO_SYSTEM_SAMPLE_INTERVAL_MS` | `100` | Positive CPU sample interval, bounded so collection fits the existing request deadline |
| `MOTO_DOCKER_ENABLED` | `false` | Strict boolean opt-in; true is effective only for host provenance |
| `MOTO_DOCKER_SHARED_SERVICES` | unset | Comma-separated exact `container-name=postgresql`, `redis`, or `other` mappings |
| `MOTO_DOCKER_TIMEOUT_MS` | `750` | Positive total Docker collection budget, clamped to the remaining collector connection deadline |

Docker's production socket path remains fixed at `/var/run/docker.sock`; there is no environment variable for arbitrary sockets. Container count (100), concurrent Docker requests (4), and individual Docker response bodies (1 MiB) use conservative constants, with protocol trimming as a second bound. Shared-service names use Docker's valid name character set, must be unique, and are compared after removing the list API's single leading slash. Invalid configuration fails collector startup clearly; blank shared-service configuration disables only classification.

**Rationale:** A small configuration surface prevents the feature from becoming a generic local socket client and keeps the default request below the API's 1-second timeout.

**Alternatives considered:** Image-name heuristics misclassify forks and custom names, so PostgreSQL/Redis identification is exact and configured. A configurable production socket path or TCP endpoint would expand the privileged access boundary without a current requirement.

### 5. Implement a version-pinned, allowlisted Docker GET client

The native Docker client uses HTTP/1.1 over Tokio `UnixStream` with a small Hyper/local-socket stack and bounded body collection. Only these Docker API v1.41 requests can be constructed:

1. `GET /v1.41/_ping` for availability;
2. `GET /v1.41/containers/json?all=1` for running and stopped inventory;
3. `GET /v1.41/containers/{id}/json` for `State.StartedAt` and health status;
4. `GET /v1.41/containers/{id}/stats?stream=false&one-shot=true` for optional one-shot usage of running containers.

Container IDs must match the expected hexadecimal Docker ID form before insertion into a path. No caller-provided method, path, query, headers, or body is accepted. Requests require successful HTTP status, bounded JSON bodies, and deadlines derived from the total budget. Inspect and stats run with at most four concurrent operations; stopped containers do not receive stats requests.

List responses supply ID, normalized name, image, created time, state, and only the presence of recognized DevContainer labels (`devcontainer.local_folder` or `devcontainer.config_file`). Inspect responses are deserialized only for allowlisted state fields; unknown fields are ignored and never logged or stored in snapshot contracts. Uptime is derived from valid `StartedAt` only for applicable active states and rejected when timestamps are invalid or materially in the future.

**Rationale:** Pinning and constructor-level allowlisting make the privileged boundary auditable. Hyper provides correct HTTP/chunked-response handling without invoking Docker CLI or permitting arbitrary URLs.

**Alternatives considered:** Docker CLI execution is prohibited. A general Docker SDK exposes a much broader operation surface and unnecessary dependency weight. Hand-written HTTP parsing would add avoidable chunked-encoding and malformed-response risk.

### 6. Derive Docker statistics per container and degrade independently

For CPU, require positive current/previous total and system counter deltas and a usable online CPU count, then calculate Docker-compatible multi-core percentage: `cpu_delta / system_delta * online_cpus * 100`. Preserve values above 100 because one container can use multiple cores; the UI clamps only the visual bar width, not the number. Reject invalid or non-finite calculations.

For memory, mirror Docker's cgroup-aware no-cache calculation: subtract the applicable file cache (`inactive_file`/`total_inactive_file` by cgroup representation, with guarded legacy fallback) from usage without underflow. Report the memory limit and percentage only for a positive usable limit. Missing cgroup fields, unsupported layouts, malformed values, and timeouts produce per-container unavailable metrics, not zeros.

Failure to ping or list containers yields a successful `ContainerSnapshot` with Docker `unavailable`, an empty current inventory, and a sanitized reason. Failure to inspect one container leaves its list metadata but makes health/uptime unknown or null. Failure to collect one stats response affects only that container. `disabled` and container-provenance `unsupported` snapshots perform no Docker I/O. A subsequent valid response replaces the prior Docker-level state normally.

DevContainer classification exposes only a boolean. Shared services expose only the configured kind (`postgresql`, `redis`, or `other`). Neither arbitrary label keys/values nor inspect environment, mounts, or other rich response content enters logs, snapshots, or API responses.

**Rationale:** Inventory remains useful when optional state or stats fail, while Docker daemon failure remains distinct from collector transport failure.

**Alternatives considered:** Failing the entire protocol request for Docker unavailability would incorrectly mark the collector disconnected and discard a fresh disabled/unavailable state. Treating stats failure as an empty container list would lose valid inventory.

### 7. Preserve protocol bounds and isolate API refreshes

Sort containers by normalized name and then ID. Enforce the container-count bound during collection and set `truncated` when results or optional work are omitted because of a bound. Fit protocol responses by removing trailing containers, or trailing system mounts, until serialized output fits 65,536 bytes, always setting `truncated`. If metadata alone somehow exceeds the limit, retain the existing structured internal-error fallback rather than sending an oversized response.

Add `SystemCache` and `ContainerCache` following the existing domain cache pattern, plus two refresh loops using the same socket, interval, timeout, and stale threshold. Router constructors that exist today keep their signatures and supply empty new caches; a new complete constructor accepts all six caches for runtime and tests. The two handlers only read their own cache.

A valid Docker `disabled`, `unsupported`, or `unavailable` snapshot is a protocol success and sets container collector connectivity true. A socket/protocol failure sets connectivity false and retains the last successful snapshot. System and container refreshes log only provenance, counts, availability, truncation, and sanitized errors—never container names, images, labels, inspect payloads, mount contents, or arbitrary response bodies.

**Rationale:** Existing failure isolation and freshness semantics are already consistent across Projects, Agents, and OpenSpec and directly support the new endpoints.

**Alternatives considered:** Reusing the host cache for system data would create conflicting refresh timestamps and payload contracts. Treating Docker availability as collector connectivity would make the UI unable to distinguish a healthy collector from an unavailable daemon.

### 8. Mirror existing typed polling and presentation patterns in the SPA

Add `system.svelte.ts` and `containers.svelte.ts` stores using the existing API base URL, 5-second browser request timeout, 15-second polling, in-flight suppression, abort handling, runtime shape validation, and start/stop lifecycle. Validate enums and nested arrays and reconstruct only known contract fields before exposing state to pages.

Replace both placeholder components with read-only views composed from existing cards, badges, buttons, and accessible usage bars. Every bar has a textual number/unit and an accessible label; unavailable metrics render text instead of a bar. Show provenance, measurement/collection timestamps, freshness, age, disconnected/stale/truncated notices, and retry consistently with Projects/Agents/OpenSpec.

The Server page shows host identity, CPU model/cores/load/utilization, temperature, RAM/swap, and configured mounts. The Containers page shows separate Docker and collector states, running/stopped inventory, health, uptime, container-scoped usage, DevContainer badges, and configured service-kind badges. It exposes no mutation or sensitive-data controls. Existing navigation and pages are untouched.

**Rationale:** Reusing the established store and visual patterns minimizes frontend divergence and ensures all degraded states are visible rather than hidden behind generic empty states.

**Alternatives considered:** Server-sent events or WebSockets would add transport and lifecycle complexity without improving the existing five-second collector sampling model. Frontend calculations would duplicate collector arithmetic and risk inconsistent values.

### 9. Verify with source fixtures and a strict mock Docker socket

System unit tests inject temporary files, controlled clocks, counter sequences, and mount/sensor behavior. They cover counter math, counter regressions, zero deltas, memory/swap calculations, malformed values, duplicate mounts, mount failures, unsupported/unreadable sensors, timestamps, truncation, and legacy protocol JSON.

Docker tests start a mock HTTP server on a temporary Unix socket injected directly into the collector library configuration. Fixtures include ping/list/inspect/stats responses, rich inspect documents containing decoy secrets/environment/mounts, mixed states and health, DevContainer labels, configured PostgreSQL/Redis services, invalid counters, malformed/chunked/oversized responses, non-2xx statuses, delays, and connection refusal. The mock asserts every request against the exact allowlist and fails on mutations or unexpected paths. Serialized output and captured logs are checked for decoy sensitive values.

API tests extend the existing real collector-socket fixtures for both routes and all cache/freshness states. Frontend `svelte-check`, ESLint, formatting, and static build validate typed rendering; deterministic presentation logic is kept in testable TypeScript helpers where calculations such as byte/duration formatting or bar clamping are needed. Run `just check`, `just build`, and `just smoke-dev`; no test requires a real Docker daemon or modifies host infrastructure.

**Rationale:** Strict fixtures test both calculations and the security boundary while keeping native Docker enablement a manual host concern.

**Alternatives considered:** Tests against a developer's real daemon would be nondeterministic, expose real metadata, and contradict the DevContainer no-socket rule.

## Risks / Trade-offs

- **Docker socket compromise is effectively host compromise** → Keep integration disabled by default, native-only, GET-allowlisted, and documented as highly privileged; never mount it into the API or DevContainer.
- **Inspect responses contain sensitive fields even when only state is needed** → Bound and deserialize only required fields, never retain/log raw payloads, and test serialized output/logs with decoy secrets.
- **A 100 ms CPU interval is a short sample and can be noisy** → Report actual timing, avoid smoothing disguised as instantaneous truth, and use the existing periodic refresh for trend visibility; do not claim historical accuracy.
- **Docker stats formats vary by cgroup and daemon version** → Pin API v1.41, implement guarded cgroup-aware math, preserve daemon sample times, and mark unsupported layouts unavailable with fixture coverage.
- **Many containers can exceed time or protocol limits** → Cap inventory/concurrency/body sizes, run optional work concurrently within one deadline, retain deterministic partial data, and expose `truncated` and per-metric availability.
- **Container CPU can exceed 100% while host CPU cannot** → Preserve multi-core container values and clamp only visual bar widths with the exact percentage still shown.
- **Clock adjustments can affect uptime and sample ages** → Use monotonic deltas for local sampling where possible, validate daemon timestamps, retain existing receive-time freshness semantics, and report invalid future timestamps as unavailable.
- **Thermal sensor naming differs across hardware** → Recognize a conservative allowlist and explicitly report unsupported rather than selecting an unrelated sensor.
- **Two additional refresh loops increase collector requests** → Keep operations independent and bounded; the defaults remain six small requests per five-second cadence, and a failure in one domain cannot block the others.
- **Mock fidelity may differ from a real daemon** → Cover HTTP status, chunked bodies, malformed data, and cgroup variants, while documenting that final native-host verification is manual and never claiming container tests prove host behavior.

## Migration Plan

1. Land additive contracts and collector methods with Docker disabled by default; existing `get_snapshot` and all current HTTP responses remain compatible.
2. Add the independent API caches/routes and frontend pages. Older collectors produce `unsupported_method` only for the new caches/routes while existing routes continue normally.
3. Native host operators optionally configure system mounts and shared-service mappings, then explicitly set `MOTO_DOCKER_ENABLED=true` for the host collector after reviewing Docker socket privilege. No repository command performs this setup.
4. Roll back operationally by setting `MOTO_DOCKER_ENABLED=false`; system monitoring can continue and container snapshots become explicitly disabled. Full code rollback requires no data migration because snapshots are in-memory and no persistent schema or infrastructure is introduced.

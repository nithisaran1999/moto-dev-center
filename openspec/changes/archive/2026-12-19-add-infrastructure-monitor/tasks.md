# Tasks

## 1. Shared infrastructure contracts and protocol compatibility

- [x] 1.1 Add shared system snapshot, resource, mount, sample-timing, metric-availability, and system-status models in `crates/core`; verify `cargo test -p moto-dev-center-core` covers round trips, null unavailable values, `not_applicable`, provenance, and finite numeric serialization.
- [x] 1.2 Add shared Docker availability, container inventory, normalized state/health, classification, per-container usage, and containers-status models; verify core serialization tests expose only allowlisted fields and reject or omit fixture environment, secrets, logs, arbitrary labels, and mounts.
- [x] 1.3 Extend protocol v1 methods and optional result payloads with `get_system`/`get_containers` and constructors; verify core tests prove legacy JSON decoding, unchanged legacy response shapes, requested-payload-only serialization, and request-id preservation.

## 2. System resource collection

- [x] 2.1 Add validated `MOTO_SYSTEM_MOUNTS` and `MOTO_SYSTEM_SAMPLE_INTERVAL_MS` collector configuration and test-injectable system source settings; verify collector config tests cover `/` default, blank mounts, absolute-path enforcement, deduplication/order, positive bounded intervals, and invalid values.
- [x] 2.2 Implement fixed-source parsers for aggregate CPU counters/model/cores, load averages, memory, and swap; verify fixture tests cover utilization deltas, counter regression/zero deltas, malformed values, guarded subtraction, byte conversions, percentages, and zero-swap `not_applicable` behavior.
- [x] 2.3 Implement non-blocking two-point CPU sampling, actual sample timing, `statvfs` mount capacity, and bounded recognized CPU thermal reads with independent availability; verify controlled-source tests cover valid and partial samples, failed mounts, unsupported/unreadable sensors, implausible readings, and required host identity failures without shell fallbacks.
- [x] 2.4 Wire asynchronous `get_system` dispatch, deterministic mount trimming/truncation, and count-only structured logging into the collector server; verify protocol and real Unix-socket tests return only system payloads within size/time limits and preserve all existing host/project/agent/OpenSpec exchanges.

## 3. Secure Docker inventory and statistics

- [x] 3.1 Add validated `MOTO_DOCKER_ENABLED`, `MOTO_DOCKER_SHARED_SERVICES`, and `MOTO_DOCKER_TIMEOUT_MS` configuration with fixed production socket and test-only injected socket paths; verify config tests cover disabled default, strict booleans, exact PostgreSQL/Redis/other mappings, duplicate/invalid names, deadlines, and absence of a production socket-path override.
- [x] 3.2 Add collector-side local HTTP dependencies and the version-pinned Docker v1.41 Unix-socket GET client for ping, list, inspect, and one-shot stats; verify a strict mock socket accepts only exact allowlisted requests and tests cover IDs, non-2xx status, malformed/chunked/oversized bodies, timeouts, connection refusal, and rejection of arbitrary methods/paths.
- [x] 3.3 Implement mixed running/stopped inventory, normalized names/state/health/creation/uptime, DevContainer detection, exact shared-service classification, and allowlisted inspect projection; verify fixtures cover health/uptime absence and classification boundaries and serialized snapshots/logs contain no decoy environment, secrets, logs, label values, mount paths, or mount contents.
- [x] 3.4 Implement per-container Docker CPU and cgroup-aware no-cache memory statistics with sample timestamps and independent availability; verify fixtures cover valid multi-core values above 100%, invalid deltas/denominators, cgroup variants, cache underflow guards, zero limits, stopped-container stats skipping, and isolated per-container failures.
- [x] 3.5 Orchestrate disabled, container-unsupported, available, and Docker-unavailable snapshots with bounded count/concurrency/deadlines, deterministic sorting, protocol trimming/truncation, and sanitized count-only logs; verify mock and collector integration tests prove no I/O when disabled/unsupported, recovery after Docker failure, continued non-Docker methods, and no unbounded work.

## 4. System and containers APIs

- [x] 4.1 Add `fetch_system` and `fetch_containers` to the existing bounded collector client; verify API client tests cover success, timeout, malformed/oversized responses, protocol errors, and `unsupported_method` without affecting existing fetch methods.
- [x] 4.2 Add the independent `SystemCache`, refresh loop, and `GET /api/system` while preserving existing router helper signatures; verify cache/handler and temporary-socket integration tests cover fresh/stale/unavailable/disconnected states, cached retention, partial metric availability, sampling timestamps, and unchanged existing endpoint contracts.
- [x] 4.3 Add the independent `ContainerCache`, refresh loop, and `GET /api/containers`; verify tests distinguish successful fresh Docker `disabled`/`unsupported`/`unavailable` snapshots from collector disconnections and cover stale/cached inventory, null snapshots, sensitive-field exclusion, and isolation of all existing routes.
- [x] 4.4 Wire both runtime refresh tasks into startup/graceful shutdown with safe structured logs; verify integration tests start all refresh domains together, inject independent failures, confirm Projects/Agents/OpenSpec continue working, and confirm shutdown leaves no refresh task running.

## 5. Server dashboard

- [x] 5.1 Add the typed system polling store, strict response validation/reconstruction, and shared formatting/usage-bar helpers; verify focused Bun tests cover valid and malformed responses, finite values, byte/duration/percentage formatting, unavailable states, and visual-bar clamping, and `cd web && bun run check` passes.
- [x] 5.2 Replace the Server placeholder with host identity, CPU/load/temperature, RAM/swap, mount usage bars, and sample/collection timing; verify page fixtures or presentation tests show real values, no demo content, no zero substitutes, zero-swap and unsupported-temperature explanations, and independent partial metrics.
- [x] 5.3 Add Server loading/retry/unavailable/disconnected/stale/truncated/provenance states with accessible numeric labels; verify focused frontend checks cover container-scoped versus native-host wording and cached-data warnings, and existing navigation/health/theme behavior remains unchanged.

## 6. Containers dashboard

- [x] 6.1 Add the typed containers polling store with strict allowlisted response validation/reconstruction; verify focused Bun tests accept all Docker/container states and metric availability while rejecting malformed shapes and discarding unexpected sensitive fields, and `cd web && bun run check` passes.
- [x] 6.2 Replace the Containers placeholder with running/stopped inventory, image/state/health/uptime, container-scoped usage bars, DevContainer badges, and PostgreSQL/Redis/other service badges; verify presentation fixtures cover mixed states, absent health/uptime/statistics, values above 100% CPU, and no demo or sensitive content.
- [x] 6.3 Add distinct loading, collector failure, Docker disabled/unsupported/unavailable, available-empty, disconnected, stale, truncated, provenance, and retry states with only read-only refresh controls; verify frontend checks confirm no mutation/log/environment/mount/secret actions and existing Server/Projects/Agents/OpenSpec navigation remains intact.

## 7. Operations documentation and workflow coverage

- [x] 7.1 Update `README.md` and `docs/architecture.md` with system sources/calculations, mount and Docker configuration, new protocol methods/endpoints, cache/Docker-state semantics, fixture testing, and native-host enablement; verify documented examples use only allowlisted reads and contain no API/DevContainer Docker socket mount, TCP Docker endpoint, arbitrary socket override, or container-control command.
- [x] 7.2 Update `AGENTS.md` collector boundaries and manual prerequisites to permit only the designed native-host Docker exception, warn that Docker socket access grants elevated privileges, and prohibit sensitive-data exposure and host automation; verify documentation consistently labels container system metrics and mock Docker data as non-host data and retains the collector socket `0600` policy.
- [x] 7.3 Ensure the existing collector test recipe and quality gates include all new system, mock-Docker, API, and frontend fixture suites; verify `just test-collector` runs without a real Docker daemon and review workspace/DevContainer configuration to confirm no Docker/tmux socket mounts or host infrastructure changes were introduced.

## 8. Final integration verification

- [x] 8.1 Run `just check` and verify Rust formatting/clippy/tests, frontend formatting/ESLint/svelte-check, bridge tests, and all new and pre-existing integration suites pass.
- [x] 8.2 Run `just build` and verify release API/collector binaries and the static SPA build succeed without lockfile or generated-source drift.
- [x] 8.3 Run `just smoke-dev`, verify API health and the frontend plus real API-backed Server/Containers routes in their Docker-disabled development state, then confirm all started processes/listeners are stopped and no host Docker access was required.

# Design

## Context

See `proposal.md` for motivation and the three capability specs for behavioral requirements. The repository currently has a three-crate virtual workspace (`crates/core`, `crates/api`, `crates/collector`), where `crates/collector` is an empty placeholder library. The API is an Axum 0.8 server built from library code in `crates/api`, with environment-based configuration (`MOTO_DEV_CENTER_HOST`, `MOTO_DEV_CENTER_PORT`), `tracing` logging, graceful shutdown, and `/api/health` and `/api/version` endpoints tested in-process via `tower::ServiceExt::oneshot`. The frontend and existing APIs must remain unaffected.

The collector is intended to run natively on the Arch host in production, while development and automated tests happen inside the persistent DevContainer. The DevContainer does not mount the host Docker or tmux sockets, and repository automation must not change host infrastructure. This means the first collector implementation is developed and tested inside the container with container-labeled data, while production host operation remains an explicit manual prerequisite.

## Goals / Non-Goals

**Goals:**

- Add a read-only `moto-collector` executable that is independent of the API process and reachable over a Unix domain socket.
- Share snapshot, status, provenance, and protocol contracts in `crates/core`.
- Provide a versioned, bounded, timeout-protected JSON protocol and a client that records failures instead of failing API requests.
- Expose `GET /api/collector/status` with connectivity, freshness, snapshot age, and basic host information, even when the collector is absent or stale.
- Keep the implementation dependency-light and testable with real Unix domain sockets without external services.

**Non-Goals:**

- Database or durable snapshot storage; the cache is in-memory only.
- Workmux, Docker, tmux, Pi, process, network, or filesystem monitoring.
- Arbitrary shell command execution or invoking external utilities for host data.
- Mounting host sockets, changing DevContainer mounts, installing host packages, or modifying host systemd/service units.
- Exposing collector data in the frontend dashboard (the API endpoint is the deliverable).
- Cross-platform collector transport; Unix domain sockets are the required transport.

## Decisions

### Crate and module layout

- `crates/core` gains `collector` domain modules/types:
  - `HostSnapshot` with `collected_at_unix_ms`, `environment` (`host` or `container`), `hostname`, `os_name`, `os_version` (optional), and `uptime_seconds`.
  - `CollectorStatusResponse` with `collector` connectivity (`connected`, `last_attempt_unix_ms`, `last_success_unix_ms`, `last_error`), `freshness` (`fresh`, `stale`, `unavailable`), `snapshot_age_seconds`, and `snapshot`.
  - Protocol request/response types with `protocol_version: u32`, `request_id: Option<String>`, `method` (`get_snapshot`), result variants (`ok` with snapshot, `error` with code and message), and shared protocol constants: `PROTOCOL_VERSION = 1`, `MAX_REQUEST_BYTES = 4096`, `MAX_RESPONSE_BYTES = 65536`.
  - This keeps one source of truth for JSON field names and error codes used by both processes. Alternative: define models separately in each crate, rejected because drift would break the socket protocol silently.
- `crates/collector` keeps package name `moto-dev-center-collector` and existing library path, adds `[[bin]] name = "moto-collector"` with `src/main.rs`, and implements modules for configuration, host snapshot collection, protocol handling, and Unix socket server. Keeping the package name preserves workspace references while the required executable is named `moto-collector`. Alternative: rename the package, rejected as an unnecessary workspace churn.
- `crates/api` gains a `collector` module with client, cache, refresh loop, and config, plus the `GET /api/collector/status` route. Existing `app()` remains available for current tests; a state-aware constructor (for example `app_with_collector`) is used by `run()` and new integration tests. Existing `/api/health` and `/api/version` handlers and default server configuration remain unchanged.
- Workspace dependency features are extended only where needed: `tokio` adds `fs`, `io-util`, `time`, and `sync`; `serde_json` becomes a regular dependency of `crates/core` tests/consumers as needed by the collector and API. No new external crates are required; tests create unique temporary directories under `std::env::temp_dir()` with cleanup guards.

### Unix domain socket and protocol

- Transport is `tokio::net::{UnixListener, UnixStream}` with one request/response per connection. The client writes a single-line JSON request terminated by `\n`; the server returns a single-line JSON response terminated by `\n` and closes the connection. Alternative: length-prefixed framing, rejected as more complex for a single small request, and HTTP over UDS, rejected as heavier than required for a versioned internal protocol.
- Requests are read with a manual bounded read loop that stops at a newline or at `MAX_REQUEST_BYTES + 1` bytes. This avoids unbounded buffering from line-reading helpers and lets the collector return `request_too_large` before reading arbitrary input. The client similarly caps response reads at `MAX_RESPONSE_BYTES + 1`.
- Error codes are stable strings: `invalid_request`, `request_too_large`, `unsupported_protocol_version`, `unsupported_method`, `collection_failed`, and `internal_error`. Malformed or unparseable requests return a response with `request_id: null`; parseable requests echo their `request_id`. Unsupported versions return a version 1 response envelope with `unsupported_protocol_version` rather than negotiating versions. Alternative: auto-negotiation, rejected because there is only version 1.
- Timeouts:
  - Collector connection handling is wrapped in a per-connection I/O timeout (default 2 seconds; injectable through server library configuration for tests), so idle or partial connections cannot block the accept loop. Connections are handled in spawned tasks; an accept loop shutdown signal stops new accepts and gives in-flight tasks a bounded drain window.
  - API client wraps connect, write, and read in the configured request timeout (default 1000 ms) and uses a fresh connection per refresh.
- Socket lifecycle: default path `/tmp/moto-dev-center-collector.sock` via `MOTO_COLLECTOR_SOCKET` for both processes. On bind, if the path exists and is a Unix socket, remove it as stale; if it is a regular file or directory, fail with a clear error and do not delete it. After binding, set socket permissions to `0o600` where supported. A drop/shutdown guard unlinks the socket only when this process created it.
- Unix-only implementation is accepted because both host and container are Linux; non-Unix builds are not a target for this change.

### Host information collection and provenance

- Collection uses fixed file reads only:
  - Hostname: `/proc/sys/kernel/hostname`.
  - OS name and version: parse `/etc/os-release` `NAME` and `VERSION_ID` keys (or `PRETTY_NAME` fallback for display name). Missing version is represented as `null`; missing required name/hostname/uptime yields a structured `collection_failed` error rather than a panic.
  - Uptime: parse the first decimal number of `/proc/uptime` and truncate to whole seconds.
  - Timestamp: `SystemTime::now()` since the Unix epoch in milliseconds.
- Provenance detection checks standard container markers (`/.dockerenv`, and container-related markers in `/proc/1/cgroup` such as docker, containerd, kubepods, or lxc). If any marker indicates a container, `environment` is `container`; otherwise `host`. Detection is isolated in a testable function that accepts marker inputs so unit tests can cover both outcomes without changing the host. Alternative: a required environment override, rejected because it can mislabel data; automatic markers plus API exposure keep container test data clearly distinguishable.
- No `std::process::Command` usage is added anywhere in the collector or API.

### API collector configuration, client, and cache

- Environment variables added for the API (and socket path shared with the collector):
  - `MOTO_COLLECTOR_SOCKET` — default `/tmp/moto-dev-center-collector.sock`.
  - `MOTO_COLLECTOR_REFRESH_INTERVAL_SECS` — default `5`, must be a positive integer.
  - `MOTO_COLLECTOR_STALE_AFTER_SECS` — default `30`, must be a positive integer.
  - `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS` — default `1000`, must be a positive integer.
- Existing API `Config` host/port parsing and defaults stay unchanged. Collector config is parsed with a dedicated struct and included in the API config; the existing `Config::from_values(host, port)` behavior is preserved by applying collector defaults, while `Config::from_env()` reads the collector variables. Invalid collector values produce a clear configuration error and non-zero exit, consistent with existing config handling.
- Client sends a protocol v1 `get_snapshot` request over a fresh `UnixStream`, generates a request ID from process id plus an atomic counter (no UUID dependency), and maps connection refused, timeout, oversized/malformed response, unsupported version, and protocol error responses into distinct error variants with safe display strings for logs/status.
- Cache state is shared behind `Arc<tokio::sync::RwLock<...>>` and holds `last_attempt_at`, `last_success_at`, `last_error`, `snapshot`, and `connected` (set from the latest attempt outcome). On success, snapshot and timestamps update and the error clears; on failure, the previous snapshot and last success time remain intact while `connected` becomes false and the latest error is stored. The refresh task runs immediately on startup and then sleeps for the configured interval; it is aborted/stopped after the HTTP server finishes graceful shutdown so it cannot prevent exit.
- Freshness is computed from the API's last successful receive timestamp, not from the collector's timestamp alone, avoiding clock-skew dependence. If no snapshot exists, freshness is `unavailable` and `snapshot_age_seconds` is `null`. Otherwise age is `now - last_success_at` (clamped at zero), `snapshot_age_seconds` is floored whole seconds, and freshness is `fresh` when age is within (inclusive) the stale threshold, otherwise `stale`. A disconnected collector with a recent cached snapshot can therefore report `connected: false` with `fresh` freshness until the threshold passes, and later `stale`, while always returning the cached data. `HostSnapshot.collected_at_unix_ms` is preserved in the payload for provenance.
- For deterministic tests, cache state updates and status computation accept explicit timestamps/`now` where needed, so stale transitions do not rely only on sleeps. Status handler reads cache state and serializes `CollectorStatusResponse`, always returning HTTP 200.

### Just recipes, docs, and verification

- Add `just collector` running `cargo run -p moto-dev-center-collector --bin moto-collector`, and `just test-collector` running collector and API collector tests (`cargo test -p moto-dev-center-collector` plus the API package tests). Keep `just dev` unchanged so existing development behavior is preserved; developers can run the collector in a separate terminal. Existing `just check` and `just build` automatically include the new binary through workspace commands.
- Update `docs/architecture.md` with collector process/UDS flow, protocol version and limits, configuration table, status endpoint contract, freshness semantics, safety boundaries, container-vs-host provenance, and the production host deployment caveat: the API inside the DevContainer cannot reach a host-native socket unless host infrastructure explicitly shares the socket path later, which this change does not perform. Update `README.md` command table and collector overview, and update `AGENTS.md` repository/boundary text from "no collectors" to "read-only basic host collector only" while retaining prohibitions on Docker socket access, host tmux socket access, arbitrary shell execution, and Workmux/Docker/Pi monitoring.
- Tests:
  - Collector unit tests for `/etc/os-release` parsing, container marker detection, config validation, and protocol validation.
  - Collector integration tests over real temporary Unix sockets for valid snapshot exchange, disconnection/no server and client-drop behavior, idle connection timeout using injected short server timeout, malformed JSON, unsupported version, unknown method, and oversized request; server survives failures and continues serving.
  - API tests with real temporary Unix sockets and fake or library collector servers for connected fresh status, disconnected/no-snapshot status, timeout, malformed/oversized/invalid responses, stale transition via injected timestamps, unavailable status, and preserving `/api/health` and `/api/version`. The existing `app()` tests continue to pass.
  - Manual/recipe verification starts collector and API as independent processes, checks `curl /api/collector/status` shows connected container-provenance data, stops the collector, and verifies the API stays available with disconnected status.

## Risks / Trade-offs

- **Container-to-host socket boundary** → A Unix socket in the DevContainer cannot reach a native host collector without explicit host/container path sharing. Mitigation: configurable socket path, container provenance labeling, documentation of the host-native production prerequisite; no implicit mount or host changes.
- **Provenance heuristic can mislabel unusual container runtimes** → Mitigation: check multiple standard markers, isolate detection for tests, expose provenance in every snapshot/status so mislabeling is visible, and document the marker rules.
- **Stale threshold shorter than refresh interval** → Fresh snapshots could appear stale between refresh cycles if misconfigured. Mitigation: documented defaults (5s refresh, 30s stale threshold), positive validation, documented warning that stale threshold should exceed refresh interval.
- **Timeout and freshness tests can be flaky** → Mitigation: injectable short server/client timeouts, explicit timestamps for freshness tests, unique short socket paths under the system temp directory, and RAII cleanup.
- **Socket path length or leftover file conflicts** → Mitigation: short default path, clear bind errors, only unlink existing Unix socket files and never regular files, clean up our socket on graceful shutdown.
- **Refresh task lifecycle** → Leaked background task could delay shutdown or log after exit. Mitigation: stop the refresh task after server graceful shutdown completes and log shutdown lifecycle.
- **Lock contention or handler blocking** → Status handler only reads a small in-memory struct under a short-lived lock; no I/O under the lock.

## Migration Plan

Additive change with no persisted data or schema migration. Existing API endpoints and configuration defaults remain compatible, and the API works without a collector. Rollback consists of removing the collector binary/server, API collector module and route, core protocol types, new Just recipes, and documentation updates; no external state is created other than the transient socket file removed on shutdown. Production host-native collector setup is deferred to an explicit manual host step and is not automated by repository tooling.

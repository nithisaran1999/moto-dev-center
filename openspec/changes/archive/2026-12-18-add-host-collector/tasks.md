# Tasks

## 1. Shared core contracts

- [x] 1.1 Add shared host snapshot, provenance, collector status, connectivity, freshness, protocol request/response, and protocol error models plus protocol constants (`PROTOCOL_VERSION = 1`, `MAX_REQUEST_BYTES = 4096`, `MAX_RESPONSE_BYTES = 65536`) to `crates/core`; verify with `cargo test -p moto-dev-center-core` that serialization round trips and JSON field names match the contract.
- [x] 1.2 Add unit tests for status/freshness and protocol error serialization in `crates/core`, including `host`/`container` provenance values and optional fields; verify `cargo test -p moto-dev-center-core` passes.

## 2. Collector executable and read-only collection

- [x] 2.1 Add the `moto-collector` binary target to the existing collector crate, extend Tokio workspace features for Unix socket I/O/timeouts, and implement collector environment configuration with `MOTO_COLLECTOR_SOCKET` (default `/tmp/moto-dev-center-collector.sock`); verify config unit tests and `cargo build -p moto-dev-center-collector --bin moto-collector` succeed.
- [x] 2.2 Implement read-only host information collection from fixed local files (`/proc/sys/kernel/hostname`, `/etc/os-release`, `/proc/uptime`) and collection timestamps, returning structured errors without panics or command execution; verify unit tests for OS release parsing and a container run producing non-empty hostname and OS name, uptime, timestamp, and container provenance.
- [x] 2.3 Implement container-versus-host provenance detection from standard container markers with an isolated testable helper; verify unit tests cover both host and container outcomes and no `std::process::Command` usage exists in collector source.
- [x] 2.4 Implement structured tracing initialization and Unix domain socket binding that refuses to overwrite a non-socket path, removes a stale socket only when the path is a socket, creates the socket with user-only permissions, and tracks ownership for cleanup; verify startup logs the socket path and a regular file at the configured path causes a clear non-zero startup failure.
- [x] 2.5 Implement the version 1 newline-delimited JSON server with bounded request/response reads, shared size limits, structured errors for malformed JSON, unsupported protocol version, unknown method, and oversized requests, plus per-connection I/O timeouts and concurrent connection handling; verify unit and integration tests with real temporary Unix sockets for valid snapshot exchange and each error case.
- [x] 2.6 Implement collector graceful shutdown on SIGINT and SIGTERM, stopping new accepts, bounded in-flight handling, and removal of only the socket it created; verify with an automated or process-level test that termination exits cleanly and removes the socket.
- [x] 2.7 Add collector integration tests over real temporary Unix sockets covering connection, client disconnection, server/client timeout behavior using short injected timeouts, malformed requests followed by a valid request, and server availability after invalid requests; verify `cargo test -p moto-dev-center-collector` passes.

## 3. API collector client, cache, and status endpoint

- [x] 3.1 Add API collector environment configuration for socket path, refresh interval (`MOTO_COLLECTOR_REFRESH_INTERVAL_SECS`, default 5), request timeout (`MOTO_COLLECTOR_REQUEST_TIMEOUT_MS`, default 1000), and stale threshold (`MOTO_COLLECTOR_STALE_AFTER_SECS`, default 30), validating positive values while preserving existing host/port config and `Config::from_values` behavior; verify config tests for defaults, overrides, and invalid values.
- [x] 3.2 Implement the API collector client that sends protocol v1 snapshot requests over a fresh Unix domain socket connection with generated request IDs, configured request timeout, bounded response reads, and mapped connection/timeout/protocol/oversized-response errors; verify tests against fake Unix socket servers for success, timeout, malformed response, and oversized response.
- [x] 3.3 Implement the in-memory snapshot cache and refresh task with attempt/success timestamps, last-error retention, connected state, and freshness computation (`fresh`, `stale`, `unavailable`) with explicit-timestamp test hooks; verify unit tests cover successful refresh, failure retaining the last snapshot, freshness boundaries, and unavailable state.
- [x] 3.4 Add `GET /api/collector/status` through a state-aware router while preserving existing `app()`, `/api/health`, and `/api/version` behavior; verify endpoint tests return HTTP 200 with connected fresh status, disconnected status with error, stale status, and unavailable status with null snapshot and age.
- [x] 3.5 Wire the refresh task, structured logging, and graceful API shutdown so collector failures never stop the API and refresh stops after HTTP shutdown; verify logs record refresh success/failure and API shutdown tests/checks complete cleanly.
- [x] 3.6 Add API collector integration tests using real temporary Unix sockets and fake or library collector servers covering connection, disconnection, timeout, invalid protocol responses, fresh-to-stale transition, unavailable status, and existing endpoint preservation; verify `cargo test -p moto-dev-center-api` passes.

## 4. Just recipes and documentation

- [x] 4.1 Add `just collector` to run the `moto-collector` binary and `just test-collector` to run collector and API collector tests while preserving existing recipes; verify `just --list` shows both and `just test-collector` passes.
- [x] 4.2 Update `docs/architecture.md` with the collector process and socket flow, protocol v1 limits/timeouts, configuration variables, status endpoint contract, freshness semantics, provenance labeling, safety boundaries, and production host-native operation caveat; verify documented names match implemented configuration and commands.
- [x] 4.3 Update `README.md` command table/collector usage and `AGENTS.md` repository/boundary text to reflect the read-only basic host collector, container test data versus actual host data, and preserved prohibitions on shell execution, Docker/tmux sockets, Workmux/Docker/Pi monitoring, host modifications, and automatic git/deploy actions; verify no stale "no collectors" statements remain and documented recipes exist.

## 5. Integration verification

- [x] 5.1 Run `just check` and `just build`; verify formatting, clippy, Rust tests including collector integration tests, frontend checks, release build, and the `moto-collector` release binary all succeed.
- [x] 5.2 Smoke-test independent processes: run the collector and API separately, verify `GET /api/collector/status` reports connected fresh container-provenance host information, stop the collector, verify the API remains available and reports disconnected status with HTTP 200, then stop all processes and confirm the collector socket was cleaned up.
- [x] 5.3 Review the change for preserved existing APIs/functionality, absence of shell execution, Docker socket access, host tmux socket access, Workmux/Docker/Pi monitoring, databases or additional services, host infrastructure modifications, secrets, and automatic commit/push/merge/archive/deploy actions; verify `just openspec-validate add-host-collector` passes and `git status` shows only intended files.

## Workflow follow-up

- Archive the change only after explicit user approval and after implementation review is complete.
- Commit, push, merge, and deployment remain manual actions requiring explicit user approval.

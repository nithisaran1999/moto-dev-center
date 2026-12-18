# Proposal

## Why

Moto Dev Center needs host-level information for its server view, but the API must remain an isolated HTTP process that never executes shell commands or reaches host sockets directly. Introducing a read-only collector as a separate process, reached over a Unix domain socket through a small versioned protocol, establishes that boundary now while keeping the existing API available when the collector is not running. Host and container environments must stay clearly distinguishable so development inside the DevContainer is never mistaken for real host data.

## What Changes

- Turn the reserved `crates/collector` workspace crate into a real read-only collector library plus a separate `moto-collector` executable that serves requests over a Unix domain socket.
- Add shared snapshot, status, and versioned protocol models to `crates/core`, including request/response size limits, protocol version, and data provenance (`host` vs `container`).
- Implement fixed, read-only host information collection (hostname, OS name/version, uptime) using local system files only, with no shell execution, Docker socket access, tmux access, or Workmux/Docker/Pi monitoring.
- Define protocol version 1 as single-request newline-delimited JSON over Unix domain sockets with request/response size caps, per-connection timeouts, and structured error responses.
- Add an API-side collector client and in-memory snapshot cache with configurable socket path, refresh interval, staleness threshold, and request timeout; failed refreshes retain the last snapshot and record connectivity state instead of failing API requests.
- Add `GET /api/collector/status` reporting collector connectivity, snapshot freshness, snapshot age, and basic host information, returning HTTP 200 even when the collector is disconnected or no snapshot exists.
- Add structured logging and graceful shutdown for the collector, socket cleanup on shutdown, and integration tests covering connection, disconnection, timeout, and invalid requests.
- Add Just recipes for running and testing the collector, and update architecture and contributor documentation with the socket protocol, container-vs-host data distinction, and production host deployment caveats.

## Capabilities

### New Capabilities

- `host-collector`: Read-only host collector executable, shared core snapshot/protocol contracts, Unix domain socket transport, versioned JSON protocol with size limits and timeouts, basic host information collection, provenance labeling, structured logging, and graceful shutdown.
- `collector-status-api`: API-side collector client, refresh loop, in-memory snapshot cache with freshness timestamps, `GET /api/collector/status`, graceful handling of disconnected collectors and stale snapshots, and integration tests.

### Modified Capabilities

- `development-tooling-workflow`: Adds Just recipes for running and testing the collector, plus documentation of container test data versus real host data and production host collector operation.

## Impact

- Affects `crates/core` (shared snapshot/protocol/status models and protocol constants), `crates/collector` (new collector library, Unix socket server, configuration, logging, binary target `moto-collector`), and `crates/api` (collector client, cache refresh task, status route, configuration, tests).
- Affects `justfile` (collector run/test recipes), `docs/architecture.md`, `README.md`, and `AGENTS.md` for collector architecture, commands, and host/container provenance guidance.
- Preserves existing endpoints, default API behavior, frontend behavior, and existing workspace membership. The API starts and serves requests even when no collector is present.
- Does not introduce databases, additional services, arbitrary shell execution, Docker socket access, host tmux socket access, Workmux/Docker/Pi monitoring, authentication, or host infrastructure changes. No commit, push, merge, archive, or deployment is performed automatically.

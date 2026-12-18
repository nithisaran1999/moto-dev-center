# Tasks

## 1. Shared agent contracts and protocol v1 extension

- [x] 1.1 Add shared agent models in `crates/core`: `AgentMonitoringSnapshot`, `AgentIntegration`/kind/status, `AgentRecord`, `AgentState`, `AgentWorkspaceAssociation`/match kind, and `AgentsStatusResponse`; verify JSON round-trips and enum snake_case names with core unit tests.
- [x] 1.2 Extend protocol models with additive `get_agents`/`agents`: add `ProtocolMethod::GetAgents`, optional `agents` payload in `ProtocolResult::Ok` (`skip_serializing_if`), and `ProtocolResponse::ok_agents`; verify old snapshot/project JSON decodes and new payloads serialize only requested fields with core tests.
- [x] 1.3 Add a protocol compatibility test proving a legacy `get_snapshot` response decodes unchanged and a `get_agents` request/response round-trips through `crates/core`; verify with `cargo test -p moto-dev-center-core`.

## 2. Project-scoped Pi status bridge

- [x] 2.1 Add the tracked project-local `.pi/extensions/moto-agent-status.ts` extension with opt-in `MOTO_AGENT_STATUS_DIR` handling, canonical workspace validation, path refusals for `/srv/pi` and the repository, safe hashed filenames, atomic `0600` writes, minimal schema v1 record fields, and no shell/network/session-content access; verify with a Bun test suite using temporary directories for allowed fields, file modes, refusals, and disabled-default behavior.
- [x] 2.2 Implement Pi lifecycle state mapping in the extension (`session_start`/`agent_settled` idle, `before_agent_start`/`agent_start` working, `ui_prompt_start`/`ui_prompt_end` waiting transitions, `session_shutdown` completed, explicit failure error, unmapped unknown), heartbeat timer startup/cleanup, and session replacement handling; verify with Bun tests covering transitions, heartbeat updates, clean shutdown timer cleanup, and no use of `agent_end` as idle.
- [x] 2.3 Update `.gitignore` to track `.pi/extensions/moto-agent-status.ts` while keeping `.pi/settings.json`, auth/credential files, and sessions ignored; verify with `git check-ignore` and `git status --short` that the extension is trackable and sensitive Pi paths remain ignored.
- [x] 2.4 Document verified Workmux 0.1.286 / Pi 1.10.0 compatibility findings, unsupported native Workmux tracking, the opt-in project-scoped bridge, and the manual restricted host runtime directory/bind-mount prerequisite (permissions, env vars, no automatic host/global config changes) in `README.md`, `docs/architecture.md`, and `AGENTS.md`; verify documentation states unsupported native status and no transcript/credential reads.

## 3. Collector agent configuration and read-only monitoring

- [x] 3.1 Add collector configuration for `MOTO_AGENT_STATUS_DIR` (optional absolute path; unset/blank disables; relative/NUL rejected), `MOTO_AGENT_STALE_AFTER_SECS` (default 30), `MOTO_AGENT_RETENTION_SECS` (default 3600), `MOTO_AGENT_MAX_RECORDS` (default 200), `MOTO_AGENT_MAX_FILE_BYTES` (default 4096), and `MOTO_AGENT_TIMEOUT_MS` (default 250); verify parsing/validation/default/override cases with unit tests.
- [x] 3.2 Implement a read-only collector agent module that reads only direct regular files in the configured bridge directory (no recursion/symlink following), enforces record/size/time bounds, parses strict schema v1 records, rejects malformed/oversized/unknown-field records, deduplicates by agent type and session id using newest heartbeat, and reports truncation; verify with temporary-directory tests including symlinks, nested directories, malformed JSON, oversized files, unknown fields, duplicates, and bounds.
- [x] 3.3 Implement effective state derivation and integration reporting: map recognized states, convert active states with expired heartbeats to `stale` while preserving `reported_state`, retain terminal `completed`/`error` until retention, keep `unknown` unknown, omit expired records, report Pi bridge `disabled`/`unavailable`/`active`, and always report Workmux native status `unsupported`; verify with boundary/time-controlled unit tests for all seven states and integration statuses.
- [x] 3.4 Implement exact canonical workspace association against existing project discovery projects and linked worktrees, including project name/path, worktree path, branch or detached HEAD, and unmatched paths; verify with temporary multi-project/linked-worktree fixture tests that multiple agents associate correctly and prefix/nearby paths are never guessed.
- [x] 3.5 Wire `get_agents` into collector protocol processing and response handling, including structured collection errors and deterministic response-size trimming with `truncated: true`; verify protocol unit tests and collector socket integration tests for successful agents exchange, legacy `get_snapshot`/`get_projects` compatibility, malformed/unsupported requests, and oversized agent responses.
- [x] 3.6 Document collector agent configuration, bridge directory permissions, bounded read-only behavior, integration status semantics, and `get_agents` protocol details in `docs/architecture.md` and `README.md`; verify every documented env var/default matches `crates/collector/src/config.rs` and tests.

## 4. API agent client, cache, and endpoint

- [x] 4.1 Add `CollectorClient::fetch_agents()` using version 1 `get_agents` with existing timeout, bounded response reading, request-id/version validation, and structured error handling; verify against temporary fake collector sockets for success, timeout, malformed/oversized response, and unsupported-method cases.
- [x] 4.2 Add an `AgentCache` and refresh loop mirroring project cache semantics (connectivity, attempt/success timestamps, retained snapshot on failure, freshness `fresh`/`stale`/`unavailable`, snapshot age); verify with time-controlled unit tests including threshold boundaries and disconnected retention.
- [x] 4.3 Extend API state/router with `GET /api/agents`, preserve existing constructors and endpoints, and run the agent refresh task independently in `run()`; verify in-process endpoint tests for connected, disconnected, stale, unavailable, unsupported-snapshot preservation, and unchanged health/version/collector/projects endpoints.
- [x] 4.4 Add API integration tests using temporary Unix sockets for fresh/stale/disconnected/unavailable/timeout/malformed/unsupported-method/cached-retention agent states and concurrent refresh isolation; verify with `cargo test -p moto-dev-center-api`.
- [x] 4.5 Document `GET /api/agents`, agent cache/freshness behavior, older-collector compatibility, and agent response fields in `docs/architecture.md` and `README.md`; verify documented response contract matches `AgentsStatusResponse` tests.

## 5. Agents dashboard page

- [x] 5.1 Add `web/src/lib/agents.svelte.ts` with `GET /api/agents` fetch, timeout/abort, response validation, loading/error/last-status state, manual refresh/retry, and 15s polling start/stop matching the projects store; verify type/shape validation and build with `cd web && bun run check`.
- [x] 5.2 Replace the demo `web/src/routes/agents/+page.svelte` with real API-backed rendering: loading, API error/unavailable/retry, active-empty vs disabled/unavailable/unsupported monitoring explanation, provenance badge, freshness badge, collection timestamp/age, disconnected/stale/truncated banners, integration status panel, and agent cards showing type, session id, state badges (working/idle/waiting/completed/error/stale/unknown), status timestamp, heartbeat age, workspace path, and exact project/branch/worktree or unassociated display.
- [x] 5.3 Ensure the Agents page clearly distinguishes genuinely idle fresh agents from stale/disconnected/unsupported/unknown states, exposes no assignment/message/termination controls, and contains no demo badges or placeholder metrics; verify by inspecting rendered states with fixture API responses and running `cd web && bun run lint && bun run check && bun run build`.
- [x] 5.4 Document the Agents page states and read-only presentation behavior in `docs/architecture.md` and `README.md`; verify documentation matches the UI states implemented in `web/src/routes/agents/+page.svelte`.

## 6. Integration verification

- [x] 6.1 Run `just check` and verify formatting, clippy, frontend lint/check, Rust tests, core/collector/API agent tests, and bridge tests all pass.
- [x] 6.2 Run `just build` and verify Rust release binaries including `moto-collector` and the static frontend SPA build succeed.
- [x] 6.3 Run `just smoke-dev` (or start the stack and verify), confirm `GET /api/health` returns HTTP 200 with `status: "ok"`, `GET /api/agents` returns HTTP 200 with the expected status contract, existing `/api/projects` and `/api/collector/status` still work, the Agents page loads without demo content, and no processes or listeners remain afterwards.
- [x] 6.4 Run `just openspec-validate add-agent-monitor` and verify strict validation passes for the planning artifacts.
- [x] 6.5 Perform manual live verification using the real `MOTO_AGENT_STATUS_DIR` restricted host directory (mode `0700`) and mounted project roots (no fixture or mock agent data): confirm metadata file mode `0600`, verify the dashboard detects the real running Pi session via `GET /api/agents`, confirm correct project and linked-worktree association, observe live agent lifecycle status changes, record the outcome in documentation, and stop only the manually started services afterwards.

## Workflow follow-up

- Archive this change only after explicit approval, implementation review, and verification.

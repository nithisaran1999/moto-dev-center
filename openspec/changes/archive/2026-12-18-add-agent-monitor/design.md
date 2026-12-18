# Design

## Context

See `proposal.md` for motivation and the capability specs for observable behavior. The existing system has a read-only `moto-collector` process serving `get_snapshot` and `get_projects` over protocol v1, an API with separate host/project caches and endpoints, and a static SvelteKit SPA where `/agents` is still a demo placeholder. Project discovery already inspects explicitly configured Git roots read-only and models linked worktrees and branches.

Verified compatibility findings on this host with Workmux 0.1.286 and Pi 1.10.0:

- Workmux recognizes `.workmux.yaml` and creates workspaces, but native Workmux agent status requires a Pi extension that calls host `workmux register-agent` / `workmux set-window-status` from inside the Pi process.
- Pi runs inside `dev-moto-dev-center`, where Workmux is not installed and the host tmux socket is intentionally not exposed. Pi program-status/OSC 7501 reporting is not forwarded by tmux by default, and no non-global configuration has been verified to bridge it.
- Pi 1.10.0 extensions can be project-local (`.pi/extensions/`) and load after project trust. Verified lifecycle events include `session_start`, `session_shutdown`, `before_agent_start`, `agent_start`, `agent_end`, `agent_settled`, `ui_prompt_start`, `ui_prompt_end`, and `session_tree`. Pi explicitly documents `agent_settled` as the final idle boundary; `agent_end` can still be followed by retries, compaction, or queued work. Session identity is available read-only through `ctx.sessionManager.getSessionId()`, and the working directory through `ctx.cwd`.

## Goals / Non-Goals

**Goals:**

- Provide an opt-in, project-scoped Pi metadata bridge that works without host Workmux/tmux access and without touching global Workmux or Pi configuration.
- Keep the collector read-only and bounded: no shell/external programs, no network, no Docker/tmux sockets, no transcript/prompt/credential/model-output reads.
- Make agent states truthful: genuinely idle, stale, completed, error, unknown, unsupported integration, disconnected collector, and stale snapshot are distinguishable end to end.
- Associate multiple agents with the correct discovered project, branch, and linked worktree using exact canonical workspace paths.
- Preserve protocol v1 compatibility and all existing endpoints/pages while adding `get_agents` and `GET /api/agents`.

**Non-Goals:**

- Agent assignment, prompt injection, termination, or any control/mutation action.
- Workmux native status bridging through Workmux/tmux/docker sockets or installing Workmux in the container.
- Reading session JSONL files, prompts, messages, tool call payloads, credentials, or model output.
- Persistence, databases, GitHub/GitLab APIs, authentication, deployment, or automatic host infrastructure/global configuration changes.

## Decisions

### Project-scoped Pi extension and opt-in metadata bridge

- Add a tracked project-local extension `.pi/extensions/moto-agent-status.ts`. It loads only through Pi's project trust mechanism, so no global Pi profile or `/srv/pi` change is needed. Update `.gitignore` to track this extension while keeping `.pi/settings.json`, auth files, and sessions ignored.
- The extension is inert unless `MOTO_AGENT_STATUS_DIR` is set to an existing dedicated directory. It resolves the path, refuses paths inside `/srv/pi` or the current repository, refuses missing/non-directory targets, and never creates directories. Opt-in is explicit: an operator configures the env var for Pi and the collector after provisioning the restricted directory/mount.
- Extension reads only `ctx.sessionManager.getSessionId()`, `ctx.cwd` (canonicalized with `fs.realpath`), and lifecycle event kinds. It ignores message/tool content and never opens session files. If canonicalization or directory validation fails, it skips writes instead of guessing a workspace path.
- Files are named from a hash of `agent_type + "\0" + session_id` (for example `pi-<hex>.json`) so session input cannot escape the directory. Writes use a temporary file in the same directory followed by atomic rename with mode `0600`; read-modify-write races are avoided by each process owning its own session record.
- JSON schema v1 (implemented with strict field serialization in the extension and strict deserialization in the collector):

```json
{
  "schema_version": 1,
  "agent_type": "pi",
  "session_id": "opaque-session-id",
  "workspace_path": "/canonical/absolute/workspace",
  "state": "working|idle|waiting|completed|error|unknown",
  "status_updated_at_unix_ms": 1700000000000,
  "heartbeat_unix_ms": 1700000000000
}
```

- Heartbeat timer (10 seconds) starts in `session_start` and is cleared in `session_shutdown`; every state transition writes immediately and refreshes both timestamps as appropriate (`status_updated_at_unix_ms` on state changes, `heartbeat_unix_ms` on every write). A clean shutdown writes terminal `completed`; abrupt termination stops the heartbeat so the collector derives stale. Session replacement emits shutdown for the old session (terminal completed) and start for the new one.
- Lifecycle mapping uses verified events only:
  - `session_start` → `idle`
  - `before_agent_start` / `agent_start` → `working`
  - `ui_prompt_start` → `waiting`, `ui_prompt_end` → previous active/idle state
  - `agent_settled` → `idle` (not `agent_end`)
  - `session_shutdown` → `completed`
  - explicit Pi/extension-reported failure → `error`; otherwise unmapped situations → `unknown`
- No child processes, shell commands, network, Docker/tmux access, or imports from Pi conversation/session-content APIs.

### Dedicated restricted runtime directory across DevContainer and host

- Use a dedicated runtime directory outside the repository, `/srv/pi`, `/tmp`, and the shared worktree root, for example host `~/.local/state/moto-dev-center/agent-status` manually created with mode `0700` and bind-mounted at `/run/moto-dev-center/agent-status` in the container with the same user ownership. Both Pi and the collector use `MOTO_AGENT_STATUS_DIR` pointing at their view of that directory.
- Provisioning the host directory and mount is an explicit manual host prerequisite documented in README/architecture; repository automation/scripts must not create host directories, edit global Workmux/Pi config, or weaken permissions. For the current single-user development model `0700` directory / `0600` files are sufficient. Any future separate collector service user needs a restricted group-based runtime directory design, similar to the documented collector socket caveat, and must not be made world-accessible.
- Alternative considered: Pi reporting via OSC/tmux/host Workmux commands. Rejected because tmux is not exposed inside the container and Workmux is absent; adding Workmux/tmux sockets would violate project boundaries. Alternative considered: writing inside the repository or `/tmp`. Rejected because repository runtime data must not be tracked/mixed with source and `/tmp` is shared/world-accessible.

### Shared contracts and additive protocol extension

- Extend `crates/core` with:
  - `AgentMonitoringSnapshot { collected_at_unix_ms, environment, stale_after_seconds, retention_seconds, integrations, agents, truncated }`
  - `AgentIntegration { kind: AgentIntegrationKind, status: AgentIntegrationStatus }`, with `kind` = `pi_project_status_bridge | workmux_native_status`, `status` = `active | disabled | unavailable | unsupported`
  - `AgentRecord { agent_type, session_id, reported_state, state, status_updated_at_unix_ms, heartbeat_unix_ms, workspace }`
  - `AgentState { working, idle, waiting, completed, error, stale, unknown }`
  - `AgentWorkspaceAssociation { workspace_path, match_kind: project | worktree | unmatched, project_name, project_path, worktree_path, branch }`
  - `AgentsStatusResponse { collector, freshness, snapshot_age_seconds, snapshot }`, reusing `CollectorConnectivity` and `SnapshotFreshness`.
- `reported_state` preserves the bridge-reported state while `state` is the effective state after collector stale derivation; consumers can show effective state and optionally retain the original.
- Keep `PROTOCOL_VERSION = 1`, `MAX_REQUEST_BYTES = 4096`, `MAX_RESPONSE_BYTES = 65_536`. Add `ProtocolMethod::GetAgents` (`get_agents`) and optional `agents` payload to `ProtocolResult::Ok` with `skip_serializing_if = "Option::is_none"`, plus `ProtocolResponse::ok_agents`. Existing `get_snapshot`/`get_projects` wire shapes are unchanged; old collectors return `unsupported_method` for `get_agents`; old clients ignore the new method. Oversized agent responses deterministically drop trailing agents and set `truncated: true`.

### Collector agent collection, association, and state derivation

- Collector configuration adds:
  - `MOTO_AGENT_STATUS_DIR` (optional absolute path; unset/blank disables monitoring; relative/NUL fails startup)
  - `MOTO_AGENT_STALE_AFTER_SECS` (default `30`)
  - `MOTO_AGENT_RETENTION_SECS` (default `3600`)
  - `MOTO_AGENT_MAX_RECORDS` (default `200`)
  - `MOTO_AGENT_MAX_FILE_BYTES` (default `4096`)
  - `MOTO_AGENT_TIMEOUT_MS` (default `250`)
- Integration reporting is always explicit: Pi bridge is `disabled` when the env var is unset/blank, `unavailable` when configured but missing/not a directory/unreadable, and `active` when readable; Workmux native status is always `unsupported` in this architecture. Disabled/unavailable/unsupported states never fabricate agent records.
- `collect_agents` reads only direct entries of the configured directory using `symlink_metadata` (skip symlinks and non-files), checks file size against the limit before bounded reading, parses strict schema v1 JSON (`deny_unknown_fields`), validates non-empty session/agent type/absolute workspace path/timestamps, and skips malformed, oversized, or incompatible records. Directory reads are bounded by record count and total time; truncation sets `truncated: true`. No file outside the directory is opened.
- State mapping and staleness use collector time:
  - Recognized reported states map directly; unrecognized state/agent type/integration becomes `unknown`.
  - If reported state is `working`, `idle`, or `waiting` and `heartbeat_unix_ms` age exceeds `stale_after_seconds`, effective `state` becomes `stale` and `reported_state` is preserved.
  - `completed` and `error` remain terminal while retained; records whose heartbeat/update age exceeds `retention_seconds` are omitted.
  - `unknown` remains `unknown` while retained, never inferred as active/idle.
  - Duplicate `(agent_type, session_id)` records keep the deterministic newest valid heartbeat.
- Association reuses the existing read-only project discovery configuration/path (same configured roots, bounds, canonical paths, worktrees, branches). Build exact-match maps from canonical main project path and each linked worktree path to project/worktree metadata. Agent workspace paths are matched by exact string equality against those canonical paths (the extension canonicalizes them via `realpath`); no prefix matching or nearest-root heuristics. Main matches produce `match_kind: project`, linked matches produce `match_kind: worktree` with `worktree_path`, detached HEAD yields `branch: null`, and unmatched paths produce `match_kind: unmatched` with null project fields.
- `get_agents` collects the agent snapshot and associates it using the existing project discovery call. Its combined work stays bounded below the default API 1000 ms timeout in typical cases; operators with large roots can tune discovery/agent bounds or `MOTO_COLLECTOR_REQUEST_TIMEOUT_MS`. Collection errors return `collection_failed` without affecting other methods. Logs include counts/provenance/integration states and errors, not agent record contents or workspace paths.
- Alternative considered: collector reading Pi session directories/JSONL for status. Rejected because transcripts contain prompts/model output/credentials and violate privacy constraints; also container-local session storage is not visible to a host-native collector.

### API agent client, cache, and endpoint

- Add `CollectorClient::fetch_agents()` using the same timeout, bounded response read, request-id/version validation, and structured error mapping as existing fetches.
- Add `AgentCache` mirroring `ProjectCache`: connectivity, attempt/success timestamps, retained last snapshot, freshness (`fresh`/`stale`/`unavailable`), snapshot age, and refresh task on the same interval. Keep host/project/agent refresh tasks independent so an unsupported agent method never disturbs host or project status.
- Router state carries host, project, and agent caches. Preserve existing constructors (`app`, `app_with_collector`, `app_with_caches`) by pairing them with an empty agent cache, and add an injection constructor for all three caches. Add `GET /api/agents` returning HTTP 200 with `AgentsStatusResponse` for connected, disconnected, stale, and unavailable states.

### Frontend Agents page

- Add `web/src/lib/agents.svelte.ts` mirroring the projects store: `GET ${apiBaseUrl()}/api/agents`, timeout/abort, response shape validation, loading/error/last status, manual retry, 15s polling started on mount and stopped on destroy.
- Replace `web/src/routes/agents/+page.svelte` demo placeholder with a real page. States:
  - Initial loading indicator; API failure/unavailable state with retry; no demo badges or placeholder metrics.
  - Snapshot present: provenance badge (`host` vs `container` warning), freshness badge, collection timestamp, snapshot age, disconnected banner when `collector.connected` is false, stale banner when freshness is `stale`, truncation notice when `truncated`.
  - Integration status panel showing Pi bridge (`active`/`disabled`/`unavailable`) and Workmux native (`unsupported`). When no snapshot or bridge disabled/unavailable, explain monitoring is not reporting instead of claiming zero agents; active bridge with zero agents shows a genuine empty state.
  - Agent cards show state badge with distinct styling for working/idle/waiting/completed/error/stale/unknown; type, session id, status timestamp, heartbeat timestamp/age, workspace path, and association (project name/path, branch or detached HEAD, linked worktree path when matched, or explicit unassociated label). No assignment/control buttons.
  - A fresh, connected `idle` agent with fresh heartbeat is rendered simply as idle; stale, disconnected, unsupported, and unknown conditions are never conflated with idle.

### Testing strategy

- Core unit tests: agent model/enum JSON round-trips, old/new protocol compatibility, `get_agents` method serialization, optional payload fields.
- Collector unit/fixture tests: temporary bridge dirs and repos covering every state, stale threshold boundaries, terminal retention, unknown states, unsupported agent type/integration, duplicate sessions, exact project/worktree association, unmatched paths, multiple projects/worktrees, malformed/oversized/strict-schema records, symlink/non-file rejection, truncation, config validation, disabled/unavailable/active integration states, and unchanged repo/session bytes.
- Collector socket integration tests: real temporary Unix sockets for `get_agents`, `get_snapshot`, `get_projects`, legacy compatibility, errors, and oversized response handling.
- API tests: fake collector sockets and time-controlled caches for fresh/stale/disconnected/unavailable/timeout/malformed/unsupported-method/cached retention, endpoint contract, and preservation of existing endpoints.
- Frontend checks: svelte-check/lint/format/build plus a development smoke check that `/api/agents` returns HTTP 200 and the Agents page loads without demo content.
- Extension tests: Bun-based tests for the pure lifecycle state mapping and safe metadata writer using temporary directories, verifying allowed fields, atomic replacement/mode, refusal of missing/forbidden directories, disabled-default behavior, and no conversation/session-file reads; run within `just check` via a dedicated script/recipe without requiring a live Pi session.

## Risks / Trade-offs

- **Sensitive data leakage through metadata** → Schema is minimal and strict (`deny_unknown_fields`), extension never reads messages/transcripts/credentials, collector logs omit record contents, and tests assert prompts/transcript markers are never written or exposed.
- **Bridge directory permissions/socket-style multi-user limitation** → Document `0700`/`0600` single-user development model and manually provisioned restricted path; never use world-accessible `/tmp`; future multi-user collector needs a restricted group-based directory design.
- **Stale detection vs heartbeat timing** → 10s heartbeat with 30s default stale threshold (three missed beats) avoids false stale; thresholds are configurable and boundary tests cover them.
- **Clock skew between container/host** → Collector derives staleness from its own current time and record heartbeat epoch milliseconds; future timestamps are treated as fresh (age zero) and documented as a clock-sync prerequisite, not converted into fake active states.
- **Collection time vs API timeout** → Agent and discovery bounds stay below default timeout in typical cases; truncation/time limits yield valid snapshots, and API timeout remains configurable.
- **Missing/disabled bridge appears as no agents** → Integration status (`active`/`disabled`/`unavailable`/`unsupported`) is always included in snapshot/API/UI; UI distinguishes monitoring not reporting from a genuinely empty active bridge and from genuinely idle agents.
- **Protocol rollout order** → Additive `get_agents` payload keeps v1 compatibility; old collector yields structured unsupported-method failure while host/project endpoints and pages keep working.
- **Abrupt process/host termination** → No shutdown record; heartbeat expiry yields `stale` rather than a false idle/completed state; retention bounds old records.

## Migration Plan

Additive change with no data/schema migration. Implementation order: core contracts/protocol, collector config/reader/association/staleness, API client/cache/endpoint, project-scoped Pi extension and bridge tests, Agents page, documentation and verification. Rollout is safe in either deployment order: old collector returns `unsupported_method` for `get_agents` and the API reports agent refresh failure while other endpoints continue; old API ignores the new collector method. Monitoring is opt-in and disabled by default; enabling it requires manual host directory/mount setup and env configuration. Rollback removes the extension, collector/API agent modules and route, and Agents page store/UI; no repository or host state is modified by the feature, and existing snapshot/project behavior remains intact.

## Open Questions

None. The verified Workmux/Pi limitation, opt-in bridge directory approach, and stale/state semantics are resolved above; remaining choices are bounded configuration defaults that can be tuned without changing the contracts.

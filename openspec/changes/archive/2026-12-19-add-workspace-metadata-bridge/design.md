# Design

## Context

See `proposal.md` for motivation and the delta specs for behavioral requirements. The current repository state that constrains this design:

- `crates/collector` already contains the read-only implementations for project/Git/worktree discovery (`discovery.rs`), OpenSpec collection (`openspec.rs`), agent metadata collection (`agents.rs`), config/limits (`config.rs`), protocol (`protocol.rs`), and the Unix socket server (`server.rs`). Tests in `crates/collector/tests/` already cover project discovery, OpenSpec monitoring, agent monitoring, and integration fixtures.
- `crates/core` holds shared protocol v1 contracts: `ProjectDiscoverySnapshot`, `OpenSpecSnapshot`, `AgentMonitoringSnapshot`, status/freshness responses, protocol response types, and constants (`PROTOCOL_VERSION = 1`, `MAX_RESPONSE_BYTES = 65_536`).
- `crates/api` fetches each domain over the collector socket and keeps independent caches/refresh loops (`projects`, `agents`, `openspec`, `system`, `containers`, `collector`). Freshness today means API cache age since the last successful collector refresh.
- The frontend already has typed stores for projects, agents, OpenSpec, system, containers, and health, and an Overview aggregator with availability/provenance/truncation states. The Worktrees route is still a placeholder and Projects currently requires direct collector project roots, so production has no workspace data.
- Production assets under `deploy/` provision two hardened units (`moto-dev-center-api`, `moto-dev-center-collector`), separate service users/groups, a restricted socket group, root-owned env files, release packaging/validation, and rollback that retains previous releases. The collector unit has `ProtectHome=yes`, no repository/Pi access, and `MOTO_DOCKER_ENABLED=false`.
- The deferred requirements in `openspec/changes/archive/2026-12-19-add-secure-deployment/deferred.md` prohibit direct collector repository/home access, per-repository ACLs, `/home` permission changes, Docker enablement, and global Pi/Workmux configuration changes. They defer exactly this publisher/bridge design.

## Goals / Non-Goals

**Goals:**

- Reuse existing collection logic from one shared implementation for both publisher and collector without changing existing direct development behavior.
- Define a bounded, strict, versioned snapshot schema and an out-of-home, group-restricted bridge with unambiguous write/read ownership.
- Add a third hardened production service running as the workspace owner, plus packaging/upgrade/rollback support that preserves isolated system monitoring and legacy rollback.
- Make publisher state additive and visible through the existing API and dashboard routes without breaking current contracts or fabricating zero data.

**Non-Goals:**

- No SQLx/database, persistence, job queue, authentication, network transport, or new public API surface for mutations.
- No shell/external command execution, Git helper invocation, network access, Docker/tmux/SSH socket access for the publisher or collector workspace path.
- No automatic Pi/Workmux global configuration, no host directory creation by repository automation, no repository/home ACLs, no direct collector repository access.
- No native-host deployment or verification during implementation/planning; native verification remains a separate manually approved operator task.
- No Docker monitoring enablement; the Docker policy remains unchanged.

## Decisions

### 1. Extract shared read-only collection instead of duplicating scanners

Create a new internal Rust library crate (for example `crates/workspace` / `moto-dev-center-workspace` depending on naming consistency in `Cargo.toml`) that owns the reusable read-only collection modules:

- project scanning and read-only Git/worktree inspection (`discovery`),
- bounded OpenSpec metadata/progress collection (`openspec`),
- bounded Pi agent status metadata validation/staleness/association (`agents`),
- shared discovery/OpenSpec/agent configuration and bounds,
- collection-outcome types that preserve existing snapshots plus internal partial/skipped metadata for the publisher.

`crates/collector` keeps its protocol/server/config envelope and depends on the shared crate, re-exporting existing public items so existing collector tests/import paths can remain stable (or move tests with module paths updated). The new `crates/publisher` depends only on the shared crate, `moto-dev-center-core`, and local process/logging/signal dependencies. No scanning, Git parsing, OpenSpec parsing, or agent record validation is duplicated.

Alternative considered: making the publisher depend on `moto-dev-center-collector` directly. Rejected because it couples the publisher to collector protocol/server/config code and makes the security boundary less clear.

### 2. Publisher binary, configuration, and lifecycle

Add `crates/publisher` producing `moto-workspace-publisher`:

- Runs as whatever unprivileged process invokes it; production systemd runs it as the workspace owner (`moto`), not root/API/collector.
- Synchronous bounded collection inside an async Tokio runtime used only for timers and SIGINT/SIGTERM handling, matching the collector's signal/shutdown style.
- Configuration from environment with validation before starting:
  - Existing shared collection variables where appropriate: `MOTO_PROJECT_ROOTS` (required non-empty for production; production value `/home/moto/projects`), `MOTO_GITLAB_HOSTS`, discovery/OpenSpec/agent bound variables, and optional `MOTO_AGENT_STATUS_DIR` (+ existing group option if operators use it deliberately).
  - `MOTO_WORKSPACE_METADATA_DIR`: required absolute existing bridge output directory (`/run/moto-dev-center-workspace` in production).
  - `MOTO_WORKSPACE_METADATA_GROUP`: optional numeric GID for group mode; absent means owner-only development mode.
  - `MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS`: positive bounded refresh interval (default 5s, accepted range e.g. 1–300s).
  - `MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES`: bounded maximum snapshot size (default e.g. 262,144 bytes, hard maximum e.g. 1 MiB).
- At startup and every interval: run the three domains independently, build the bounded snapshot, validate it locally, atomically replace the snapshot, then wait. A cycle never overlaps itself. Publisher cleanup removes temp files and does not remove the last valid snapshot on stop so staleness can be observed; systemd runtime-directory policy keeps the directory available until reboot/removal.
- No process spawning, network, Docker/tmux/SSH socket use, repository writes, or source-content reads. Logs include counts/status/truncation/sanitized failure categories only, never paths with content, raw errors containing secrets, or record payloads.
- Publisher validates its output directory before writing: absolute, existing, real non-symlink directory, owner == effective UID, mode/group matching configured mode (production `0750` + bridge group; dev `0700`), not under `/home`, not configured repo root, not `/srv/pi`. It never creates/chmods directories or repairs unsafe state.

### 3. Versioned publisher snapshot schema

Define shared strict bridge DTOs in `crates/core` (or the shared workspace crate, re-exported from core for API/UI contracts) with `schema_version: 1`, strict unknown-field rejection, and bounded strings/collections:

```text
WorkspaceMetadataFile {
  schema_version: 1,
  publisher_version: String,
  sequence: u64,                 // monotonic per publisher run
  published_at_unix_ms: u64,
  domains: {
    projects: WorkspaceDomain<ProjectDiscoverySnapshot>,
    openspec: WorkspaceDomain<OpenSpecSnapshot>,
    agents: WorkspaceDomain<AgentMonitoringSnapshot>,
  },
}
WorkspaceDomain<T> {
  status: available | partial | unavailable,
  snapshot: Option<T>,           // None only when unavailable
  error: Option<String>,         // sanitized stable reason
  truncated: bool,
}
```

- Existing domain snapshots retain their existing fields, including collection timestamp, `environment` provenance (`host`/`container`), deterministic sorting, and truncation. The publisher reuses existing snapshot DTOs so API contracts remain aligned.
- Domain partial/unavailable states are explicit: collection returning an error or no data marks `unavailable`; successful collection with bounded truncation or skipped entries marks `partial`; clean collection marks `available`. A failed domain never becomes an available empty list.
- Snapshot serialization enforces `max_file_bytes`; deterministic tail trimming removes worktree/project/OpenSpec/agent entries from a bounded domain order, sets its `truncated` and `partial` status, and leaves a valid snapshot. If even the bounded unavailable envelope cannot fit, the cycle fails and retains the previous valid snapshot.
- Publishing uses a fixed filename (`snapshot.json`), a same-directory temp file created with `O_CREAT|O_EXCL`, restrictive mode (`0640` group mode / `0600` owner-only), `fsync` of file and directory, and atomic `rename`. Only the fixed filename is readable by the collector; dot-prefixed temp files are never accepted.
- Sanitization reuses existing remote-URL/field rules and adds publisher-level restrictions: no repository file contents, env values, credentials, unsanitized URLs, prompts, transcripts, Pi config/sessions, or raw error text with sensitive values. Error reasons use stable categories/messages.

### 4. Bridge directory, group, and collector validation

Production layout:

- Bridge directory: `/run/moto-dev-center-workspace` (outside `/home`), created by the publisher unit's `RuntimeDirectory` with `RuntimeDirectoryMode=0750`, owner `moto`, group `moto-dev-center-workspace`; `RuntimeDirectoryPreserve=yes` so publisher stop leaves stale data readable until reboot/removal.
- Snapshot: `/run/moto-dev-center-workspace/snapshot.json`, mode `0640`, owner `moto`, group `moto-dev-center-workspace`.
- Collector receives supplementary group `moto-dev-center-workspace` only for read access (`ReadOnlyPaths=/run/moto-dev-center-workspace` with `ProtectHome=yes`), plus its own runtime directory. It does not receive the raw Pi agent group in production and has no repository/home bind or ACL.
- Development/tests use an owner-only temporary directory (`0700`/`0600`) or temporary group-mode fixture directory; production mode is explicit via numeric GID.

Collector bridge configuration:

- `MOTO_WORKSPACE_METADATA_DIR`: optional absolute directory; unset/blank keeps existing direct development mode.
- `MOTO_WORKSPACE_METADATA_GROUP`: optional numeric GID. If set, require directory `0750`, file `0640`, group match, non-zero owner UID matching `MOTO_WORKSPACE_METADATA_OWNER_UID`.
- `MOTO_WORKSPACE_METADATA_OWNER_UID`: required non-zero numeric UID when group mode is set; ignored/self-checked in owner-only mode.
- `MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS`: positive stale threshold (default e.g. 30s, bounded relative to collector refresh).
- `MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES`: bounded maximum read size (default e.g. 262,144 bytes, upper bound aligned with publisher).
- Startup rejects bridge mode combined with non-empty `MOTO_PROJECT_ROOTS` or `MOTO_AGENT_STATUS_DIR` to avoid ambiguous direct-vs-bridge source selection. Existing direct mode (bridge unset) keeps current behavior for development and existing tests.

Collector read path:

1. `lstat`/symlink-metadata check directory and fixed snapshot path (non-symlink real directory, regular file, `nlink == 1`, bounded size, owner/group/mode policy).
2. Open with no-follow semantics where available, read only up to the limit, and reject if too large.
3. Parse with strict schema validation (version, required fields, unknown-field rejection, timestamp sanity, field bounds); reject malformed/unsafe files without panicking.
4. Compute publisher age/freshness from `published_at_unix_ms` vs now and configured stale threshold. Valid + age <= threshold => available/fresh; valid + older => stale; missing/rejected => unavailable.
5. Produce per-domain response: existing snapshot when available/partial with data; domain status plus overall publisher status. Collector never uses paths in the snapshot to read source repositories.

### 5. Collector protocol/API additive status and cache behavior

Existing protocol methods `get_projects`, `get_openspec`, `get_agents` remain. Add additive optional `workspace_metadata: Option<WorkspaceMetadataStatus>` to the protocol `Ok` payload (and corresponding internal client result) plus additive optional field on existing API status responses (`ProjectsStatusResponse`, `OpenSpecStatusResponse`, `AgentsStatusResponse`). Direct/dev responses omit status or report no bridge, preserving existing JSON fields/behavior for tests and consumers.

`WorkspaceMetadataStatus` (shared core contract) carries at least:

- source/mode (`disabled`, `bridge`, or existing direct-development mode as distinct from bridge),
- availability (`available` / `unavailable`), freshness (`fresh` / `stale` / `unavailable`), publication timestamp/age, sequence, publisher version,
- `partial` and `truncated` flags, sanitized `error`,
- per-domain status for projects/OpenSpec/agents.

API cache behavior:

- Keep existing collector connectivity, last attempt/success, retained snapshots, error, and API freshness semantics unchanged.
- When collector returns HTTP-equivalent protocol success with a bridge status and no domain snapshot (publisher unavailable), mark collector connected true, record the status, retain any last successful domain snapshot for degradation visibility, and do not fabricate an empty snapshot. API `freshness` remains existing cache freshness; UI/API consumers use `workspace_metadata` for publisher freshness/staleness.
- When collector returns valid stale/partial/truncated data, store/return it with publisher status preserved.
- When collector is unreachable/error, existing disconnected behavior remains; cached snapshots remain with connected=false and existing freshness; last workspace status can remain visible without conflating publisher and collector state.
- Preserve `environment` from each published snapshot through collector and API; never overwrite with the API/collector environment.

### 6. Pi metadata flow through publisher

The existing `.pi/extensions/moto-agent-status.ts` remains schema v1 and opt-in project-scoped. Production prerequisites are manual:

- operator manually creates a dedicated restricted host metadata directory outside `/srv/pi` and repositories (for example an owner-only `0700` directory owned by `moto` under the user's state area, bind-mounted where Pi runs if containerized);
- participating projects include the tracked project extension and launch Pi with `MOTO_AGENT_STATUS_DIR` set to that directory;
- the publisher is configured with the same `MOTO_AGENT_STATUS_DIR` (owner-only default is sufficient because publisher runs as `moto`); the collector's `MOTO_AGENT_STATUS_DIR` and raw Pi bridge group are blank/not granted in production;
- no global Pi/Workmux configuration or host directories are created/modified automatically; documentation explains opt-in visibility limitations and multiple project usage.

Publisher reuses shared agent validation/staleness/association logic and publishes the resulting `AgentMonitoringSnapshot` in its `agents` domain. The collector returns that snapshot via the bridge; it never reads the raw directory. Existing direct development mode (`MOTO_AGENT_STATUS_DIR` on collector with no bridge) remains unchanged for local tests/workflow.

### 7. Frontend presentation

- Extend shared TypeScript API types/stores with optional `workspace_metadata` status parsing and derived UI state helper (disabled/unavailable/stale/partial/truncated/available-empty/available-data) while remaining backward-compatible with responses missing the field.
- Projects: render existing project/worktree data plus state banners/badges; only show empty state when active/fresh/available/non-partial snapshot has an empty list.
- Worktrees: implement real route backed by the projects store/projects API linked worktrees grouped by owning project, with same state/provenance handling, no placeholder/demo content.
- Agents: render published agent snapshot plus publisher status and existing integration statuses (`pi_project_status_bridge`, `workmux_native_status`), explicit opt-in visibility wording, staleness/heartbeat context, no claim of zero agents when monitoring disabled/unavailable or projects non-participating.
- OpenSpec: preserve progress/lifecycle/association view and add publisher state/truncation banners; keep strictly read-only.
- Overview: reuse existing `dashboard.ts` aggregation/layout/attention logic, update SourceStatus and summary/active-development logic to use additive workspace status and Worktrees data; keep independent loading/retry, 5-item previews, and host/container provenance labels.
- Existing demo-data policy remains: no mock/placeholder content on these pages.

### 8. Systemd and deployment integration

New unit `deploy/systemd/moto-dev-center-workspace-publisher.service`:

- `User=@PUBLISHER_USER@` (workspace owner, production `moto`), `Group=@WORKSPACE_METADATA_GROUP@` so RuntimeDirectory/files are owned by publisher + restricted bridge group.
- `ExecStart=@DEPLOY_ROOT@/current/bin/moto-workspace-publisher`, `EnvironmentFile=@ETC_DIR@/publisher.env`, `Restart=on-failure` with bounded start limit/restart delay, `TimeoutStopSec=10s`, journald logging.
- `RuntimeDirectory=moto-dev-center-workspace`, `RuntimeDirectoryMode=0750`, `RuntimeDirectoryPreserve=yes`, `UMask=0027`.
- Sandboxing: `NoNewPrivileges=yes`, `PrivateTmp=yes`, `PrivateDevices=yes`, `ProtectSystem=strict`, `ProtectHome=read-only` (publisher must read configured repos/status dir but must not write home), `InaccessiblePaths` for `/srv/pi`, `/run/user`, `/run/moto-dev-center` and private home paths `.ssh`, `.gnupg`, `.pi`, `ProtectKernel*`, `ProtectControlGroups`, `RestrictSUIDSGID`, `LockPersonality`, `RestrictRealtime`, `RestrictNamespaces`, `CapabilityBoundingSet=CAP_SETGID CAP_SETPCAP` with transient `AmbientCapabilities=CAP_SETGID CAP_SETPCAP`, `PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX` (runtime signal socketpair only; no INET). systemd `SupplementaryGroups=` is not relied upon because it extends user memberships; publisher startup under `MOTO_WORKSPACE_REQUIRE_ISOLATION=1` verifies non-root UID/primary bridge GID, clears all supplementary groups via `setgroups(0, NULL)`, drops bounding/ambient/permitted/effective/inheritable capabilities, verifies `NoNewPrivs=1`, and fails closed before reading roots or writing snapshots if isolation cannot be established. No Docker/tmux/SSH socket access.
- `[Install] WantedBy=multi-user.target` for automatic startup.

Collector template changes:

- keep `ProtectHome=yes`, `RestrictAddressFamilies=AF_UNIX`, no Docker/tmux/SSH access;
- set `SupplementaryGroups=@WORKSPACE_METADATA_GROUP@` (instead of raw agent group in production) and add `ReadOnlyPaths=/run/moto-dev-center-workspace` (bridge is outside home; collector should not write it);
- keep collector runtime directory `/run/moto-dev-center` for socket.

Deployment script/env changes:

- New deployment parameters: publisher user = human workspace user (`moto`), `WORKSPACE_METADATA_GROUP=moto-dev-center-workspace`, bridge dir `/run/moto-dev-center-workspace`, publisher env `/etc/moto-dev-center/publisher.env`, publisher unit path.
- `publisher.env`: root-owned, mode not group/world writable; default `MOTO_PROJECT_ROOTS=/home/moto/projects`, `MOTO_GITLAB_HOSTS=`, `MOTO_WORKSPACE_METADATA_DIR=/run/moto-dev-center-workspace`, `MOTO_WORKSPACE_METADATA_GROUP=<numeric bridge gid>`, `MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS=5`, `MOTO_AGENT_STATUS_DIR=` (manual opt-in), bounded discovery/OpenSpec/agent variables, logging filter.
- `collector.env`: existing secure settings remain; add `MOTO_WORKSPACE_METADATA_DIR=/run/moto-dev-center-workspace`, `MOTO_WORKSPACE_METADATA_GROUP=<gid>`, `MOTO_WORKSPACE_METADATA_OWNER_UID=<publisher uid>`, stale/max values; keep `MOTO_PROJECT_ROOTS=`, `MOTO_AGENT_STATUS_DIR=`, `MOTO_AGENT_STATUS_GROUP=`, `MOTO_DOCKER_ENABLED=false`.
- Upgrade migration: preserve existing env files/keys, but if migrating a secure legacy installation, add missing managed bridge keys (and create `publisher.env` if absent) only when safe; validate direct source keys remain blank, Docker false, publisher roots restricted to explicit production root under `/home/moto/projects`, no `/home` permission/ACL changes. If an existing env has conflicting direct-source configuration, fail validation with actionable diagnostics rather than silently choosing a source.
- Runtime dir/group provisioning/validation in deploy/status/verify: dedicated group exists, runtime dir is non-symlink `0750` owner publisher/group bridge when running, publisher unit active/enabled, collector supplementary group restricted, snapshot file mode/owner when present, `ProtectHome=yes`, collector direct vars blank.
- `package-release.sh`: accept/require `--publisher-bin`, validate non-symlink/compat, install `bin/moto-workspace-publisher` mode 0755, include in `SHA256SUMS` and release manifest component metadata (`has_workspace_publisher` / component list).
- Rollback: detect target release capability from manifest/binaries. If target has publisher: validate all three binaries, switch/restart all three units. If target is legacy without publisher: stop/disable publisher unit, switch/restart API+collector with legacy-compatible validation (collector direct vars blank, Docker false), leave new bridge env keys harmless/unused by legacy collector, and report workspace metadata unavailable/disabled; do not delete releases/data. Rollback validation failure leaves active release/services unchanged. Uninstall removes publisher unit/env/runtime bridge artifacts only via explicit deployment-owned flags; preserves repositories, home permissions, Pi data/config, DevContainers.

### 9. Compatibility and verification strategy

- Preserve existing runtime direct mode: current collector configuration without `MOTO_WORKSPACE_METADATA_DIR` behaves as before; all existing tests should continue passing with shared crate imports updated.
- New tests use only temporary dirs and sockets:
  - shared crate: relocated/expanded existing project/OpenSpec/agent tests;
  - publisher: multi-root, multi-provider, personal/company, linked worktree dedup, new repo discovery, symlink/out-of-root, bounds/truncation, sanitization/secret exclusion, atomic write/permissions/owner/group, malformed/oversized output handling, domain partial failure, interval/shutdown temp cleanup, sequence/timestamps;
  - collector bridge: missing/malformed/unknown-field/oversized/symlink/hardlink/wrong-mode/owner/group, fresh/stale/unavailable/partial/truncated, concurrent replacement, restart/recovery, direct-vs-bridge conflict rejection, bridge-unavailable system isolation, provenance preservation, Docker disabled;
  - API: additive status, existing fields, old collector fallback, publisher unavailable no false zero, stale/partial/truncated/empty distinction, collector disconnect retention, worktree passthrough, provenance;
  - frontend: Projects/Worktrees/Agents/OpenSpec/Overview states, Worktrees grouping, read-only controls, provenance, overview aggregation/no false zeros;
  - deployment scripts: `deploy-check` shell syntax plus Bun deployment tests for package manifest/publisher binary, unit rendering/sandbox validation, env validation/migration, rollback legacy/new behavior, home/ACL non-modification, Docker disabled. Tests never invoke real systemd/service changes.
- Docs updates: `docs/architecture.md` (shared crate, publisher/bridge, Pi flow, API additive status, env table), `docs/production-deployment.md` (production bridge deployment, env/unit details, rollback legacy, manual Pi prerequisites, separate native verification checklist), `README.md` commands/prerequisites.
- Justfile: existing `test`/`check` already run `cargo test --workspace` and `bun test tests`; add publisher recipe/help if useful (e.g. `just publisher`, `just test-publisher` optional) and ensure `deploy-check` covers new script tests. `just build` already builds workspace release including publisher; smoke-dev remains compatible (direct mode).
- Native-host verification is documented as a separate explicit manual procedure requiring approval; repository checks/tests/scripts never perform it, never deploy, never modify host permissions/services, and never claim production verification. Native verification covers real `/home/moto/projects` multi-project/worktrees/OpenSpec, optional opted-in Pi status directory, bridge `0750`/`0640` group permissions, collector `ProtectHome=yes` isolation, host provenance, publisher restart/stale/recovery, Docker disabled, and unchanged `/home` permissions/ACLs.

## Risks / Trade-offs

- **Shared crate extraction can disturb existing collector imports/tests** → keep public re-exports/module compatibility, move logic with existing tests, run full `just check`/`just build` after each stage, avoid behavior changes in direct mode.
- **Additive response fields could confuse existing frontend parsers or older collector responses** → make fields optional/defaulted, decode missing status as legacy/direct, preserve all existing field semantics and add explicit tests for both old and new response shapes.
- **Strict unknown-field validation can break forward-compatible snapshots** → version schema explicitly (`schema_version: 1`), reject unknown fields in v1 by contract; future schema versions require explicit publisher/collector support rather than silently extending v1.
- **Snapshot size across three domains can exceed protocol response limit** → publisher bounds total file and trims deterministically with truthful truncation/partial; collector still applies existing 64 KiB protocol tail trimming per domain response.
- **Publisher runs as the human workspace owner, so OS permissions alone can read the whole home** → run as owner with systemd `ProtectHome=read-only`, deny `.ssh`, `.gnupg`, `.pi`, `/srv/pi` and no extra groups/sockets; code scans only configured roots/status dir and never reads arbitrary files; document as accepted manual boundary and verify natively.
- **Bridge directory is under `/run` (volatile) and stale semantics depend on snapshot remaining** → preserve runtime dir on restart (`RuntimeDirectoryPreserve=yes`), write immediately on start, collector reports unavailable if directory/file missing and stale when file ages, and deployment status reports publisher/bridge state; reboot requires publisher startup (automatic) to republish.
- **Legacy rollback with new collector.env keys and new unit templates** → old collector ignores unknown bridge env keys; rollback explicitly stops/disables publisher and validates direct root/Pi settings blank and Docker false so system monitoring remains safe; document that workspace metadata is unavailable on legacy rollback.
- **Pi metadata only visible for opted-in projects** → document clearly in deployment/architecture/UI; never infer zero agents for non-participating projects; support multiple projects through shared status directory and exact path association.
- **Upgrade preserving existing env files versus enabling bridge** → perform explicit additive migration of missing bridge keys for secure installations while preserving operator keys; reject conflicting direct-source configs before switching release/services. Tests cover migration and failure cases.
- **Native-host verification cannot be proven by repository tests** → keep fixture tests strict and document separate manually approved native verification; do not claim live production verification in repository artifacts or planning.

## Migration Plan

1. Implement shared crate extraction and verify existing collector behavior/tests unchanged.
2. Add publisher crate, snapshot schema, strict bridge reader/validation, collector bridge mode, and additive core contracts; add fixture tests for all failure/state cases.
3. Extend API caches/clients/responses and frontend types/stores/pages (including Worktrees) with backward-compatible optional workspace metadata states; add API/UI tests.
4. Update Pi documentation/flow to use publisher collection without changing extension schema/global config; add multi-project fixture tests.
5. Update systemd templates, env templates, packaging/manifest/checksums, deployment install/upgrade/status/verify/rollback/uninstall scripts and `docs/production-deployment.md`; add `deploy-check` coverage.
6. Run repository quality gates (`just check`, `just build`, `just deploy-check`, `just smoke-dev`, strict OpenSpec validation). Do not deploy, modify production, create host directories, commit, push, merge, or archive.
7. After explicit separate approval, an operator may perform native-host deployment and verification using the documented manual checklist; rollback to a retained release is available (new publisher-aware or legacy isolated system-only), and no migration deletes repositories, worktrees, Pi data, releases, or changes `/home` permissions/ACLs.

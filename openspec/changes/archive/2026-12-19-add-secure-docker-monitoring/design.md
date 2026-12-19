# Design

## Context

See `proposal.md` - Why. The current repository has an opt-in native-host Docker inventory in `crates/collector/src/docker.rs` using fixed Docker API v1.41 GET operations, bounded response sizes/timeouts/concurrency, allowlisted projection, and mock Unix-socket tests. `crates/core` owns the `ContainerSnapshot`/`ContainerRecord`/statistics contracts and protocol v1; `crates/api` caches `get_containers` snapshots independently; the Containers page and Overview dashboard render them. Production deployment currently disables Docker everywhere (`MOTO_DOCKER_ENABLED=false`) and grants no Docker socket/group access to the API, collector, or workspace publisher.

The workspace metadata change established the reusable pattern for production isolation: a dedicated unprivileged service owns a sensitive collection boundary and writes a strict versioned snapshot atomically into an out-of-home `0750` runtime directory; the collector reads the `0640` snapshot through a dedicated read-only bridge group with strict schema/permission validation, while the API only reads collector responses. This change applies the same one-way bridge pattern to Docker metadata, but the Docker publisher's socket privilege cannot be made unprivileged: Docker socket access remains root-equivalent. The design therefore minimizes exposure and separates the privileged publisher from every other service, while keeping the feature disabled unless an operator explicitly accepts the residual risk.

## Goals / Non-Goals

**Goals:**

- Make the dedicated Docker metadata publisher the sole production service with Docker socket access, with a minimal fixed read-only API surface and no generic proxy/gateway.
- Reuse the existing container snapshot contracts, protocol method, API endpoint/cache, and Containers dashboard pattern while adding ports, counts, and additive bridge freshness/partial state.
- Keep the Docker bridge, workspace bridge, collector socket, and Pi bridge independent in directories, groups, accounts, units, and failure behavior.
- Keep default production installation/upgrade/packaging/verification completely Docker-disabled and make activation an explicit, auditable, reversible operator action.
- Preserve development direct Docker mode and existing tests, and provide fixture/mock coverage plus deployment/rollback/isolation tests.

**Non-Goals:**

- Eliminating Docker's root-equivalent socket privilege; this is impossible while monitoring the host daemon through its socket. Residual risk is documented and explicitly accepted.
- Container control, exec, logs, environment/label/mount/secret access, arbitrary Docker API proxying, TCP/TLS Docker endpoints, or a remotely callable gateway.
- Docker CLI execution, shell/process spawning, general network access, or changes to the host Docker daemon/group/socket configuration.
- Granting Docker access to the API, collector, workspace publisher, workspace owner, or DevContainer.
- Historical metrics, alerting, persistence beyond the latest snapshot, or automatic production deployment/activation.

## Decisions

### 1. Dedicated publisher binary/service and shared fixed Docker client

Add a dedicated internal library crate (for example `crates/docker` / `moto-dev-center-docker`) containing the fixed read-only Docker API client, allowlisted projection/statistics logic, Docker bridge DTO helpers/validation, and atomic bridge writer/reader. Move or re-export the existing fixed Docker client/projection implementation from `crates/collector/src/docker.rs` into this shared crate so collector, publisher, and tests use one implementation without coupling the publisher to the collector or workspace publisher.

Add `crates/docker-publisher` producing `moto-docker-publisher`, depending only on the shared Docker crate, `moto-dev-center-core`, and local runtime libraries. The publisher runs as a dedicated system service account (`moto-dev-center-docker-publisher`) with primary group `moto-dev-center-docker` and systemd-only supplementary access to the host `docker` group. It has no shell/login/home and no access to repositories, `/srv/pi`, the collector socket, or the workspace bridge.

Alternatives considered:

- Extending `moto-workspace-publisher` with Docker access: rejected. The workspace publisher must retain its zero-Docker isolation, workspace-owner identity, and group-clearing startup; combining roles would grant the workspace publisher Docker privilege and violate the existing security boundary.
- Adding Docker access to `moto-collector`: rejected. The collector must remain free of Docker socket/group privilege and home access; production already explicitly separates it.
- A generic Docker socket proxy/HTTP gateway: rejected. It adds a listening/forwarding surface and exposes arbitrary Docker API operations, weakening the fixed allowlist and creating a remotely callable privilege boundary.

### 2. Fixed, bounded read-only Docker collection in the publisher

Reuse the existing Docker API v1.41 allowlist and hardening:

1. `GET /v1.41/_ping`
2. `GET /v1.41/containers/json?all=1`
3. `GET /v1.41/containers/{validated-id}/json` (project only bounded state/health/start timing)
4. `GET /v1.41/containers/{validated-id}/stats?stream=false&one-shot=true` (running containers only)

Add container port projection from the list response: allow only container port number, transport protocol (`tcp`/`udp`/`sctp`), and optional published host port; discard host bind IP/address, labels, environment, mounts, and all unknown/raw fields. Deduplicate, sort deterministically, and bound port entries per container (for example 32), marking truncation if clipped. Continue the existing bounded limits: positive bounded publish interval (for example 1-300 s, default 5 s), total collection deadline (default 750 ms, max 1500 ms), 1 MiB per response body, 100 containers, four concurrent inspect/stats requests, and deterministic tail trimming to the configured snapshot byte limit.

Preserve existing CPU/memory math and per-container unavailability semantics. The publisher writes a valid unavailable snapshot with a sanitized reason when Docker ping/list fails; individual inspect/stats/port failures only degrade that container/field. Successful later cycles replace prior failure state. No overlapping cycles; graceful SIGINT/SIGTERM stops scheduling and cleans temp files without deleting the last valid snapshot so staleness remains observable.

### 3. Strict versioned Docker snapshot and dedicated bridge

Add a Docker metadata bridge separate from the workspace bridge:

- Production directory `/run/moto-dev-center-docker`, owner `moto-dev-center-docker-publisher`, group `moto-dev-center-docker`, mode `0750`, non-symlink, outside `/home`, repositories, and `/srv/pi`.
- Fixed snapshot filename `snapshot.json`, regular non-symlink non-hard-linked `0640` file; development/test owner-only mode `0700`/`0600`.
- Publisher-only write; collector-only read through `moto-dev-center-docker` supplementary group and `ReadOnlyPaths=/run/moto-dev-center-docker`; API and workspace publisher have no access.
- Atomic publication: fixed filename, same-directory `O_CREAT|O_EXCL` temp regular file with restrictive mode, `fsync`, atomic `rename`, directory `fsync`, cleanup of temp on failure. Refuse unsafe/missing/relative/symlinked directory, wrong owner/group/mode, inside home/repository, or `/srv/pi`; never create or repair the directory or permissions.

Define a strict schema-v1 `DockerMetadataFile` in `crates/core` (or shared Docker crate re-exported from core) with `deny_unknown_fields` and validation:

```text
DockerMetadataFile {
  schema_version: 1,
  publisher_version: String,        // bounded, non-empty, no control chars
  sequence: u64,                    // > 0, monotonic per publisher run
  published_at_unix_ms: u64,
  collected_at_unix_ms: u64,
  environment: host | container,    // publisher provenance preserved
  docker: { status, reason },       // available | unavailable | unsupported/disabled as applicable
  containers: [ContainerRecord],    // allowlisted, sorted, bounded, including ports
  running_count: u32,               // derived from published bounded containers
  stopped_count: u32,               // derived from published bounded containers
  partial: bool,                    // optional work/ports/inspect/stats incomplete
  truncated: bool,                  // bounded inventory/trim occurred
}
```

Counts are derived from the final bounded container list so validator consistency checks cannot be bypassed; when `truncated` is true consumers label them as collected lower bounds. Validate schema version, timestamps/order sanity, size, IDs, field lengths, enum values, port bounds, metric consistency, and count consistency. Collector bridge reads bound file size, `lstat`/no-follow checks, owner/group/mode/nlink, strict JSON/unknown-field rejection, and timestamp/count validation; malformed/missing/unsafe input becomes unavailable with a sanitized reason, never empty successful data. Concurrent rename yields a complete old/new file or sanitized unavailable result.

Implement Docker bridge helpers separately from `crates/workspace/src/bridge.rs` so the existing workspace bridge and Pi monitoring remain unchanged; consider extracting only pure generic helpers if they can preserve all workspace tests exactly. This limits regression risk to the new bridge.

### 4. Collector bridge-source mode and additive status

Extend collector Docker configuration with explicit bridge settings: `MOTO_DOCKER_METADATA_DIR`, `MOTO_DOCKER_METADATA_GROUP`, `MOTO_DOCKER_METADATA_OWNER_UID`, `MOTO_DOCKER_METADATA_STALE_AFTER_SECS`, `MOTO_DOCKER_METADATA_MAX_FILE_BYTES`. When bridge mode is set:

- collector container requests read only the validated bridge snapshot; no Docker socket is constructed or opened;
- `MOTO_DOCKER_ENABLED=true` combined with bridge mode is rejected at startup as ambiguous; production deployment also rejects direct `MOTO_DOCKER_ENABLED=true` always;
- bridge missing/rejected -> `ContainerSnapshot` reports Docker unavailable, empty inventory, sanitized bridge-unavailable reason, plus additive bridge metadata status (`source: bridge`, `freshness: unavailable`, error);
- valid snapshot -> preserve publisher `environment`, `collected_at_unix_ms`, containers/ports/counts/truncation/partial and Docker daemon status; compute bridge freshness from publisher `published_at_unix_ms` and stale threshold:
  - fresh -> serve inventory/state with fresh bridge status;
  - stale -> preserve last validated inventory/daemon state but report `freshness: stale` and age, never live;
  - daemon-unavailable snapshot -> preserve Docker `unavailable` + sanitized daemon reason with fresh/stale publisher age as applicable;
- collector protocol still trims container lists to the existing 65,536-byte protocol limit; when it trims, recompute returned counts/truncation consistently.

Direct development mode (bridge unset, `MOTO_DOCKER_ENABLED=true`, host provenance) retains current behavior and direct tests. Add additive optional `docker_metadata: Option<DockerMetadataStatus>` to protocol `Ok` and `ContainersStatusResponse` (like workspace metadata): `source` (`disabled`/`direct_development`/`bridge`), `freshness` (`fresh`/`stale`/`unavailable`), `published_at_unix_ms`, `snapshot_age_seconds`, `sequence`, `publisher_version`, `partial`, `truncated`, sanitized `error`. Older collectors omit it and API/frontend remain compatible without inventing values.

Additive core contract changes:

- `ContainerPort { container_port, protocol, host_port: Option<u16> }` and `ContainerRecord.ports: Option<Vec<ContainerPort>>` (older collectors omit -> UI "not reported").
- `ContainerSnapshot.running_count: Option<u32>` and `stopped_count: Option<u32>` (older collectors omit -> UI "not reported"; new snapshots always set).
- Use serde defaults/skip-none so existing tests/fixtures and protocol JSON remain backward-compatible. API cache stores additive status alongside snapshot; cache freshness remains API receive-time freshness.

### 5. API, Overview, and Containers dashboard updates

`crates/api` container client/cache accepts optional `docker_metadata` from the protocol response and preserves it in `ContainersStatusResponse`; collector failures still retain cached snapshot/status and mark collector disconnected. Existing endpoints/caches remain independent.

Frontend `infrastructure.ts` strictly reconstructs optional ports, counts, and `docker_metadata`; it drops unknown fields and never accepts bind addresses. `containers/+page.svelte` adds:

- explicit running/stopped counts (labeled lower bound when truncated, unavailable/not reported for legacy data);
- per-container port/protocol/published-host-port display without bind addresses;
- bridge source/freshness/age/stale/partial/unavailable notices separate from collector connectivity and API cache freshness, retaining stale inventory clearly marked;
- existing disabled/unsupported/unavailable/empty/freshness/provenance/truncation states and Refresh/Retry-only controls.

Overview container summary uses explicit counts when provided (falling back to deriving from legacy containers with truncation labeling) and surfaces stale/partial bridge state truthfully. Existing pages/navigation/themes and workspace/Pi UI states remain unchanged.

### 6. Production systemd isolation and deployment lifecycle

New unit `deploy/systemd/moto-dev-center-docker-publisher.service`:

- `User=@DOCKER_PUBLISHER_USER@`, `Group=@DOCKER_BRIDGE_GROUP@`, `SupplementaryGroups=docker` (only this unit; dedicated system user has no inherited human groups and no other supplementary memberships), `ExecStart=.../bin/moto-docker-publisher`, root-owned `EnvironmentFile=.../docker-publisher.env`.
- `RuntimeDirectory=moto-dev-center-docker`, `RuntimeDirectoryMode=0750`, `RuntimeDirectoryPreserve=yes`, `UMask=0027`; `NoNewPrivileges=yes`, `PrivateTmp=yes`, `PrivateDevices=yes`, `ProtectSystem=strict`, `ProtectHome=yes`, `InaccessiblePaths` for `/srv/pi`, `/run/user`, `/run/moto-dev-center`, `/run/moto-dev-center-workspace`, `ReadWritePaths=/run/moto-dev-center-docker`, `PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX`, `ProtectKernel*`, `ProtectControlGroups`, `ProtectHostname`, `RestrictSUIDSGID`, `LockPersonality`, `RestrictRealtime`, `RestrictNamespaces`, `CapabilityBoundingSet=`, `AmbientCapabilities=`, `SystemCallArchitectures=native`.
- Docker socket path remains fixed `/var/run/docker.sock`; no socket mount or TCP endpoint. The unit's Docker group access is the documented root-equivalent exception. Startup verifies non-root, expected primary bridge GID, only expected supplementary group (Docker), zero capabilities/no-new-privileges when required; logs counts/states/truncation/sanitized errors only, never container names/images/env/labels/mounts/raw responses.
- Bounded restart policy, graceful stop, journald logging, `[Install] WantedBy=multi-user.target`; unit is disabled/inactive unless explicitly activated.

Deployment assets:

- Add `docker-publisher.env.example`, package `bin/moto-docker-publisher` in `SHA256SUMS`/manifest, compatibility check it when present; new releases require it, legacy releases without it are rollback-only.
- Add `DOCKER_PUBLISHER_USER=moto-dev-center-docker-publisher`, `DOCKER_BRIDGE_GROUP=moto-dev-center-docker`, `DOCKER_BRIDGE_DIR=/run/moto-dev-center-docker`, `DOCKER_PUBLISHER_ENV=/etc/moto-dev-center/docker-publisher.env`, `UNIT_DOCKER_PUBLISHER`.
- Default install/upgrade creates/validates deployment-owned unit/config/account/group plumbing as appropriate but does not enable/start publisher, does not configure collector Docker bridge, keeps `MOTO_DOCKER_ENABLED=false`, and grants no service process Docker group access. Collector unit rendering conditionally includes `SupplementaryGroups` Docker bridge group + `ReadOnlyPaths=/run/moto-dev-center-docker` only on explicit activation; workspace bridge group remains separate.
- Replace rejected `--enable-docker` behavior with explicit `configure --enable-docker-monitoring --accept-docker-socket-risk` (both required; plain or missing-risk invocation rejects) and `configure --disable-docker-monitoring`. Activation validates fixed paths/modes/groups, writes/updates root-owned publisher env and collector bridge env/unit fragment, ensures publisher account/group/bridge dir, enables/starts publisher, reloads/restarts collector, preserves workspace/Pi config and all unrelated host state. Disablement stops/disables publisher, removes collector Docker bridge unit/env additions (resetting to `MOTO_DOCKER_ENABLED=false`), leaves workspace/Pi intact.
- Validation/status/verify report disabled vs enabled, publisher service state, bridge permissions/owner/group, snapshot freshness, unit sandbox directives, and that only publisher has Docker privilege. Add/verify a live isolation probe helper analogous to `verify-publisher-isolation.sh`: dedicated UID/primary bridge GID/supplementary groups exactly Docker only/zero caps/NoNewPrivs, publisher mount namespace denies home/workspace/collector paths, and API/collector/workspace publisher probes deny Docker socket access. Verification is read-only and fails closed on missing evidence.
- Rollback handles releases with or without publisher: target has publisher -> validate/restart as applicable preserving explicit disabled/enabled state; target lacks publisher -> disable/stop Docker publisher and remove collector bridge additions safely before/while switching, ensuring collector has direct Docker disabled and reports Docker disabled/unavailable, preserving system/workspace monitoring. Rollback validation failure leaves active release/units/services unchanged. Uninstall follows existing deployment-owned artifact flags: stops/disables/removes Docker publisher unit by default like other deployment units, removes env/runtime/accounts only when explicitly selected, preserves repositories/home/Pi/workspace bridge/DevContainers/host Docker daemon/unrelated services.
- Tests use `MOTO_DEPLOY_TEST_NONROOT_ROOT` temporary fixtures and fake systemctl/systemd verifier, never real host services/Docker. Cover default disabled, explicit activation requires risk acceptance, disablement, invalid config rejection, collector direct Docker rejection, group/unit isolation, package manifest/checksum/compat, rollback with/without publisher, rollback atomic failure, uninstall preservation, and isolation verifier fixture behavior.

### 7. Documentation and verification strategy

Update `docs/production-deployment.md`, `docs/architecture.md`, `README.md`, and `AGENTS.md` during implementation to document the dedicated publisher/bridge architecture, default-disabled production behavior, explicit operator activation/disable/rollback steps, systemd/unit permissions, environment variables, and residual root-equivalent Docker socket risk plus rejected alternatives. Existing historical verification records remain historical; no planning/automation artifact claims native Docker monitoring was verified or enabled. Native-host activation and verification remain a separate explicitly approved manual operator procedure after implementation.

Fixture/mock test coverage:

- shared Docker crate: existing direct client/projection tests plus ports/counts/limits/schema validation/atomic bridge/permission/unsafe path cases;
- publisher: mock Docker Unix socket asserting exact allowlisted GET sequence, rich decoy secrets/env/labels/mounts/bind IP exclusion, bounded frequency/timeout/size/concurrency, ports/counts, daemon unavailable/partial/recovery, atomic publication, temp cleanup, graceful shutdown;
- collector bridge: missing/malformed/unknown-field/oversized/symlink/hardlink/wrong owner/group/mode, fresh/stale/partial/truncated/daemon-unavailable/recovery/concurrent replacement, direct-vs-bridge conflict rejection, no socket I/O in bridge mode, provenance preservation, workspace bridge/Pi/system isolation;
- API/frontend: additive fields and legacy compatibility, cache freshness vs bridge freshness, stale/partial/error states, sensitive-field/bind-address exclusion, counts/ports rendering, read-only controls, Overview summary;
- deployment: package/checksum/compat, unit/env rendering and isolation, default-disabled install/upgrade, explicit activation/risk gate, disablement, rollback/uninstall, fixture verifier.

## Risks / Trade-offs

- **Docker socket access is root-equivalent and cannot be sandboxed away** -> Dedicated service account/unit, fixed read-only allowlist, minimized data, no shell/network/workspace access, default disabled, explicit risk acceptance, documented residual impact; compromise still threatens host Docker daemon/host and this limitation is stated plainly.
- **Dedicated publisher becomes a sensitive target** -> Harden unit with strict sandbox, private devices/tmp/network, `ProtectHome=yes`, inaccessible workspace/collector paths, empty caps/no-new-privs, bounded inputs/timeouts/cycles, minimal logs, fixture secret-exclusion tests, and read-only isolation verification.
- **Systemd `SupplementaryGroups=` semantics** -> Unlike the human-owned workspace publisher, the Docker publisher is a dedicated system account with no inherited user groups; still verify live process group/capability state and fail closed on unexpected groups or missing evidence.
- **Docker socket access under `ProtectSystem=strict`/`PrivateNetwork=yes`** -> Unix filesystem socket connect does not require write mount access or INET; verify on manual native deployment with the documented sandbox and fallback to minimal documented unit adjustments if platform behavior requires, never weakening home/group isolation.
- **Stale or partial bridge data misread as live** -> Separate additive bridge freshness/age/partial status from API receive-time freshness; UI shows stale badge and preserves last inventory only as stale; missing/malformed bridge is unavailable, never empty; daemon unavailable remains distinct.
- **Snapshot/schema drift or oversized snapshots** -> Versioned strict schema with unknown-field rejection, bounded read/write sizes, deterministic publisher trimming and collector protocol trimming with recomputed counts/truncation, concurrent rename safety.
- **Additive contract compatibility** -> New ports/counts/status fields are optional/defaulted; older collectors omit them and frontend labels them unavailable; existing protocol method/endpoints/pages stay compatible.
- **Deployment complexity could accidentally grant Docker access** -> Default disabled; explicit two-flag risk acceptance; validation/verification reject collector direct Docker, API/workspace publisher Docker access, unsafe bridge/unit state; fixture tests cover rollback/uninstall and preserve workspace/Pi; rollback to legacy releases disables publisher safely.
- **Native behavior cannot be proven by repository fixtures** -> Keep mock/fixture tests strict and require separate manual operator verification before claiming native activation; never deploy or modify Docker from repository automation.

## Migration Plan

1. Extract/share the fixed Docker client, projection, and statistics code while preserving existing collector development behavior and tests.
2. Add additive core contracts (ports, optional counts, Docker metadata status), strict schema/bridge helpers, and the new publisher crate/service binary; keep all production paths disabled by default.
3. Add collector bridge-source mode/validation, protocol additive status, API cache/response support, and frontend/Containers/Overview presentation; verify existing workspace/Pi/API behavior remains unchanged.
4. Update packaging, systemd unit templates, deployment scripts/configuration/verification/rollback/uninstall and fixture tests; update documentation and workspace verification commands.
5. Run repository quality gates (formatting, lint, workspace tests, frontend tests/checks, build, deployment fixture tests, strict OpenSpec validation) without deploying, modifying Docker, or modifying host permissions.
6. After explicit separate operator approval, document and perform manual native activation/verification using the approved risk acceptance; rollback operational path is `configure --disable-docker-monitoring` (stop/disable publisher, revert collector bridge to disabled) or release rollback with automatic publisher disablement when the target release lacks it. No step deletes repositories, worktrees, Pi data, workspace bridge artifacts, releases without explicit flags, or changes host Docker configuration.

# Tasks

## 1. Shared Docker contracts and reusable read-only client

- [x] 1.1 Add `ContainerPort`/protocol and optional port/count fields plus strict `DockerMetadataFile` and additive `DockerMetadataStatus` contracts to `crates/core`; verify serialization/deserialization tests preserve legacy fixtures missing the new optional fields and reject unknown schema fields.
- [x] 1.2 Extract the fixed Docker v1.41 client, allowlisted projection, and statistics logic into a shared internal crate used by collector and publisher while preserving collector re-exports and existing direct-mode tests; verify mock-socket tests still assert only ping/list/inspect/stats GET operations and no sensitive data.
- [x] 1.3 Extend list/inspect projection with bounded deduplicated port number/protocol/published-host-port entries, derived running/stopped counts, partial/truncation tracking, and host bind-address removal; verify unit tests cover ports, counts, truncation, mixed states, and decoy bind-address/environment/labels/mounts exclusion.
- [x] 1.4 Document the additive container contracts, port/count limits, and schema-v1 Docker metadata fields in `docs/architecture.md`; verify documentation matches the implemented fields and states that older collectors omit additive values without fabrication.

## 2. Docker metadata publisher and restricted bridge

- [x] 2.1 Implement Docker bridge validation and atomic publication primitives (absolute real non-symlink directory outside `/home`/repositories, `0750`/`0700` directory and `0640`/`0600` file rules, no hard links, bounded read/write, strict schema/timestamp/count/port validation, same-directory temp create-new + fsync + rename + dir fsync); verify fixture tests cover missing/malformed/unknown-field/oversized/symlink/hard-link/wrong owner/group/mode and concurrent replacement.
- [x] 2.2 Create `crates/docker-publisher` producing `moto-docker-publisher` with validated configuration for fixed socket path, bridge directory/group, bounded publish interval, timeout, shared-service mappings, and snapshot size plus graceful SIGINT/SIGTERM shutdown; verify config/lifecycle tests reject invalid/conflicting values and show no overlapping cycles or leftover temp files.
- [x] 2.3 Implement publisher collection cycles against the fixed Docker API allowlist with bounded frequency/time/body/concurrency/container counts, port/count/statistics projection, deterministic trimming, sanitized unavailable/partial/recovery states, and minimized journald logs; verify mock Unix-socket tests cover allowlisted requests, daemon unavailable/malformed/timeout/oversize, per-container failures/recovery, rich secret exclusion, and atomic snapshot replacement.
- [x] 2.4 Enforce publisher startup isolation checks (non-root, expected primary bridge group, only expected supplementary Docker group, zero capabilities/no-new-privileges when required) and reject unsafe bridge directories without creating or repairing them; verify fixture/process tests fail closed before any snapshot write when isolation or directory checks fail.
- [x] 2.5 Document the publisher binary, configuration, fixed operations, root-equivalent Docker privilege, and bridge snapshot format in `docs/architecture.md` and `README.md`; verify documented defaults keep Docker disabled and do not claim production activation or native verification.

## 3. Collector bridge-source mode and protocol

- [x] 3.1 Add collector configuration for `MOTO_DOCKER_METADATA_DIR`, group, owner UID, stale threshold, and max file bytes; reject bridge mode combined with `MOTO_DOCKER_ENABLED=true`, preserve default disabled and direct development mode, and verify config tests cover conflicts/defaults/bounds.
- [x] 3.2 Implement collector bridge consumption returning validated `ContainerSnapshot` plus additive `docker_metadata` source/freshness/age/sequence/version/partial/truncated/error status, preserving publisher provenance, daemon-unavailable/partial state, stale inventory labeling, missing/malformed unavailable state, and recovery without restart; verify no socket I/O occurs in bridge mode with mock/absence tests.
- [x] 3.3 Extend protocol `get_containers` response additively with optional `docker_metadata` and ensure collector protocol trimming recomputes returned counts/truncation within the 65,536-byte bound and remains compatible with older collectors/responses; verify protocol tests cover old/new JSON shapes, bounds, and truncation.
- [x] 3.4 Add collector bridge fixture tests for fresh, stale, missing, malformed, unknown-field, oversized, symlink, hard-link, wrong-permission, partial/truncated, concurrent replacement, recovery, provenance, direct-vs-bridge conflict, and isolation from host system, workspace bridge, and Pi responses; verify all tests use temporary fixtures only.
- [x] 3.5 Update the collector configuration/behavior section of `docs/architecture.md`; verify documented bridge mode states that production collector never opens the Docker socket and that bridge failures do not affect other collection domains.

## 4. API and dashboard integration

- [x] 4.1 Extend the API collector client, container cache, and `ContainersStatusResponse` to preserve optional `docker_metadata` and additive ports/counts while keeping collector connectivity/API cache freshness separate from bridge freshness; verify API tests cover fresh/stale/partial/daemon-unavailable/missing bridge, disconnected retention, older collector compatibility, and sensitive-field exclusion.
- [x] 4.2 Update `web/src/lib/infrastructure.ts` strict parsers/types for optional ports, counts, and Docker bridge metadata and ensure unknown fields/bind addresses are discarded; verify frontend parser tests cover valid states, legacy missing fields, malformed values, and sensitive-field exclusion.
- [x] 4.3 Update the Containers page to display ports, explicit running/stopped counts (lower-bound labeling when truncated), source/freshness/age, stale/partial/daemon-unavailable/unavailable/disabled states, and legacy not-reported labels while retaining only Refresh/Retry controls; verify page tests and static checks pass.
- [x] 4.4 Update the Overview container summary to prefer explicit running/stopped counts with truthful legacy fallback/truncation labeling and bridge stale/partial visibility; verify `tests/dashboard-overview.test.ts` covers host/container provenance, stale/partial, truncated, and no fabricated zeros.
- [x] 4.5 Document additive API fields, bridge freshness vs API cache freshness, and dashboard visibility in `docs/architecture.md` and `README.md`; verify docs match tested behavior and preserve existing workspace/Pi dashboard behavior.

## 5. Packaging, systemd, and deployment lifecycle

- [x] 5.1 Add `deploy/systemd/moto-dev-center-docker-publisher.service` and `docker-publisher.env.example` with dedicated account/group placeholders, Docker bridge runtime directory/mode, conditional collector Docker bridge group/read-only path support, and full sandboxing (`ProtectHome=yes`, `ProtectSystem=strict`, `PrivateNetwork`, `RestrictAddressFamilies=AF_UNIX`, empty capabilities, `NoNewPrivileges=yes`, inaccessible workspace/collector/Pi paths); verify deployment asset tests check isolation directives and preserve existing unit isolation.
- [x] 5.2 Update `package-release.sh` to require/package `bin/moto-docker-publisher`, include it in `SHA256SUMS` and release manifest metadata, check non-symlink/root ownership/compatibility, and allow legacy release validation only for rollback; verify packaging fixture tests cover success and rejection cases.
- [x] 5.3 Implement explicit `configure --enable-docker-monitoring --accept-docker-socket-risk` and `--disable-docker-monitoring` in `deploy-production.sh` with validation of fixed socket/bridge paths, groups, account, unit/env ownership, collector bridge env/read group, no API/workspace publisher Docker access, and preservation of workspace/Pi settings; verify tests cover default-disabled install/upgrade, missing risk-flag rejection, activation, disablement, and rejection of direct collector Docker enablement.
- [x] 5.4 Extend status/verify and add a read-only Docker publisher isolation verifier (analogous to `verify-publisher-isolation.sh`) checking dedicated UID/primary bridge/supplementary Docker group/zero caps/NoNewPrivs, publisher namespace denial of home/workspace/collector paths, and API/collector/workspace-publisher Docker socket denial; verify fixture tests cover passing and fail-closed cases.
- [x] 5.5 Update rollback and uninstall for releases with and without `moto-docker-publisher`, including stopping/disabling publisher and removing collector Docker bridge additions on legacy rollback, rollback failure atomicity, and explicit deployment-owned cleanup flags preserving repositories/home/Pi/workspace bridge/DevContainers/host Docker/unrelated services; verify fixture tests cover both rollback directions and uninstall preservation.
- [x] 5.6 Update `docs/production-deployment.md`, `README.md`, and `AGENTS.md` with default-disabled activation, explicit risk acceptance and residual root-equivalent risk, rejected alternatives, systemd/bridge permissions, status/verification, rollback/uninstall, and separate manual native verification requirements; verify documentation does not claim native Docker monitoring activation/verification was performed.

## 6. Integration verification

- [x] 6.1 Run `just check`, `just build`, `just deploy-check`, and `openspec validate add-secure-docker-monitoring --strict`; verify all pass and no test invokes real Docker, systemd, sudo, host permissions, or production deployment.
- [x] 6.2 Run `just smoke-dev` and verify `/api/health` returns HTTP 200, the Containers endpoint remains truthful with Docker disabled/default behavior, and no stray processes or listeners remain.
- [x] 6.3 Review the complete diff against the proposal/specs for fixed read-only Docker allowlist, no generic proxy/gateway, no Docker privilege for API/collector/workspace publisher, strict snapshot validation/atomic permissions, preserved workspace metadata bridge and Pi monitoring, and additive backward compatibility; resolve any findings and rerun affected checks.

## Workflow follow-up

- [x] Manual native-host Docker monitoring activation and verification after separate explicit operator approval (not executed by repository automation).

- After explicit operator approval only, perform manual native-host Docker monitoring activation and verification following `docs/production-deployment.md`; repository automation never performs this step.
- Archive this OpenSpec change only after implementation review and required verification are complete.

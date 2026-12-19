# Design

## Context

See `proposal.md` for motivation and the capability specs for behavior. The secure deployment is implemented and manually deployed on the native Arch host as a system-monitoring-only service:

- Verified release `0.1.0-a4e1c45` installed successfully and passed native Arch host validation on Arch Linux with systemd 262 and glibc 2.44.
- Native production deployment completed with root-owned release files, separate hardened API/collector systemd services and service users, runtime directory `0750` and restricted `/run/moto-dev-center` socket `0660`, API bound to `127.0.0.1:3000`, journald logging, and no project-root, Pi-bridge, Docker, or home-ACL provisioning.
- Unauthorized local socket/runtime-directory access was denied; native host metrics and dashboard verified with disabled project/Pi/Docker states; graceful shutdown/restart verified; collector disconnection reported stale at 31 seconds and automatically recovered to connected/fresh; API/collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer.
- Tailscale Serve HTTPS manual verification passed for tailnet-only access; the API binds loopback only and Funnel/public listeners are prohibited. The dashboard was verified inaccessible with Tailscale disconnected; no independent external-network access test was performed or is claimed.
- Native host journald lifecycle logs and partial metric handling were also verified.
- The system-monitoring-only deployment remains running; direct repository/workspace metadata access is not enabled and is deferred to `add-workspace-metadata-bridge`.

The existing codebase still contains development collectors for projects, OpenSpec, restricted Pi metadata, and opt-in Docker inventory. The secure production deployment intentionally does not enable direct project/Pi/Docker integrations because filesystem/ACL access exposes repository `.git` metadata, source files, credentials, and agent metadata through existing modes and would require per-repository ACL provisioning. Those capabilities remain hidden behind explicit configuration and disabled by default; documentation for this change must not present direct repository ACL/bind provisioning as an approved production path.

## Goals / Non-Goals

**Goals:**

- Keep the verified production system-monitoring-only deployment secure and reproducible: root-owned releases, separate unprivileged API/collector services, restricted socket, loopback API + Tailscale HTTPS, valid systemd configuration, transactional installation, verification, and rollback.
- Preserve read-only system metrics, freshness/disconnection semantics, native host provenance, and truthful disabled/unavailable states for project/agent/Docker integrations.
- Record only verified native deployment results and leave unverified checks unchecked.
- Record future workspace integration requirements for `add-workspace-metadata-bridge` without implementing or enabling it here.

**Non-Goals:**

- Direct repository discovery/access from the production collector, per-repository ACL provisioning, home-directory permission changes, or enabling project/Pi metadata integrations in this change.
- Implementing `add-workspace-metadata-bridge`; its extraction/metadata boundary, transport, schema, and host provisioning are designed in that separate change.
- Docker socket/group access, container control, authentication/RBAC, public exposure, or automatic deployment.
- Changing the running production deployment, host permissions, services, or repository contents as part of this revision.

## Decisions

### 1. Release packaging and transactional installation

- Keep `/opt/moto-dev-center/releases/<version>-<short-sha>` root-owned directories plus atomic `current` symlink. Packaging rejects symlinks, validates binaries/checksums, includes `release.json` in `SHA256SUMS`, and records compatibility metadata.
- Installer supports `--source-root` to stage a packaged artifact root into root-owned staging, validates checksums/compatibility/root ownership, then activates transactionally. On fresh hosts `systemd-analyze verify` runs after `current` activation using the real ExecStart paths, with diagnostics/warnings unsuppressed; any failure rolls back symlink, newly staged release, env/unit files, runtime dir, and newly created users/groups. `--no-start` skips all `systemctl` reload/enable/start calls.
- Rollback validates and re-points `current` to a retained compatible release; it does not silently downgrade units/env/ACLs/Tailscale policy.

### 2. Same-origin SPA/API and loopback boundary

- API optionally serves the static SPA with `index.html` fallback when `MOTO_DEV_CENTER_STATIC_DIR` is set; `/api` routes take precedence and unknown `/api` paths return JSON 404. Startup rejects symlinks/traversal in static trees and rejects non-loopback bind hosts when `MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true`.
- Production API binds `127.0.0.1:3000`; Tailscale Serve provides HTTPS to loopback only. No public listener, Funnel, port forwarding, Node runtime, or CORS requirement is introduced.

### 3. Hardened systemd services and secure socket

- Two services with dedicated system users/groups; collector primary group is the restricted socket group, API is its only supplementary member; collector has supplementary `moto-dev-center-agent-status` group created as service plumbing even though the Pi bridge remains disabled.
- systemd 262 compatibility: start-limit directives live in `[Unit]`; `RuntimeDirectory=moto-dev-center` uses `RuntimeDirectoryMode=0750` and inherits ownership from `User=/Group=` (no unsupported `RuntimeDirectoryGroup`).
- Collector production socket mode uses `/run/moto-dev-center` (`0750`), owner collector, restricted group, socket `0660` applied/verified after directory checks with unit `UMask=0077`; development default remains `/tmp` + `0600`.
- Both services use `NoNewPrivileges`, `PrivateTmp`, `ProtectSystem=strict`, `ProtectHome=yes` (base), journald logging, bounded restarts, graceful stop timeouts, restricted address families, and no Docker socket/group access.

### 4. System-monitoring-only isolation and deferred workspace metadata bridge

- Initial/current production collector env leaves `MOTO_PROJECT_ROOTS`, `MOTO_AGENT_STATUS_DIR`, and `MOTO_AGENT_STATUS_GROUP` blank and `MOTO_DOCKER_ENABLED=false`. Base unit uses `ProtectHome=yes`, so the collector reads fixed system sources only (`/proc`, `/sys/class/thermal`, configured mounts) and has no repository, credential, or agent transcript access.
- Deployment procedures do not provision project ACLs, bind mounts for repositories, Pi bridge directories, Docker access, or `/home` permission changes. Existing helper/configure options for project/bundle opt-in are not part of this change's approved production scope and must not be enabled for workspace metadata.
- **Deferred to `add-workspace-metadata-bridge`:** design and implement a separate read-only metadata bridge/integration that satisfies: discover all Git repositories under `/home/moto/projects`; include linked Git worktrees automatically; support GitHub and GitLab; unify personal and company projects in one dashboard with no separate project environments or access categories; publish Git, Worktree, OpenSpec, and Pi agent metadata; avoid per-repository ACL provisioning; keep the production collector isolated from source code, credentials, and agent transcripts; preserve read-only monitoring and freshness reporting. The future change must design how metadata is extracted without granting the production collector direct repository/agent filesystem access, and must verify effective access/isolation on the native host.

### 5. Docker and Pi bridge remain disabled

- Docker monitoring stays disabled and production units have no Docker socket/group membership. Any future isolated Docker metrics gateway requires a separate approved change.
- Pi agent bridge remains disabled in production. Existing optional group-restricted bridge permission validation remains development-side code; the future workspace metadata bridge owns production Pi metadata publishing without exposing credentials/transcripts.

### 6. Deployment operations and verification

- Provide install/upgrade/status/verify/rollback/uninstall scripts with preflight validation, symlink/path safety, loopback enforcement, system-only config checks, and explicit rollback/uninstall boundaries. Verified host results: native Arch installation/validation for `0.1.0-a4e1c45` on Arch Linux/systemd 262/glibc 2.44, root-owned assets and separate service users, `0750` runtime/`0660` socket, loopback `127.0.0.1:3000`, denied local socket/directory access, verified native host metrics/dashboard with disabled project/Pi/Docker states, Tailscale Serve HTTPS tailnet-only, graceful shutdown/restart, collector stale at 31 seconds and recovery, and reboot enablement/start with API health and Tailscale restored without the DevContainer. No independent external-network access test was performed or is claimed.
- All in-scope verification is complete, including journald lifecycle logs, native partial metric handling, and dashboard inaccessibility with Tailscale disconnected; no independent external-network access test was performed or is claimed. Deferred tasks are documented separately in `deferred.md`: workspace metadata/Pi publishing belongs to `add-workspace-metadata-bridge`; isolated native-host Docker monitoring requires a separate approved change and remains disabled.

## Risks / Trade-offs

- **Direct repository metadata access leaks source/credentials** → not enabled in production; deferred to `add-workspace-metadata-bridge` with explicit isolation requirements and no per-repository ACL provisioning.
- **System-only deployment lacks project/workspace visibility** → accepted current scope; system monitoring, host provenance, and truthful disabled integration states are available while workspace bridge is designed separately.
- **Future metadata bridge could reintroduce over-broad access** → future change must prove collector isolation from source code, credentials, and transcripts, avoid per-repo ACLs, and verify effective access before deployment.
- **Deployment script mistakes or sysv/systemd drift** → transactional install, explicit fail-closed path/config checks, systemd-analyze verification with visible output, rollback/uninstall preserving repos/DevContainers; manual host prerequisites remain documented.
- **Tailnet policy is the sole access boundary** → restricted ACL example and verification; no public/Funnel exposure; no repository credentials stored.
- **Docker privilege** → remains disabled with no socket/group grants; any future isolated gateway requires explicit separate approval.

## Migration Plan

1. Keep the verified system-monitoring-only production deployment running with current release/units/config; do not enable project roots, Pi bridge, Docker, or host ACL changes.
2. Do not modify the running deployment as part of this revision; in-scope verification is complete and deferred tasks are documented separately in `deferred.md` for future changes.
3. Plan/implement `add-workspace-metadata-bridge` separately for unified GitHub/GitLab project/worktree/OpenSpec/Pi metadata without direct collector repository access or per-repository ACLs.
4. Rollback release switch remains `deploy-production.sh rollback --release 0.1.0-a4e1c45 [--no-start]`; initial-install rollback remains `uninstall` (or explicit purge/account flags only after review).

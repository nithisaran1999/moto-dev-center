# Proposal

## Why

Moto Dev Center now has a verified, persistent production deployment on the native Arch host: the system-monitoring-only collector and API run as hardened systemd services behind loopback-only HTTPS via Tailscale Serve, with root-owned versioned releases and restricted Unix socket access. Direct repository/workspace metadata collection would expose source trees, credentials, and agent data through shared filesystem permissions and would require per-repository ACL provisioning; that integration is deferred to a separate `add-workspace-metadata-bridge` change so the current production deployment remains securely system-monitoring-only.

## What Changes

- Add versioned, root-owned production releases of the existing API/collector binaries and static SvelteKit SPA, with Arch host compatibility validation, transactional installation, atomic release switching, and rollback.
- Serve the static SPA and `/api` from one origin on loopback only, with SPA `index.html` fallback, JSON 404 for unknown `/api` paths, and no Node.js production runtime.
- Add hardened systemd services for separate API and collector users, automatic startup/restart, graceful shutdown, journald logging, fixed systemd 262 directives, and runtime directory ownership derived from the service user/group.
- Add explicit production Unix socket configuration (`/run/moto-dev-center`, `0750` directory, `0660` socket, dedicated restricted group) while preserving the `0600` development default.
- Keep the produced initial deployment system-monitoring-only: project roots and Pi agent bridge remain unconfigured, Docker remains disabled, the collector runs with `ProtectHome=yes`, and deployment does not modify `/home` permissions or ACLs.
- Bind the API to loopback only and document/verify Tailscale Serve HTTPS exposure with a restricted tailnet policy, explicitly prohibiting public listeners, Funnel, and port forwarding.
- Keep Docker monitoring disabled by default and prohibit Docker socket access or `docker` group membership for both production services; document privilege risks and defer any isolated integration to a separate approved change.
- Provide validated install/upgrade/status/verify/rollback/uninstall procedures that preserve repositories, DevContainers, and `/srv/pi`, record only verified host deployment results, and leave unverified checks unchecked.
- Defer all direct repository/workspace metadata access, per-repository ACL provisioning, and production workspace/Pi metadata publishing to `add-workspace-metadata-bridge`; record its future requirements without implementing it here.

## Capabilities

### New Capabilities

- `production-packaging`: Versioned root-owned releases, static SPA/API same-origin serving, Arch host binary compatibility verification, transactional fresh-host installation, and rollback.
- `systemd-services`: Separate hardened API and collector systemd services, dedicated users, boot/restart/graceful-shutdown behavior, valid systemd 262 directives, and journald logging.
- `secure-socket-access`: Restricted `/run` runtime directory, dedicated communication group, `0750`/`0660` production socket security, preserved `0600` development default, and local access rejection.
- `production-collector-isolation`: System-monitoring-only production collector profile with no direct project/Pi/Docker access, no home permission/ACL changes, and explicit deferral of workspace metadata integration.
- `private-network-access`: Loopback-only API binding, Tailscale Serve HTTPS access, restricted tailnet policy, and prohibition of public exposure.
- `production-docker-isolation`: Production service Docker privilege isolation, disabled default, and documented evaluation/approval requirements for any separately isolated integration.
- `deployment-operations`: Validated, reproducible install/upgrade/status/verify/rollback/uninstall procedures that preserve existing repositories and DevContainers and avoid destructive cleanup.

### Modified Capabilities

- `host-collector`: Unix domain socket lifecycle gains explicit opt-in production group/mode configuration while retaining secure development defaults.
- `agent-monitoring`: Adds explicit validation for the optional production group-restricted agent bridge mode; production deployment keeps the bridge disabled.
- `pi-agent-status-bridge`: Adds an explicit opt-in group-based bridge directory/file mode for a separate collector service user while preserving owner-only defaults; production deployment keeps the bridge disabled.

## Impact

- Affects `crates/api` (static asset serving, loopback-required configuration, version fast path), `crates/collector` (production socket access validation, system-only running configuration), `.pi/extensions/moto-agent-status.ts` (optional group bridge validation retained but disabled in production), `deploy/` (systemd units, release/deployment scripts, Tailscale policy example), tests, `README.md`, `AGENTS.md`, `docs/architecture.md`, and `docs/production-deployment.md`.
- Verified native deployment result: release `0.1.0-a4e1c45` installed successfully and was validated on the native Arch host (Arch Linux, systemd 262, glibc 2.44); root-owned release assets and separate service users; runtime directory `0750` and collector socket `0660`; API bound to `127.0.0.1:3000`; unauthorized local socket/directory access denied; native host metrics/dashboard verified with project/Pi/Docker disabled; Tailscale Serve HTTPS configured tailnet-only; graceful shutdown/restart verified; collector disconnection/stale at 31 seconds and automatic recovery to connected/fresh; API/collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer; native host journald lifecycle logs, partial metric handling, and dashboard inaccessibility with Tailscale disconnected were verified. No independent external-network access test was performed or is claimed. All in-scope verification is complete, and deferred tasks are documented separately in `deferred.md`.
- Deferred to future `add-workspace-metadata-bridge`: discover all Git repositories under `/home/moto/projects`, include linked worktrees automatically, support GitHub and GitLab, unify personal and company projects in one dashboard with no separate project environments or access categories, publish Git/Worktree/OpenSpec/Pi agent metadata, avoid per-repository ACL provisioning, keep the production collector isolated from source code/credentials/agent transcripts, and preserve read-only monitoring and freshness reporting; production Pi metadata publishing is deferred there as well. Any isolated native-host Docker monitoring is deferred to a separate approved future change and remains disabled.
- No database, message broker, reverse proxy runtime, Node.js production runtime, or new host packages are added. Manual host prerequisites remain systemd, compatible Arch binaries, Tailscale HTTPS/policy, and explicit operator approval for any future workspace metadata bridge.

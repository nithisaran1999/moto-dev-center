# Tasks

## 1. Production packaging and same-origin serving

- [x] 1.1 Add optional `MOTO_DEV_CENTER_STATIC_DIR` configuration (absolute path, validated, recursive symlink rejection) and serve static SPA with `index.html` fallback while keeping `/api` responses and unknown `/api` JSON 404 separate; verify tests cover routes, missing/invalid dirs, traversal, and symlink rejection.
- [x] 1.2 Add non-mutating `--version` fast paths to both binaries without starting listeners or reading host data; verify commands/tests.
- [x] 1.3 Create release packaging under `deploy/` for versioned root-owned releases, checksums including `release.json`, atomic `current` symlink, and retained rollback releases; verify with temporary roots.
- [x] 1.4 Implement host binary-compatibility verification with unprivileged `--version` execution when root, safe checksum paths, symlink rejection, and Arch rebuild fallback documentation; verify compatible/incompatible fixtures.
- [x] 1.5 Document packaging, compatibility, rollback, and source-root installation; verify commands match scripts.

## 2. Secure Unix socket access

- [x] 2.1 Extend collector socket configuration with explicit production group/mode settings (`0660` with group; default `0600`) and validation rejecting unknown groups, invalid modes, symlinked/missing/unsafe directories; verify tests.
- [x] 2.2 Implement production socket creation/ownership verification, stale-socket safety, shutdown cleanup, and no world-accessible window with unit `UMask=0077`; verify tests.
- [x] 2.3 Document `/run/moto-dev-center`, restricted group membership, socket modes, development default preservation, and local verification commands.

## 3. Production collector isolation and deferred workspace integration

- [x] 3.1 Ensure production installation defaults to system-monitoring-only (project roots and Pi bridge blank, Docker disabled, `ProtectHome=yes`, no `/home` permission/ACL changes); verify deployment tests assert defaults even when shell env requests integrations.
- [x] 3.2 Document and enforce that this change does not provision direct repository access or per-repository ACLs; direct workspace metadata collection is deferred to `add-workspace-metadata-bridge`; verify docs/tests do not present direct opt-in as approved production scope and keep Docker/Pi bridge disabled.

## 4. Systemd services and private network access

- [x] 4.1 Create hardened unit templates/env files for separate API and collector services with dedicated users/groups, boot enablement metadata, bounded restart, graceful stop, journald logging, `RuntimeDirectory` ownership/mode, read-only filesystem hardening, and no Docker privileges; verify unit assertions and `systemd-analyze verify`.
- [x] 4.2 Fix native systemd 262 compatibility: start-limit directives in `[Unit]`, remove unsupported `RuntimeDirectoryGroup`, enforce loopback/static validation, and verify rendered units transactionally after release activation with unsuppressed diagnostics and rollback on failure; verify regression tests.
- [x] 4.3 Add Tailscale Serve HTTPS documentation and restricted tailnet policy example with verification steps for Serve status, HTTPS access, loopback-only listener, and Funnel disabled; verify assets contain no credentials/keys and no script enables Funnel/public listeners/port forwarding.
- [x] 4.4 Update architecture/operator documentation for service roles, hardening, journald, boot/restart/graceful shutdown, deployment validation/transactional install, and tailnet policy.

## 5. Production Docker isolation

- [x] 5.1 Ensure production units/environment default Docker monitoring disabled and grant neither service Docker socket/group membership; verify inspection checks fail if Docker privilege or enabled gateway is introduced.
- [x] 5.2 Document Docker privilege/approval risks and prohibited DevContainer/API socket mounts; verify no gateway/unit is installed/enabled by this deployment.

## 6. Deployment operations

- [x] 6.1 Implement explicit root-invoked `validate`, `install`, `upgrade`, `status`, `verify`, `rollback`, `uninstall`, and system-only source-root staging with transactional fresh-host install/rollback and preservation of repositories/DevContainers/`/srv/pi`/home; verify temporary-root fixture tests.
- [x] 6.2 Implement read-only `status`/`verify` reporting release/units/loopback/socket/runtime/groups/Docker isolation/Tailscale/service connectivity and system-only integration states; verify status/validate/dry-run and failure-diagnostic fixtures without host mutation.
- [x] 6.3 Document reproducible install/upgrade/status/verify/rollback/uninstall and fresh-host sequence (`--source-root`, `--no-start`) including host prerequisites, verified results, and no direct workspace ACL provisioning; verify commands match scripts.
- [x] 6.4 Add `just deploy-check` and keep existing recipes/behavior; verify `just --list` and non-mutating checks succeed.

## 7. Automated integration and quality gates

- [x] 7.1 Run `just check` and verify formatting, clippy, Rust/frontend tests, and deployment fixtures pass with no host modification.
- [x] 7.2 Run `just build` and verify release binaries, static SPA build, packaging, same-origin tests, and `just smoke-dev` pass without leaving processes/listeners.
- [x] 7.3 Review assets/tests for no secrets/credentials, no Docker socket/group grants, no Tailscale Funnel/public bind, no automatic host/repo mutation, and no commit/push/deploy actions.

## 8. Manual native-host verification (record only verified results; keep unverified unchecked)

- [x] 8.1 Native Arch host release validation passed for release `0.1.0-a4e1c45`; installation succeeded on Arch Linux with systemd 262 and glibc 2.44.
- [x] 8.2 Native production deployment of the system-monitoring-only release completed and is running securely: root-owned release assets, separate hardened API/collector service users and units, `/run/moto-dev-center` runtime directory `0750`, collector socket `0660`, API bound to `127.0.0.1:3000`, and Docker/project/Pi integrations disabled with no `/home` permission/ACL provisioning.
- [x] 8.3 Tailscale Serve HTTPS manual verification passed for tailnet-only access; no Funnel/public exposure was enabled.
- [x] 8.4 Verify reboot persistence, service enablement after reboot, and graceful stop/restart behavior on the native host: graceful service shutdown and restart verified; API and collector enabled and started after reboot; API health and Tailscale Serve restored after reboot without starting the DevContainer.
- [x] 8.5 Native host journald lifecycle logs verified for startup, stop, and restart.
- [x] 8.6 Verify unauthorized local socket/directory access rejection on the native host: unrelated local socket and runtime-directory access denied; API listener bound only to loopback `127.0.0.1:3000`; Tailscale Serve configured tailnet-only with Funnel/public listeners/port forwarding prohibited.
- [x] 8.7 Dashboard verified inaccessible with Tailscale disconnected. No independent external-network access test beyond this was performed or is claimed.
- [x] 8.8 Verify native host system-monitoring-only API/dashboard behavior: host provenance, native host metrics/temperature/availability, project/Pi/Docker disabled states, collector disconnection and stale state at 31 seconds, and automatic recovery to connected/fresh.
- [x] 8.9 Native host partial metric handling verified.

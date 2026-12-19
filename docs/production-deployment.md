# Production deployment

Moto Dev Center production runs natively on the Arch Linux host as two hardened systemd services, independent of the development container. The API and collector remain separate unprivileged processes; the API serves both the static SvelteKit SPA and `/api` on loopback, and Tailscale Serve provides tailnet-only HTTPS. All deployment procedures in this repository are explicit operator actions: repository checks and tests never install packages, change host permissions, enable services, configure Tailscale, or deploy.

## Verified production status

Recorded verified results for the current production deployment:

- Release `0.1.0-a4e1c45` installed successfully and passed native Arch host release validation.
- Native host environment: Arch Linux, systemd 262, glibc 2.44.
- Release assets are root-owned and API/collector run as separate service users.
- The system-monitoring-only production deployment completed on the native Arch host and is running securely: separate hardened API/collector units, `/run/moto-dev-center` runtime directory `0750`, collector socket `0660`, API bound to `127.0.0.1:3000`, and no project/Pi/Docker or `/home` ACL provisioning.
- Unauthorized local socket and runtime-directory access was denied.
- Native host metrics and the system-monitoring-only dashboard were verified with host provenance, including disabled project/Pi/Docker states.
- Tailscale Serve HTTPS is configured as tailnet-only; the public network/Funnel exposure path is prohibited.
- Graceful service shutdown and restart were verified.
- Native host journald lifecycle logs were verified for startup, stop, and restart.
- Collector disconnection reported stale state at 31 seconds, followed by automatic recovery to connected/fresh.
- Native host partial metric handling was verified.
- The dashboard was verified inaccessible with Tailscale disconnected.
- API and collector are enabled and started after reboot; API health and Tailscale Serve were restored after reboot without starting the DevContainer.
- No independent external-network access test was performed or is claimed. Loopback-only binding, denied local socket/directory access, tailnet-only Tailscale Serve configuration, and dashboard inaccessibility with Tailscale disconnected are recorded; public network access was not independently tested from an external network.

Do not modify or restart the running production deployment as part of workspace integration planning. All in-scope host verification is complete; deferred future changes are documented below and in the archived change's `deferred.md`.

## Current production scope: system monitoring only

The active production deployment is deliberately **system-monitoring-only**:

- Collector environment has `MOTO_PROJECT_ROOTS=`, `MOTO_AGENT_STATUS_DIR=`, and `MOTO_AGENT_STATUS_GROUP=` blank, and `MOTO_DOCKER_ENABLED=false`, regardless of shell environment values on install.
- The collector base unit uses `ProtectHome=yes` and does not expose repositories, credentials, Pi sessions, or arbitrary home paths. Installation does not create or modify `/home` permissions or ACLs.
- Host identity, CPU/load/temperature, memory/swap, and configured system mount metrics are collected with native host provenance. Project discovery and Pi agent monitoring report disabled/unavailable; Docker reports disabled.
- Docker socket/group access is never granted to API or collector. The Pi agent bridge remains disabled.

## Future changes and deferred integrations

Project discovery, the Pi agent bridge, and Docker monitoring remain disabled in the current production deployment. Deferred integrations are recorded under future changes:

### `add-workspace-metadata-bridge` (deferred)

Direct repository/workspace access is **not part of this secure deployment**. It is deferred to a separate `add-workspace-metadata-bridge` change. Do not enable project-root ACLs/binds or Pi agent workspace access in the running production deployment for this change.

Reason: POSIX ACLs and directory traversal are additive and cannot make existing group/other-readable files unreadable. Granting access to user repositories exposes source files, `.env`/key/credential files, `.git` objects/history/remote configuration, and agent metadata, and requires ongoing per-repository provisioning. The current deployment therefore keeps the collector isolated from source code, credentials, and agent transcripts.

Future `add-workspace-metadata-bridge` requirements:

- discover all Git repositories under `/home/moto/projects`;
- include linked Git worktrees automatically;
- support both GitHub and GitLab projects;
- unify personal and company projects in one dashboard with no separate project environments or access categories;
- publish Git, Worktree, OpenSpec, and Pi agent metadata;
- avoid per-repository ACL provisioning;
- keep the production collector isolated from source code, credentials, and agent transcripts;
- preserve read-only monitoring and freshness reporting.

Existing development-side helper scripts for optional metadata permissions/bind previews are not approved production provisioning steps for this scope; do not run them against the production service to enable workspace discovery. The new bridge change must design and verify its own least-privilege metadata boundary and native host validation before any workspace integration is enabled.

### Separate approved Docker monitoring change (deferred)

Native-host Docker monitoring remains disabled (`MOTO_DOCKER_ENABLED=false`) with no Docker socket/group access for either production service. Any future isolated Docker metrics gateway requires a separate explicitly approved change and native-host isolation verification before enabling.

### Production Pi metadata bridge (deferred)

The production Pi agent status bridge remains disabled. The future `add-workspace-metadata-bridge` owns production Pi metadata publishing without exposing credentials, prompts, transcripts, or model output; the current deployment keeps `MOTO_AGENT_STATUS_DIR` and `MOTO_AGENT_STATUS_GROUP` blank.

## Host prerequisites (manual)

- Arch Linux host with systemd and an enabled boot target.
- Tailscale installed, logged in, MagicDNS/HTTPS enabled, and manually configured with Serve HTTPS to loopback; repository scripts do not log in to Tailscale or configure ACLs.
- `bash`, `coreutils` (`sha256sum`, `stat`, `install`), `util-linux`/`shadow` tools (`useradd`, `groupadd`, `usermod`, `getent`), `readelf`/`binutils`, and `ldd` for release compatibility checks.
- `curl` and `iproute2` (`ss`) for production verification.
- Rust toolchain on the host only if the compatibility gate requires a manual host rebuild from the locked source. The repository never installs host packages.
- No repository/workspace ACL grant or `/home` permission change is a prerequisite for the current system-monitoring-only deployment.

## Release packaging and compatibility

Releases are root-owned, versioned directories under `/opt/moto-dev-center/releases/<version>-<short-sha>` with `bin/moto-dev-center-api`, `bin/moto-collector`, `share/web/`, `README.md`, `SHA256SUMS` (including `release.json`), and `release.json`. Packaging rejects symlinks, unsafe roots, and missing compatibility metadata; validation checks checksum paths, root ownership, group/world writability, and binary compatibility. `/opt/moto-dev-center/current` is an atomically switched relative symlink constrained to `releases/`.

Non-privileged packaging example (after `just build`):

```bash
deploy/scripts/package-release.sh \
  --output-root "$PWD/target/production-release" \
  --api-bin target/release/moto-dev-center-api \
  --collector-bin target/release/moto-collector \
  --static-dir web/build \
  --version 0.1.0 \
  --git-commit "$(git rev-parse --short HEAD)" \
  --activate
```

When validation runs as root, binary `--version` self-checks execute unprivileged (`runuser`/`setpriv`) rather than as root. If DevContainer-built binaries fail Arch compatibility, rebuild the locked source manually on Arch with the host Rust toolchain. Release name retention supports rollback without deleting earlier releases.

## systemd services

Templates live in `deploy/systemd/`:

- `moto-dev-center-collector.service` — runs `moto-collector` as `moto-dev-center-collector` (primary group `moto-dev-center-collector`, supplementary bridge group `moto-dev-center-agent-status`), with `RuntimeDirectory=moto-dev-center` (owned by `User=`/`Group=`, mode `0750`; no unsupported `RuntimeDirectoryGroup`), start-limit directives in `[Unit]`, journald logging, bounded restart, graceful stop timeout, `ProtectSystem=strict`, `ProtectHome=yes`, `InaccessiblePaths` for user `.ssh`/`.pi`/`.gnupg` and `/srv/pi`, `RestrictAddressFamilies=AF_UNIX`, and no Docker socket/group access.
- `moto-dev-center-api.service` — runs `moto-dev-center-api` as `moto-dev-center-api` with supplementary socket group `moto-dev-center-collector`, journald logging, bounded restart, `ProtectSystem=strict`, `ProtectHome=yes`, loopback-only env configuration, and no Docker access. `Wants=`/`After=` order it after the collector without making API availability depend on collector health.

Both units use `[Install] WantedBy=multi-user.target`. Environment files are root-owned `/etc/moto-dev-center/api.env` and `collector.env` (templates `deploy/systemd/*.env.example`). Install preserves existing env files on upgrade.

## Unix socket security

Development defaults are preserved: `MOTO_COLLECTOR_SOCKET` defaults to `/tmp/moto-dev-center-collector.sock` with mode `0600`. Production configures:

- `MOTO_COLLECTOR_SOCKET=/run/moto-dev-center/collector.sock`
- `MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector` (collector primary, API supplementary only)
- `MOTO_COLLECTOR_SOCKET_MODE=0660`

The collector validates that the runtime directory is a real `0750` directory owned by the collector user/group and that the process can access the group before binding. Unit `UMask=0077` plus protected directory permissions ensure no world-accessible window; ownership/mode are applied and verified. Unrelated local users cannot traverse `/run/moto-dev-center` or connect to the socket. Development mode remains `0600`.

## Private network access (Tailscale Serve)

The production API binds only to loopback (`MOTO_DEV_CENTER_HOST=127.0.0.1`, `MOTO_DEV_CENTER_PORT=3000`, `MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true`) and serves the static SPA and API from one origin. Static trees are validated against symlinks/traversal; unknown `/api` routes remain JSON 404.

Tailscale Serve provides HTTPS termination to loopback; restricted tailnet policy example is `deploy/tailscale/acl-example.hujson`. Never enable Tailscale Funnel, a public listener/reverse proxy, or port forwarding. Tailnet policy is the access boundary; no application auth is added by this change.

## Docker monitoring security

Docker monitoring is disabled (`MOTO_DOCKER_ENABLED=false`); production units grant no Docker socket access or `docker` group membership. `/var/run/docker.sock` is never mounted into the API/collector/DevContainer. Docker socket access is root-equivalent and any optional isolated Docker metrics gateway requires a separate explicitly approved change; none is installed or enabled.

## Deployment operations

All host-mutating actions require root and explicit operator invocation; `--dry-run` previews validation/planned actions without changes. Validation runs before service changes and aborts on incompatible release, non-loopback API host, unsafe socket/bridge settings, missing required host paths, or Docker policy violations. Release staging/activation, env/account setup, and `systemd-analyze verify` run transactionally after release activation with diagnostics/warnings visible; failures roll back symlink, newly staged release, env/unit files, runtime dir, and newly created accounts/groups. `--no-start` skips all `systemctl` reload/enable/start calls.

```bash
# Validate current/requested release and installed/planned configuration (read-only)
deploy/scripts/deploy-production.sh validate --release 0.1.0-a4e1c45

# Install release, service accounts/groups, runtime directory, env files, units, enable/start
sudo deploy/scripts/deploy-production.sh install --release <name> [--no-start]

# Install a packaged artifact root into /opt/moto-dev-center without starting services
sudo env MOTO_HUMAN_USER=moto deploy/scripts/deploy-production.sh install \
  --source-root target/production-release --release 0.1.0-a4e1c45 --no-start

# Upgrade atomically to a new validated release (preserves existing env files)
sudo deploy/scripts/deploy-production.sh upgrade --release <new-name>

# Status and security/health verification (read-only, may inspect live services)
deploy/scripts/deploy-production.sh status
sudo deploy/scripts/deploy-production.sh verify

# Roll back to retained compatible release (previous newest by default, or --release)
sudo deploy/scripts/deploy-production.sh rollback [--release <old-name>] [--no-start]

# Uninstall: stops/disables and removes deployment units only by default
sudo deploy/scripts/deploy-production.sh uninstall [--purge-release-root] [--remove-accounts]
```

Install/upgrade create deployment-owned service accounts/groups (`moto-dev-center-api`, `moto-dev-center-collector` socket group, `moto-dev-center-agent-status` bridge group—even though the Pi bridge is disabled—and service users), `/run/moto-dev-center`, `/etc/moto-dev-center`, and units. They never install packages, modify global Workmux/Pi configuration, alter Tailscale, grant Docker access, or change repository/home permissions. Rollback switches/revalidates binaries/static assets and restarts services; it does not downgrade unit templates/env/Tailscale policy. Uninstall preserves releases/env/accounts/Tailscale/DevContainers/repositories unless explicit flags remove deployment-owned release/accounts.

## Verification status

Verified locally by repository quality gates: `just check`, `just build`, `just deploy-check`, `openspec validate add-secure-deployment --strict`.

Verified manually on the native Arch host: release `0.1.0-a4e1c45` installation/validation on Arch Linux with systemd 262 and glibc 2.44; root-owned release assets and separate service users; runtime directory `0750` and collector socket `0660`; API bound to `127.0.0.1:3000`; denied unauthorized local socket/directory access; native host metrics and dashboard with project/Pi/Docker disabled; Tailscale Serve HTTPS configured tailnet-only; graceful shutdown/restart and journald lifecycle logs; collector disconnection and stale state at 31 seconds with automatic recovery to connected/fresh; native partial metric handling; dashboard inaccessible with Tailscale disconnected; API/collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer. No independent external-network access test was performed or is claimed.

All in-scope native-host verification for `add-secure-deployment` is complete.

Deferred tasks are documented separately in the archived change's `deferred.md`: `add-workspace-metadata-bridge` owns workspace metadata discovery (all Git repositories under `/home/moto/projects`, linked worktrees, GitHub/GitLab unification, OpenSpec/Pi metadata, no per-repository ACLs, collector isolation) and production Pi metadata publishing without credentials/transcripts; a separate approved change owns any isolated native-host Docker monitoring. All three integrations (project discovery, Pi bridge, Docker monitoring) remain disabled and are not enabled by this change.

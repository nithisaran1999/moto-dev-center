# Production deployment

Moto Dev Center production runs natively on the Arch Linux host as three hardened systemd services (API, collector, and workspace publisher), independent of the development container. The API, collector, and publisher remain separate unprivileged processes; the API serves both the static SvelteKit SPA and `/api` on loopback, and Tailscale Serve provides tailnet-only HTTPS. All deployment procedures in this repository are explicit operator actions: repository checks and tests never install packages, change host permissions, enable services, configure Tailscale, or deploy.

## Verified production status

Recorded verified results for the current production deployment:

- Release `0.1.0-586e48b` was upgraded successfully on the native Arch host from retained `0.1.0-a4e1c45`; previous releases remain retained for rollback.
- API, collector, and workspace publisher services are active and enabled.
- Native host environment retains the prior verified baseline: Arch Linux, systemd 262, glibc 2.44, root-owned release assets, separate unprivileged service users, loopback-only API binding, tailnet-only Tailscale Serve HTTPS, `/run/moto-dev-center` runtime directory `0750`, collector socket `0660`, denied unauthorized local socket/directory access, native host system metrics/provenance, and prior legacy reboot verification without claiming a new reboot test for this release.
- Workspace publisher native isolation and Docker socket denial passed: effective UID `1000`, dedicated primary bridge GID `964`, empty supplementary `Groups`, all capability sets zero (`CapInh`/`CapPrm`/`CapEff`/`CapBnd`/`CapAmb`), `NoNewPrivs=1`, and Docker socket access denied under publisher credentials and mount namespace by the production verifier.
- Workspace bridge directory `/run/moto-dev-center-workspace` is mode `0750`; `snapshot.json` is mode `0640` with group `moto-dev-center-workspace`.
- Real publisher discovery found 7 GitHub/GitLab projects and 15 linked worktrees under the configured production project root `/home/moto/projects`.
- All workspace domains (projects, OpenSpec, and agents) are available, fresh, and not truncated.
- Collector isolation is retained: `ProtectHome=yes`, direct `MOTO_PROJECT_ROOTS=`, `MOTO_AGENT_STATUS_DIR=`, and `MOTO_AGENT_STATUS_GROUP=` blank, read-only bridge group access only, and `MOTO_DOCKER_ENABLED=false`. Docker monitoring remains disabled and neither API nor collector receives Docker socket/group access.
- Pi agent monitoring is active through the opt-in host directory `/home/moto/.local/state/moto-dev-center/agent-status` (mounted into the DevContainer at `/run/moto-dev-center/agent-status`) with two real participating agents; Idle -> Working -> Idle lifecycle passed and Pi metadata files verified mode `0600`. Collector still never reads the raw Pi directory or home paths.
- Publisher staleness was verified at 32 seconds after stopping the publisher, followed by automatic recovery to fresh after restart.
- No `/home` permission or ACL changes were made for this deployment and no per-repository ACL provisioning was used.
- No new reboot test was performed for release `0.1.0-586e48b`; the publisher unit is enabled for boot persistence, and reboot verification remains that recorded for the earlier retained deployment. No native rollback test was performed during this final verification; rollback behavior is covered by deployment tests and retained release `0.1.0-a4e1c45`.
- No independent external-network access test was performed or is claimed. Loopback-only binding, denied local socket/directory access, tailnet-only Tailscale Serve configuration, and dashboard inaccessibility with Tailscale disconnected remain recorded from native verification.

Repository automation still never modifies production, installs host packages, changes host permissions/ACLs, configures Tailscale, or deploys automatically.

## Current production scope: isolated workspace metadata bridge

The active production deployment publishes workspace metadata through the isolated bridge while keeping the production collector isolated from repositories and home directories:

- The workspace publisher runs as the workspace owner (`moto`), reads only explicit project root `/home/moto/projects` and the manually opted-in Pi status directory `/home/moto/.local/state/moto-dev-center/agent-status`, enforces startup supplementary-group/capability/no-new-privileges isolation, and writes bounded schema-v1 snapshots to `/run/moto-dev-center-workspace` (`0750` directory, `0640` snapshot, group `moto-dev-center-workspace`).
- Collector environment keeps `MOTO_PROJECT_ROOTS=`, `MOTO_AGENT_STATUS_DIR=`, and `MOTO_AGENT_STATUS_GROUP=` blank, uses validated bridge mode (`MOTO_WORKSPACE_METADATA_DIR=/run/moto-dev-center-workspace`), retains `ProtectHome=yes`, reads only validated bridge snapshots, and keeps `MOTO_DOCKER_ENABLED=false`. No repository, home, or raw Pi directory mount/ACL is granted to the collector.
- Pi metadata is opt-in per participating project via the tracked project-scoped extension; only opted-in sessions are visible and non-participating projects are not claimed to have zero agents. No global Pi or Workmux configuration was changed.
- Docker monitoring remains disabled and deferred to a separate explicitly approved change; no Docker socket/group access is granted to API, collector, or publisher.

## Deferred integrations

### Separate approved Docker monitoring change (deferred)

Native-host Docker monitoring remains disabled (`MOTO_DOCKER_ENABLED=false`) with no Docker socket/group access for any production service. Any future isolated Docker metrics gateway requires a separate explicitly approved change and native-host isolation verification before enabling.

## Host prerequisites (manual)

- Arch Linux host with systemd and an enabled boot target.
- Tailscale installed, logged in, MagicDNS/HTTPS enabled, and manually configured with Serve HTTPS to loopback; repository scripts do not log in to Tailscale or configure ACLs.
- `bash`, `coreutils` (`sha256sum`, `stat`, `install`), `util-linux`/`shadow` tools (`useradd`, `groupadd`, `usermod`, `getent`), `readelf`/`binutils`, and `ldd` for release compatibility checks.
- `curl` and `iproute2` (`ss`) for production verification.
- Rust toolchain on the host only if the compatibility gate requires a manual host rebuild from the locked source. The repository never installs host packages.
- No repository/workspace ACL grant or `/home` permission change is a prerequisite for the current workspace metadata bridge deployment.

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
- `moto-dev-center-workspace-publisher.service` — runs `moto-workspace-publisher` as the unprivileged workspace owner (`moto`) with primary group `moto-dev-center-workspace`. systemd `SupplementaryGroups=` is not used because it extends rather than removes the human user's supplementary group memberships (for example Docker); instead the unit grants only transient `CAP_SETGID CAP_SETPCAP` with `NoNewPrivileges=yes` and `Environment=MOTO_WORKSPACE_REQUIRE_ISOLATION=1`. Before reading project roots or writing snapshots the publisher verifies non-root UID and primary bridge GID, clears all supplementary groups with `setgroups(0, NULL)`, drops `CAP_SETGID`/`CAP_SETPCAP` from the bounding set, clears ambient/permitted/effective/inheritable capabilities, sets and verifies no-new-privileges, and exits non-zero without writing a snapshot if any required isolation step fails. The unit also has `RuntimeDirectory=moto-dev-center-workspace` (`0750`, preserved on stop), `ProtectSystem=strict`, `ProtectHome=read-only`, `ReadOnlyPaths=<owner>/projects`, inaccessible `.ssh`/`.pi`/`.gnupg`/`/srv/pi`/`/run/user`/`/run/moto-dev-center`, `PrivateNetwork=yes`, `PrivateTmp=yes`, `RestrictAddressFamilies=AF_UNIX`, journald logging, bounded restart and graceful shutdown. Collector template in this release has `ProtectHome=yes`, `SupplementaryGroups=moto-dev-center-workspace`, read-only `/run/moto-dev-center-workspace`, and no raw agent group; it never mounts or reads repositories/home directly.

The units use `[Install] WantedBy=multi-user.target`. Environment files are root-owned `/etc/moto-dev-center/api.env`, `collector.env`, and `publisher.env` (templates `deploy/systemd/*.env.example`). Install preserves existing env files; upgrade additively migrates missing managed workspace-bridge keys into existing secure collector env files while preserving operator keys and rejects conflicting direct-source/unsafe settings before switching releases.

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
deploy/scripts/deploy-production.sh validate --release 0.1.0-586e48b

# Install release, service accounts/groups, runtime directory, env files, units, enable/start
sudo deploy/scripts/deploy-production.sh install --release <name> [--no-start]

# Install a packaged artifact root into /opt/moto-dev-center without starting services
sudo env MOTO_HUMAN_USER=moto deploy/scripts/deploy-production.sh install \
  --source-root target/production-release --release 0.1.0-586e48b --no-start

# Artifact-only validation of an unprivileged packaged release root (no production env files required)
deploy/scripts/deploy-production.sh validate --artifact-only \
  --source-root target/production-release --release <new-name>

# Upgrade atomically from an unprivileged packaged release root; stages root-owned assets,
# validates assets/units/env before switching current, and rolls back transactionally on failure
sudo env MOTO_HUMAN_USER=moto deploy/scripts/deploy-production.sh upgrade \
  --source-root target/production-release --release <new-name>

# Upgrade to a release already staged under /opt/moto-dev-center/releases
sudo deploy/scripts/deploy-production.sh upgrade --release <new-name>

# Status and security/health verification (read-only, may inspect live services)
deploy/scripts/deploy-production.sh status
sudo deploy/scripts/deploy-production.sh verify

# Roll back to retained compatible release (previous newest by default, or --release)
sudo deploy/scripts/deploy-production.sh rollback [--release <old-name>] [--no-start]

# Uninstall: stops/disables and removes deployment units only by default
sudo deploy/scripts/deploy-production.sh uninstall [--purge-release-root] [--remove-accounts]
```

`upgrade --source-root` accepts an unprivileged packaged release root, copies it into a root-owned staging directory under the deployment releases path, verifies checksums, manifest compatibility, and binary compatibility, validates migrated environment files and rendered systemd units against the staged release, and only then switches the `current` release symlink. Any failure before or after activation rolls back the current symlink, staged release, unit files, and environment files to their pre-upgrade state while retaining prior releases; `validate --artifact-only --source-root ...` checks package structure and binary compatibility without reading production environment files.

Install/upgrade create deployment-owned service accounts/groups (`moto-dev-center-api`, `moto-dev-center-collector` socket group, `moto-dev-center-agent-status` bridge group—even though the Pi bridge is disabled—and service users), `/run/moto-dev-center`, `/etc/moto-dev-center`, and units. They never install packages, modify global Workmux/Pi configuration, alter Tailscale, grant Docker access, or change repository/home permissions. Rollback switches/revalidates binaries/static assets and restarts services; it does not downgrade unit templates/env/Tailscale policy. Uninstall preserves releases/env/accounts/Tailscale/DevContainers/repositories unless explicit flags remove deployment-owned release/accounts.

## Verification status

Verified locally by repository quality gates: `just check`, `just build`, `just deploy-check`, `just smoke-dev`, and strict OpenSpec validation.

Verified manually on the native Arch host for the prior deployment: release `0.1.0-a4e1c45` installation/validation on Arch Linux with systemd 262 and glibc 2.44; root-owned release assets and separate service users; runtime directory `0750` and collector socket `0660`; API bound to `127.0.0.1:3000`; denied unauthorized local socket/directory access; native host metrics and dashboard with project/Pi/Docker disabled; Tailscale Serve HTTPS configured tailnet-only; graceful shutdown/restart and journald lifecycle logs; collector disconnection and stale state at 31 seconds with automatic recovery to connected/fresh; native partial metric handling; dashboard inaccessible with Tailscale disconnected; API/collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer. No independent external-network access test was performed or is claimed.

Verified manually on the native Arch host for release `0.1.0-586e48b`: production upgrade succeeded; API, collector, and publisher active and enabled; 7 real GitHub/GitLab projects and 15 linked worktrees discovered; publisher runtime isolation (UID `1000`, bridge GID `964`, empty supplementary groups, zero capability sets, `NoNewPrivs=1`) and Docker socket denial passed; bridge directory `0750` and snapshot `0640` verified; two real Pi agents reported with active integration, mode `0600` metadata files, and Idle -> Working -> Idle lifecycle verified; publisher stale at 32 seconds and automatic recovery verified; all workspace domains available, fresh, and not truncated; collector isolation retained with `ProtectHome=yes`, blank direct project/Pi source settings, and Docker disabled. No new reboot test was performed for this release.

## Workspace metadata bridge deployment (natively verified)

`bin/moto-workspace-publisher` is included in versioned releases alongside API/collector, with `moto-dev-center-workspace-publisher.service`, `publisher.env.example`, dedicated group `moto-dev-center-workspace`, and `/run/moto-dev-center-workspace` (`0750`) with `0640` `snapshot.json`. Production publisher env defaults to `MOTO_PROJECT_ROOTS=/home/moto/projects`, `MOTO_WORKSPACE_METADATA_DIR=/run/moto-dev-center-workspace`, and blank `MOTO_AGENT_STATUS_DIR` (Pi metadata opt-in); collector env uses validated bridge mode with direct project/raw Pi settings blank and `MOTO_DOCKER_ENABLED=false`. Deployment validation rejects bridge/direct-source conflicts, unsafe bridge paths/modes/groups, publisher roots outside the explicit production root, missing publisher binaries, and any Docker enabling attempt. No `/home` permissions or repository ACLs are changed; the collector retains `ProtectHome=yes` and has no direct repository/Pi access.

Upgrade from a retained secured system-only release additively inserts missing managed bridge keys into `collector.env` without overwriting operator keys, creates `publisher.env` if absent, and enables the publisher when migrating an enabled stack. Rollback to a retained release containing the publisher switches/restarts all three units; rollback to a legacy system-monitoring-only release without the publisher binary safely stops/disables the publisher unit, restores the isolated legacy collector/API release, and reports workspace metadata unavailable/disabled. Uninstall stops/disables and removes deployment-owned units (publisher included) and preserves repositories, `/home` permissions/ACLs, Pi configuration/sessions, `/srv/pi`, DevContainers, and unrelated services unless explicit flags remove deployment-owned release/account artifacts.

Pi metadata production opt-in uses the existing host directory `/home/moto/.local/state/moto-dev-center/agent-status` (mode `0700`, owned by the workspace user) mounted at `/run/moto-dev-center/agent-status` for participating DevContainer Pi sessions. The tracked project-scoped `.pi/extensions/moto-agent-status.ts` extension writes owner-only `0600` metadata records; publisher reads that directory as the workspace owner while the collector keeps `MOTO_AGENT_STATUS_DIR=` blank and reads only the bridge snapshot. Only opted-in projects are visible; uninstrumented Pi monitoring is reported disabled/partial rather than fabricated empty activity. No global Pi/Workmux configuration is changed.

### Native-host verification record

Recorded native verification evidence for `add-workspace-metadata-bridge`:
- Upgrade to `0.1.0-586e48b` succeeded; API, collector, and publisher are active and enabled; `0.1.0-a4e1c45` remains retained for rollback.
- 7 real GitHub/GitLab projects and 15 linked worktrees discovered under `/home/moto/projects`; all projects, OpenSpec, and agent domains available, fresh, and not truncated.
- Publisher isolation and Docker socket denial passed: UID `1000`, bridge GID `964`, empty supplementary groups, zero capabilities, `NoNewPrivs=1`; `nsenter`/`setpriv` Docker socket probe denied.
- Bridge directory `/run/moto-dev-center-workspace` mode `0750`, snapshot `0640`, owner workspace user/group `moto-dev-center-workspace`.
- Pi integration active with two real agents; Idle -> Working -> Idle lifecycle passed; Pi metadata files mode `0600`; collector isolated from home/raw Pi data.
- Publisher stale at 32 seconds and automatic recovery passed; Docker monitoring remains disabled; no `/home` permissions/ACLs or per-repository ACLs changed.
- No new reboot test was claimed; boot enablement was verified for the publisher unit. No native rollback test was performed during final verification.

### Publisher native-host least-privilege checks (manual, separate approval)

For the running publisher service on the native host (not executed by repository automation), inspect `/proc/<pid>/status` for effective UID, GID, supplementary groups, capabilities and `/proc/<pid>/fd` for socket access:

```bash
PID="$(systemctl show -p MainPID --value moto-dev-center-workspace-publisher.service)"
# Effective UID/GID and process attributes
grep -E '^(Uid|Gid|Groups|CapInh|CapPrm|CapEff|CapBnd|CapAmb|NoNewPrivs):' "/proc/${PID}/status"
# Open files/descriptors and sockets
ls -l "/proc/${PID}/fd"
```

Record and verify:
- `Uid:` is the non-root workspace owner (all non-zero), `Gid:` is the dedicated bridge group GID, and `Groups:` is empty after startup `setgroups(0, NULL)` — no inherited supplementary Docker, tmux, or SSH-agent groups remain.
- `CapInh:`, `CapPrm:`, `CapEff:`, `CapBnd:`, `CapAmb:` are all `0000000000000000` after startup enforcement, and `NoNewPrivs: 1`; effective UID/GID remain non-root.
- `/proc/<pid>/fd` contains no open descriptors for Docker, tmux, or SSH-agent sockets (only expected logs/temporary snapshot files and, if present, internal Tokio AF_UNIX signal socketpair); there are no listening or outbound socket connections.
- Attempting Docker/tmux/SSH-agent socket access under the publisher identity/namespace fails (path masked/inaccessible or permission denied), while read-only metadata access to configured project roots succeeds and writes only into `moto-dev-center-workspace`.
- Running the publisher with `MOTO_WORKSPACE_REQUIRE_ISOLATION=true` but without the bounded `CAP_SETGID`/`CAP_SETPCAP` ambient startup capabilities exits non-zero before writing a snapshot (fail-closed); verify service startup fails rather than silently retaining inherited groups.

The production verifier (`deploy-production.sh verify`, implemented by `verify-publisher-isolation.sh`) does not reject the workspace owner (`moto`) merely because the human account is configured in the Docker group. It continues strict Docker-group rejection for the API and collector service users, and instead validates the live publisher process from `/proc/<pid>/status`: non-root effective UID matches the workspace owner, primary GID matches the bridge group, supplementary `Groups:` is empty, `CapInh`/`CapPrm`/`CapEff`/`CapBnd`/`CapAmb` are zero, and `NoNewPrivs` is `1`. It then enters the publisher mount namespace with `nsenter` and probes `/var/run/docker.sock` and `/run/docker.sock` under `setpriv` with the publisher UID/GID, cleared supplementary groups, dropped capabilities, and no-new-privileges; access success fails verification, and missing `/proc` evidence, an uninspectable mount namespace, or missing probe tools fail verification closed rather than being skipped.

The development publisher runs without these production capability/isolation requirements to keep local development ergonomic; development runs must not be presented as proof of production least-privilege isolation.

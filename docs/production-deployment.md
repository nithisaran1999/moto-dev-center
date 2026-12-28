# Production deployment

Moto Dev Center production runs natively on the Arch Linux host with hardened systemd services for the API, collector, and workspace publisher, plus an optional dedicated Docker metadata publisher that is disabled by default, independent of the development container. The API, collector, and publisher remain separate unprivileged processes; the API serves both the static SvelteKit SPA and `/api` on loopback, and Tailscale Serve provides tailnet-only HTTPS. All deployment procedures in this repository are explicit operator actions: repository checks and tests never install packages, change host permissions, enable services, configure Tailscale, or deploy.

## Verified production status

Recorded verified results for the production deployment:

- For `add-secure-docker-monitoring`, RC3 release `0.1.0-rc3-dirty-20261219T170302Z-545986b` installed successfully on Arch Linux and native Docker monitoring verification passed after explicit operator risk approval; evidence and untested boundaries are recorded in the native Docker verification section below.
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
- Schema-v1 project snapshots may add optional per-worktree lifecycle Git signals (integration branch/source, local merge/unpushed observations, activity timestamp, and bounded reasons). Older schema-v1 snapshots without them remain compatible and produce unknown lifecycle assessment, not assumed-safe states. The bridge strictly validates present lifecycle enums/counts/refs/reasons/timestamps and rejects unknown or malformed lifecycle fields as unavailable. Lifecycle collection remains inside the publisher's existing bounded local read-only Git scope; the collector still reads only the validated bridge and gains no repository, network, shell, task-database, or mutation access. Publisher permissions, atomic writes, snapshot bounds, service accounts/groups, and startup least-privilege checks are unchanged. An optional `MOTO_PROJECT_INTEGRATION_BRANCHES` publisher setting can provide validated per-project integration overrides; no override is required and no remote fetch occurs.
- Docker monitoring remains disabled by default in deployment assets; no Docker socket/group access is granted to API, collector, or workspace publisher by default. The dedicated Docker metadata publisher/bridge was explicitly activated under separate operator approval and natively verified on Arch Linux; the verification evidence and untested boundaries are recorded below.

## Manual workspace creation CLI (no production executor activation)

Workspace operations in this change are a **manual operator CLI** only. Production deployment assets and procedures are unchanged: no dedicated workspace executor account/group, systemd socket/service unit, runtime/state directory, grant manifest, ACL/default ACL grant, ownership change, wildcard `safe.directory`, or native isolation harness is installed or activated. Existing read-only workspace metadata publisher/bridge, lifecycle monitoring, Docker/AI usage/Task production behavior, and current service isolation remain unchanged.

Release packaging includes `bin/moto-workspace-operator` in each versioned release (checksummed in `SHA256SUMS`, declared as component `workspace_operator`/`has_workspace_operator: true` in `release.json`, compatibility-checked, and validated on install/upgrade/rollback artifact checks). It is **not** added to `PATH` and no systemd service, account, group, socket, or state directory is provisioned. The operator obtains the reviewed binary from `/opt/moto-dev-center/current/bin/moto-workspace-operator` (or a retained `/opt/moto-dev-center/releases/<name>/bin/moto-workspace-operator`) and invokes that absolute path directly as the non-root workspace owner with explicit canonical project/worktree paths, preview, exact fingerprint, and `--confirm`; follow [Manual workspace operations](manual-workspace-operations.md). Do not assume `moto-workspace-operator` is already on `PATH`.

The Dashboard/API serve only static manual guidance (compact collapsed-by-default disclosure after primary discovery/worktree tables, full commands inside the expandable guide) and existing read-only metadata/lifecycle routes; no executable creation, cleanup preview, or cleanup execution API/UI route exists. Cleanup remains strictly read-only lifecycle/preview evidence and cleanup execution remains deferred.

Production deployment scripts do not accept workspace-operations activation flags, create workspace-ops accounts/groups, alter ACLs, grant `safe.directory`, or run the CLI automatically. The dedicated executor/service-account/ACL/safe.directory automation and its native verification are deferred future work; no production native acceptance or deployment of that deferred architecture is claimed by this change. Isolated development/fixture verification uses temporary repositories and `just workspace-preview` / `just workspace-preview-verify` only, never production state or real repositories. Native-host fixture acceptance can be run manually as the non-root workspace owner with Python 3 against the explicit release directory: `python3 scripts/workspace-operator-native-acceptance.py --release-dir /opt/moto-dev-center/current` (no jq, Cargo, sudo, or PATH lookup).

### Operator-confirmed manual CLI and UI acceptance record (2026-12-25)

The operator completed the separate native-host and visual acceptance for `add-safe-workspace-operations` on 2026-12-25 using an acceptance-only release artifact packaged under the reviewed worktree (separate from production `/opt/moto-dev-center`):

- Acceptance-only artifact release: `0.1.0-add-safe-workspace-operations-acceptance-20261225T145847Z` (shared worktree path `target/workspace-operator-native-acceptance-root/releases/...`; no production release was overwritten).
- Native Arch Linux acceptance was run as the non-root user `moto` with the reviewed release binary and `scripts/workspace-operator-native-acceptance.py`; no sudo, Cargo, jq, real repository mutation, or deployment was used.
- Release manifest and `SHA256SUMS` were verified, including `has_workspace_operator: true`/component `workspace_operator` and executable `bin/moto-workspace-operator`.
- Result: `ALL_NATIVE_ACCEPTANCE_CHECKS_PASSED`.
- All seven manual CLI acceptance checks passed:
  1. Read-only preview
  2. Explicit fingerprint confirmation
  3. Successful workspace creation with existing repository/branch/worktree preservation
  4. Duplicate branch rejection
  5. Stale fingerprint rejection
  6. Protected branch and unsafe path rejection
  7. Compatibility with the workspace owner's normal Git workflow
- Projects and Worktrees visual acceptance passed: collapsed-by-default manual guidance, expand/collapse behavior, explicit release binary paths (no `PATH` assumption), light/dark themes, and read-only Dashboard behavior were confirmed.
- The release includes `bin/moto-workspace-operator` without installing any service, account, socket, privilege, or workspace mutation API endpoint.

This record is acceptance evidence for the manual owner CLI and read-only UI only. The dedicated executor, distinct-UID/ACL/safe.directory automation, cleanup execution, and external-writer coordination remain deferred and unimplemented. The confirmed seven-check run did not separately exercise root/sudo/wrong-owner invocation refusal, timeout/failure/partial-failure native recovery, or host Workmux/persistent DevContainer usability for manually created worktrees; those remain unverified boundaries rather than claimed native passes.

## Dedicated AI usage monitoring (disabled by default, explicit opt-in)

AI usage monitoring is provided by a dedicated `moto-dev-center-ai-usage-publisher.service` running `moto-ai-usage-publisher` under dedicated non-root account `moto-dev-center-ai-usage` (primary bridge group `moto-dev-center-ai-usage`, supplementary local-input group `moto-dev-center-ai-usage-local`, and credential group `moto-dev-center-ai-usage-creds`; all deployment-owned account/group names are validated against portable Linux 32-character limits before any deployment mutation). It is **disabled by default**; no provider network requests or credential reads occur until explicitly enabled. It writes owner-only SQLite state under `/var/lib/moto-dev-center-ai-usage` (`StateDirectory`, `0700`/`0600`) and atomically publishes strict schema-v1 metadata to `/run/moto-dev-center-ai-usage/snapshot.json` (`0750`/`0640`, group `moto-dev-center-ai-usage`). Collector reads only this validated bridge through `MOTO_AI_USAGE_METADATA_DIR` and read-only group/path access; it never reads credentials, isolated Codex auth, raw provider/Pi inputs, home directories, or transcripts and retains `ProtectHome=yes`, no Docker socket/group, and existing workspace/Pi isolation.

### Manual prerequisites (never created/copied automatically)

- **OpenCode Go/Go Plus**: manually create a dedicated API key with **Usage › Read** (service-account key preferred; owner/admin personal key authorized for workspace export; member keys 403). Store it in a restricted file such as `/etc/moto-dev-center/credentials/opencode-api-key` owned root (or workspace owner in test/dev), mode `0640` with group `moto-dev-center-ai-usage-creds` (or `0400`), never committed or logged. Enable only with `deploy-production.sh configure --enable-ai-usage-opencode --ai-usage-credential-file /etc/.../opencode-api-key`. Export supports only `7d`/`30d`/`90d` and no history beyond 90 days per call; polling persists imported days. Go Plus uses the same documented usage meters/export endpoint as Go; actual plan/workspace coverage requires manual authenticated verification.
- **ChatGPT Plus / Codex**: install a compatible official Codex CLI binary (default `/usr/local/bin/codex`, configurable via `MOTO_AI_USAGE_CODEX_BIN`) and manually provision an isolated dedicated `CODEX_HOME` under `/var/lib/moto-dev-center-ai-usage/codex` (owner publisher `0700`)/official supported auth. Do not share the user's full `~/.codex` or `~/.pi` config directory. Access tokens are documented for ChatGPT Business/Enterprise; ChatGPT Plus likely requires managed ChatGPT auth in the isolated home. ChatGPT account usage requires ChatGPT-backed auth; API-key/Bedrock auth is unsupported for subscription usage. Enable only with `deploy-production.sh configure --enable-ai-usage-chatgpt`. The adapter allows only local stdio `initialize`/`initialized`, `account/read`, `account/rateLimits/read`, `account/usage/read`; no login/logout/reset-credit consumption/turns/tools/generic RPC proxy/Platform billing/web scraping.
- **Local Pi scope (dedicated non-home production input path)**: use a dedicated per-host directory **outside `/home`**, default `/var/lib/moto-dev-center-ai-usage-local` (override consistently with `MOTO_DEPLOY_AI_USAGE_LOCAL_DIR` if required). Do not use `/home/<workspace-owner>/.local/state/...`, do not `chmod`/`setfacl` `/home` or `/home/moto`, and do not grant the publisher account traversal of a home directory: the publisher runs with `ProtectHome=yes`, and home parent traversal must not be weakened or broadened with ACLs. The path must have no symlink component, and every ancestor (`/`, `/var`, `/var/lib` on Arch Linux are root-owned `0755`) must be traversable by publisher account `moto-dev-center-ai-usage` through standard owner/group/other execute bits; deployment validates parent traversal and fails closed before writing config. Manually provision exactly:
  ```bash
  # Check ancestors (root-owned 0755, no symlinks); do not modify /home or add ACLs.
  namei -l /var/lib/moto-dev-center-ai-usage-local
  # Create dedicated spool owned by workspace user + restricted local group, mode 0750.
  sudo install -d -m 0750 -o moto -g moto-dev-center-ai-usage-local /var/lib/moto-dev-center-ai-usage-local
  # Confirm parent traversal for the dedicated non-root publisher account:
  sudo runuser -u moto-dev-center-ai-usage -- test -x /var/lib/moto-dev-center-ai-usage-local
  ```
  Pi atomically writes sanitized event files as `0640` when container `MOTO_AI_USAGE_DIR=/var/lib/moto-dev-center-ai-usage-local` and numeric `MOTO_AI_USAGE_GROUP=<host GID of moto-dev-center-ai-usage-local>` are set and the directory is bind-mounted read-write into only participating Pi containers at the same path. The container process UID must match the host workspace owner UID (the extension verifies owner UID/mode/GID), and the container must include the host local-input GID as a supplementary group (`--group-add <GID>`) so atomic `fchown`/`fchmod` to `0640` succeeds; do not mount `/home/moto`, `/srv/pi`, or the repository for this purpose. Default owner-only `0700`/`0600` behavior remains when `MOTO_AI_USAGE_GROUP` is unset. If an existing disabled deployment env still has the legacy `/home/...` local path, the next configuration/upgrade migrates the disabled path to `/var/lib/moto-dev-center-ai-usage-local`; verify `MOTO_AI_USAGE_LOCAL_DIR` and unit `ReadOnlyPaths` agree before enabling. Enable with `deploy-production.sh configure --enable-ai-usage-local`. Publisher reads only this explicit path read-only (group `moto-dev-center-ai-usage-local`, supplementary), never deletes input, deduplicates by event ID in SQLite, and uses `/run/moto-dev-center-workspace` read-only for exact project/worktree association; it has no repository-root, home, or raw Pi session access. Only participating projects are represented.
- **State/credentials/bridge**: `install`/`upgrade` provision deployment-owned groups/unit/env/runtime metadata dir/root-owned credentials dir (`/etc/moto-dev-center/credentials`, `0700`), but never create credential files, isolated Codex auth, or local Pi input data. Credentials/state/local input are preserved on upgrade/disable/rollback/uninstall unless explicitly removed manually.

#### Opt-in DevContainer integration (local Pi input only)

The default `.devcontainer/devcontainer.json` remains unchanged and has no local AI usage mount, group, or `MOTO_AI_USAGE_*` environment, so ordinary development containers stay disabled. Explicit opt-in uses the named configuration `.devcontainer/ai-usage-local/devcontainer.json` (select **Moto Dev Center + Local AI Usage (opt-in)** in the Dev Containers configuration picker). It preserves the existing workspace, sibling worktree root, read-only `/srv/pi`, SSH agent, `MOTO_AGENT_STATUS_DIR`, UID mapping (`updateRemoteUserUID: true`), ports, and VS Code settings, and adds only:

- A read-write bind mount of `/var/lib/moto-dev-center-ai-usage-local` at the identical absolute container path.
- `runArgs` supplementary group `--group-add=${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}` (numeric host GID supplied from the operator environment; no host-specific GID is committed).
- Container environment `MOTO_AI_USAGE_DIR=/var/lib/moto-dev-center-ai-usage-local` and `MOTO_AI_USAGE_GROUP=${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}` for participating Pi sessions.
- Host preflight `scripts/ai-usage-local-host-check.sh` via `initializeCommand`.

The opt-in configuration never mounts provider credentials, `/etc/moto-dev-center`, publisher SQLite state (`/var/lib/moto-dev-center-ai-usage`), isolated Codex auth/`CODEX_HOME`, `/home/moto/.codex`, or `/home/moto/.pi`. `scripts/container-pi` validates host path/ownership/mode/GID and runs the container preflight before launching Pi when `MOTO_AI_USAGE_LOCAL_GROUP_GID` is set; `scripts/pi-workspace.sh` and `scripts/workspace-verify.sh` also verify whenever the opt-in container environment is present. Verification checks effective UID (must match host workspace owner and directory owner), effective supplementary groups, `0750` directory, absence of forbidden credential/state/auth mounts, and any existing sanitized `usage-*.json` files (`0640`, owner UID, configured GID, regular non-symlink, 1–4096 bytes) without reading file contents. Failures refuse to start Pi rather than silently capturing with partial permissions.

Manual native-host checks (run as the host workspace user; derive the GID, never hardcode a host GID or change `/home` permissions/ACLs):

```bash
# Already provisioned and natively verified path; inspect without mutating:
gid="$(getent group moto-dev-center-ai-usage-local | cut -d: -f3)"
test -n "$gid"
stat -c '%U:%G %a %u:%g' /var/lib/moto-dev-center-ai-usage-local
# Expected: owner moto, group moto-dev-center-ai-usage-local, mode 750, numeric GID == "$gid"
export MOTO_AI_USAGE_LOCAL_GROUP_GID="$gid"
bash scripts/ai-usage-local-host-check.sh

# Only if the directory is not already provisioned (manual one-time operator action):
# sudo install -d -m 0750 -o moto -g moto-dev-center-ai-usage-local /var/lib/moto-dev-center-ai-usage-local
```

Manual DevContainer rebuild/launch (repository automation never stops, removes, or rebuilds the running container and never interrupts Pi sessions). Ensure no Pi sessions in the existing container are active, then from a host shell with `MOTO_AI_USAGE_LOCAL_GROUP_GID` exported:

```bash
# Manual only. The container is persistent and named dev-moto-dev-center.
docker stop dev-moto-dev-center
docker rm dev-moto-dev-center

# open the repository in VS Code from this shell/environment, choose the
# "Moto Dev Center + Local AI Usage (opt-in)" configuration, then run:
#   Dev Containers: Rebuild Container
# (or "Dev Containers: Reopen in Container" when prompted for a configuration)
```

Export `MOTO_AI_USAGE_LOCAL_GROUP_GID="$gid"` in the host shell that launches VS Code and Workmux/`scripts/container-pi` so host and container preflight run and participating Pi sessions receive the explicit environment. Existing Workmux/console-host integrations continue to resolve the same worktree paths and SSH agent; default/non-opted-in projects and the default DevContainer remain disabled. After opening/reopening inside the opt-in container, verify and inspect only permissions/metadata after a Pi turn:

```bash
# Inside the opt-in container:
scripts/ai-usage-local-verify.sh \
  --input-dir "$MOTO_AI_USAGE_DIR" \
  --group "$MOTO_AI_USAGE_GROUP" \
  --expected-uid "$(id -u)"
just workspace-verify
# After Pi writes a sanitized event (never inspect file contents):
find "$MOTO_AI_USAGE_DIR" -maxdepth 1 -name 'usage-*.json' \
  -printf '%u %g %m %s %p\n'
# Expect workspace UID, local-input GID, mode 640, size 1..4096.
```

#### Isolated native DevContainer smoke test (does not touch `dev-moto-dev-center`)

Run this only on the native host when testing the opt-in configuration before it is merged to `main`. It derives the existing development image from the running container without stopping, removing, or rebuilding `dev-moto-dev-center`, and starts a distinct temporary container that is removed on stop (`--rm`). No provider credentials, `/var/lib/moto-dev-center-ai-usage` publisher state/Codex auth, or `/etc/moto-dev-center` files are mounted.

```bash
cd /home/moto/projects/moto-dev-center-worktrees/feat-ai-usage-monitoring
export HOST_REPO=/home/moto/projects/moto-dev-center
export HOST_WORKTREES=/home/moto/projects/moto-dev-center-worktrees
export HOST_WORKTREE="$PWD"
export HOST_UID="$(id -u)"
export HOST_GID="$(id -g)"
export LOCAL_AI_GID="$(getent group moto-dev-center-ai-usage-local | cut -d: -f3)"
export LOCAL_AI_DIR=/var/lib/moto-dev-center-ai-usage-local
export AGENT_STATUS_DIR="/home/moto/.local/state/moto-dev-center/agent-status"
export SMOKE_CONTAINER="dev-moto-dev-center-ai-usage-smoke"

test -n "$LOCAL_AI_GID"
test -S "$SSH_AUTH_SOCK"
test -d "$HOST_REPO" && test -d "$HOST_WORKTREES" && test -d "$LOCAL_AI_DIR" && test -d "$AGENT_STATUS_DIR"
test "$HOST_UID" = "$(stat -c '%u' "$HOST_WORKTREE")"
MOTO_AI_USAGE_LOCAL_GROUP_GID="$LOCAL_AI_GID" \
MOTO_AI_USAGE_LOCAL_DIR="$LOCAL_AI_DIR" \
bash scripts/ai-usage-local-host-check.sh

IMAGE_ID="$(docker inspect -f '{{.Image}}' dev-moto-dev-center)"
test -n "$IMAGE_ID"
docker image inspect "$IMAGE_ID" >/dev/null
if docker inspect "$SMOKE_CONTAINER" >/dev/null 2>&1; then
  echo "temporary smoke container already exists: $SMOKE_CONTAINER" >&2
  exit 1
fi

docker run -d --rm --init \
  --name "$SMOKE_CONTAINER" \
  --user "${HOST_UID}:${HOST_GID}" \
  --group-add "$LOCAL_AI_GID" \
  -e HOME=/tmp/moto-ai-usage-smoke-home \
  -e SSH_AUTH_SOCK=/tmp/ssh-auth.sock \
  -e MOTO_AGENT_STATUS_DIR=/run/moto-dev-center/agent-status \
  -e MOTO_AI_USAGE_DIR="$LOCAL_AI_DIR" \
  -e MOTO_AI_USAGE_GROUP="$LOCAL_AI_GID" \
  -v "$HOST_REPO:$HOST_REPO" \
  -v "$HOST_WORKTREES:$HOST_WORKTREES" \
  -v /srv/pi:/srv/pi:ro \
  -v "$SSH_AUTH_SOCK:/tmp/ssh-auth.sock" \
  -v "$AGENT_STATUS_DIR:/run/moto-dev-center/agent-status" \
  -v "$LOCAL_AI_DIR:$LOCAL_AI_DIR" \
  -w "$HOST_WORKTREE" \
  --entrypoint /bin/bash \
  "$IMAGE_ID" \
  -c 'mkdir -p -m 700 "$HOME"; exec sleep infinity'
```

Verify effective UID/groups, identical-path layout, Git worktree metadata, required Pi mounts, and sanitized event permissions inside the temporary container:

```bash
docker exec "$SMOKE_CONTAINER" bash -lc '
  set -euo pipefail
  test "$(pwd -P)" = "/home/moto/projects/moto-dev-center-worktrees/feat-ai-usage-monitoring"
  test "$(id -u)" = "$(stat -c "%u" "$MOTO_AI_USAGE_DIR")"
  test "$(stat -c "%a" "$MOTO_AI_USAGE_DIR")" = "750"
  found=0
  for g in $(id -G); do [ "$g" = "$MOTO_AI_USAGE_GROUP" ] && found=1; done
  test "$found" -eq 1
  echo "uid=$(id -u) gid=$(id -g) groups=$(id -G) input_gid=$MOTO_AI_USAGE_GROUP"
  stat -c "%u %g %a %n" "$MOTO_AI_USAGE_DIR"
  scripts/ai-usage-local-verify.sh \
    --input-dir "$MOTO_AI_USAGE_DIR" \
    --group "$MOTO_AI_USAGE_GROUP" \
    --expected-uid "$(id -u)"
  test -d /srv/pi && test ! -w /srv/pi
  test -d /run/moto-dev-center/agent-status
  test -S "$SSH_AUTH_SOCK"
  git rev-parse --show-toplevel
  git rev-parse --git-common-dir
  git worktree list >/dev/null
  just workspace-verify
'
```

Launch one manual Pi session through the existing Workmux/container launcher (this does not start any automated/live model request; the operator controls the session and should approve project trust if prompted):

```bash
cd /home/moto/projects/moto-dev-center-worktrees/feat-ai-usage-monitoring
MOTO_DEV_CENTER_CONTAINER="$SMOKE_CONTAINER" \
MOTO_AI_USAGE_LOCAL_GROUP_GID="$LOCAL_AI_GID" \
./scripts/container-pi
```

If a sanitized usage event is needed for ingestion confirmation, the operator manually performs one ordinary Pi turn in that session, then exits (`/quit`). The extension writes only minimal metadata to `$MOTO_AI_USAGE_DIR`; no session contents are inspected. Without a completed manual turn, no `usage-*.json` event is expected.

Inspect only file metadata (never file contents):

```bash
docker exec "$SMOKE_CONTAINER" bash -lc '
  scripts/ai-usage-local-verify.sh \
    --input-dir "$MOTO_AI_USAGE_DIR" \
    --group "$MOTO_AI_USAGE_GROUP" \
    --expected-uid "$(id -u)"
  find "$MOTO_AI_USAGE_DIR" -maxdepth 1 -name "usage-*.json" \
    -printf "%u %g %m %s %f\n"
'
```

Expected: one or more `usage-*.json` regular non-symlink files owned by the workspace UID, group equal to `MOTO_AI_USAGE_GROUP`, mode `0640`, and size `1..4096`. The host publisher polls the same host directory; allow its local interval/publish cycle (up to ~90 seconds) and confirm through the host-loopback API:

```bash
for _ in $(seq 1 18); do
  json="$(curl -fsS 'http://127.0.0.1:3000/api/ai-usage?period=daily' 2>/dev/null || true)"
  [ -n "$json" ] || { sleep 5; continue; }
  count="$(jq -r '.project_usage.summary.request_count // 0' <<<"$json" 2>/dev/null || echo 0)"
  if [ "$count" -ge 1 ]; then
    jq '{
      freshness,
      collector_connected: .collector.connected,
      local_pi_integration: (.integrations[] | select(.id == "pi_local")),
      project_usage: {
        availability: .project_usage.availability,
        coverage: .project_usage.coverage,
        summary: .project_usage.summary,
        sessions: .project_usage.sessions
      }
    }' <<<"$json"
    break
  fi
  sleep 5
done
```

Confirm `integrations` contains `id: "pi_local"` with enabled/available state and `project_usage.summary.request_count >= 1` (and the expected local project/session breakdown when present). Clean up only the temporary container; never stop `dev-moto-dev-center` for this smoke test:

```bash
docker stop "$SMOKE_CONTAINER"
# --rm removes the temporary container on stop.
```

#### Permanent VS Code configuration selection after merging into `main`

Once `.devcontainer/ai-usage-local/devcontainer.json` is merged to `main`, the opt-in configuration is permanent alongside the default `.devcontainer/devcontainer.json`. The default remains disabled; the opt-in configuration is selected explicitly per VS Code workspace:

```bash
cd /home/moto/projects/moto-dev-center
gid="$(getent group moto-dev-center-ai-usage-local | cut -d: -f3)"
export MOTO_AI_USAGE_LOCAL_GROUP_GID="$gid"
MOTO_AI_USAGE_LOCAL_GROUP_GID="$gid" bash scripts/ai-usage-local-host-check.sh

# Manual only, after ensuring no Pi sessions are active in dev-moto-dev-center:
docker stop dev-moto-dev-center
docker rm dev-moto-dev-center

# Launch VS Code from the same host shell so the localEnv GID is available:
code /home/moto/projects/moto-dev-center
```

In VS Code, run **Dev Containers: Reopen in Container** (or **Dev Containers: Rebuild Container** if recreating the device), and when the configuration picker appears select **Moto Dev Center + Local AI Usage (opt-in)**. VS Code rebuilds `dev-moto-dev-center` from `.devcontainer/ai-usage-local/devcontainer.json`, mounts the local usage directory read-write at the identical path, adds the supplementary GID, and sets `MOTO_AI_USAGE_DIR`/`MOTO_AI_USAGE_GROUP`; existing workspace/worktree, SSH agent, `/srv/pi`, and agent-status mounts plus UID mapping are inherited from the preserved baseline settings. Export `MOTO_AI_USAGE_LOCAL_GROUP_GID` in the host shell that launches Workmux/`scripts/container-pi` as well, and verify inside the container with `scripts/ai-usage-local-verify.sh` and `just workspace-verify`.

To switch back to the disabled default container, ensure there are no active Pi sessions, manually stop/remove `dev-moto-dev-center`, reopen the workspace, choose **Moto Dev Center (Rust + SvelteKit)** (the default `.devcontainer/devcontainer.json`), and rebuild. The default configuration has no local usage mount, supplementary GID, or `MOTO_AI_USAGE_*` variables.

### Explicit configure/disable/status/verify commands

```bash
# Enable after manual prerequisites are provisioned (all disabled by default):
sudo deploy/scripts/deploy-production.sh configure --enable-ai-usage-opencode --ai-usage-credential-file /etc/moto-dev-center/credentials/opencode-api-key
sudo deploy/scripts/deploy-production.sh configure --enable-ai-usage-chatgpt
sudo deploy/scripts/deploy-production.sh configure --enable-ai-usage-local
# Disable individual integrations while preserving state/history/credentials:
sudo deploy/scripts/deploy-production.sh configure --disable-ai-usage-opencode
sudo deploy/scripts/deploy-production.sh configure --disable-ai-usage-chatgpt
sudo deploy/scripts/deploy-production.sh configure --disable-ai-usage-local
```

Configuration applies effective provider/local changes to the running publisher automatically: it compares saved env/unit/runtime state, writes and restarts only when configuration or enablement changed, starts an inactive publisher when an integration becomes active, skips unnecessary daemon-reloads/restarts for idempotent configuration, disables/stops the publisher when the final integration is disabled, and restarts the collector only when its bridge config/unit changed. Runtime verification re-resolves the live MainPID with bounded retries, confirms it remains the active unit process (systemd MainPID/cgroup association), parses NUL-delimited `/proc/<PID>/environ` strictly, and compares saved `MOTO_AI_USAGE_*` values using systemd `EnvironmentFile` assignment semantics (comments, whitespace, quoting/escapes); unreadable, empty, changed-PID, and genuinely mismatched environments fail closed with distinct sanitized diagnostics (key names only, never values/credentials). Failed configuration transactions capture prior service state before mutation, scope rollback strictly to env/unit/service artifacts actually modified by the transaction (never disabling, stopping, or restarting unrelated API/collector/workspace/Docker services), restore exact previous enabled/active states, preserve credentials/SQLite state/releases, and explicitly report rollback failures. Configuration validates restricted credential/local/input paths and unit/env/bridge permissions without reading/printing secrets; disabled providers perform no network requests and require no Codex installation. Production verification resolves the live collector MainPID and validates its actual UID/GID/supplementary GIDs from `/proc/<PID>/status`, comparing the exact runtime bridge group set against enabled workspace/Docker/AI bridges (allowing the legitimate primary GID and systemd-only `SupplementaryGroups` without requiring permanent account assignment). It separately rejects forbidden credential/local-input/docker groups at account level, performs structured read/deny probes inside the collector mount namespace with the actual runtime credentials, reuses `access-probe.sh`, validates unit/env/`LoadCredential` layout, and fails closed on missing processes, malformed procfs data, namespace failures, or inconclusive/unsafe probes. `status`/`verify` report provider flags, unit/account/group/bridge/state permissions, collector read-only isolation, API `/api/ai-usage` four-section contract, and sanitized snapshot state. Verification checks file existence/ownership/mode only and never outputs credential/auth content. Production rollout remains explicit operator action; repository checks never deploy or claim live provider/native verification.

### Rollback, uninstall, and manual verification

Packaging includes `bin/moto-ai-usage-publisher` with checksums/manifest `has_ai_usage_publisher` and host compatibility checks. Rollback to a retained release without the AI usage publisher stops/disables the service safely while preserving existing API/collector/workspace/Docker/system/Pi monitoring, stored usage state, credentials, and local input; rollback validation failure leaves active deployment unchanged. Uninstall removes deployment-owned units/env/runtime bridge artifacts and optionally accounts while preserving persistent state/credentials/local input and repositories. Automated tests use mock HTTP/CSV and mock Codex stdio JSON-RPC fixtures only.

**Manual authenticated provider verification (explicit approval required; not run by repository automation):**
1. With an approved OpenCode Usage Read credential, enable OpenCode and record actual Go Plus entitlement/coverage, rolling/weekly/monthly meters, export ranges 7d/30d/90d, token/cache/provider-model/cost parsing, updated-daily upsert idempotency, 401/403/429/503 behavior, and absence of credentials/member PII in logs/bridge/API/UI.
2. On a host with approved Codex CLI/version and isolated ChatGPT auth (Plus if available; otherwise document plan/limitations), enable ChatGPT/Codex and record `codex --version`, generated schema method presence, auth mode/plan, returned rate-limit buckets, nullable account summary/daily/lifetime fields, unsupported fields, and sanitized missing-binary/incompatible/expired-auth behavior. Do not use API-key/Bedrock auth for ChatGPT usage or Platform billing/web scraping/private endpoints.

**Manual native systemd credential verification (cannot be fully exercised in the DevContainer):** on a systemd host, confirm PID 1 logs/loads `LoadCredential=` from the root-only `0700` source directory, the runtime file appears only under `$CREDENTIALS_DIRECTORY/opencode-api-key` with service-readable ownership/mode, the publisher polls successfully with the credential ID, missing/unsafe runtime credentials fail closed, and API/collector/workspace/Docker publishers cannot read the source file or private state.

**Manual native-host deployment verification (explicit approval required):**
Verify dedicated service identity/group/capabilities/no Docker/tmux/SSH/collector/workspace socket access, owner-only state and restricted bridge `0750`/`0640`, collector read-only CLI/API isolation with `ProtectHome=yes`, independent provider freshness/error/rate-limit recovery, scope separation/no summed totals, dashboard four sections/reset countdowns/unsupported labels, persistence across restart/reboot, retention pruning, packaging/upgrade/rollback/uninstall preservation, and unchanged `/home` permissions/ACLs/global Pi/Codex/Workmux configuration. Record evidence and untested boundaries; do not claim unverified capabilities.

### Native-host verification record (`add-ai-usage-monitoring`, RC3)

Completed explicit operator-approved native verification on the Arch Linux host using the installed RC3 deployment.

**Verified results**
- OpenCode Go Plus authenticated integration is available, fresh, and matches the provider console.
- ChatGPT Plus / Codex authenticated integration is available and fresh using isolated service-owned authentication (no shared `~/.codex` or `~/.pi`).
- Native production isolation verification passed with all three AI usage integrations enabled (OpenCode, ChatGPT/Codex, and local Pi).
- The local Pi opt-in DevContainer smoke test passed in an isolated temporary container using the existing development image. The temporary smoke container was stopped without disrupting the persistent `dev-moto-dev-center` DevContainer, PostgreSQL, Redis, or production services.
- One real manual Pi model request generated a sanitized usage event owned by `moto`, group `moto-dev-center-ai-usage-local`, mode `0640`, size `627` bytes.
- Native publisher, collector, API, and dashboard correctly reported the local event:
  - Provider: `opencode-go`
  - Model: `deepseek-v4.1-flash`
  - Input tokens: `6905`
  - Output tokens: `2`
  - Total tokens: `6907`
  - Requests: `1`
  - Project: `moto-dev-center`
  - Branch: `feat/ai-usage-monitoring`
  - Workspace match: `worktree`
  - Session attribution: available
- All three integrations displayed **Available** and **Fresh**.
- Account-wide provider usage and locally observed project usage remained separate (never summed).
- The temporary smoke container cleanup left the persistent DevContainer, PostgreSQL, Redis, and production services running.

**Native deployment issues found and fixed during rollout**
- RC1 native install rejected an overlong credential group name (`moto-dev-center-ai-usage-credentials`, 36 characters) on portable Linux account limits. Renamed to `moto-dev-center-ai-usage-creds` (30 characters), added fail-before-mutation validation for all deployment-owned account/group names, and transaction-scoped rollback cleanup that preserves pre-existing identities.
- OpenCode credential delivery originally relied on source-path environment handling. Production now uses systemd `LoadCredential=opencode-api-key:<root-only source>` with publisher env referencing only credential ID `opencode-api-key`; the publisher resolves only `$CREDENTIALS_DIRECTORY/opencode-api-key`, validates runtime layout/content, and fails closed without source-path fallback.
- Collector bridge verification falsely rejected the legitimate runtime-only supplementary group provided by systemd. Verification now validates the live collector `/proc/<MainPID>/status` UID/GID/Groups set, rejects account-level forbidden groups, and runs structured `access-probe.sh` read/deny checks inside the collector mount namespace using actual runtime credentials.
- Live provider configuration changes could leave the running publisher on stale configuration until manual restart. `deploy-production.sh configure` now applies effective changes automatically (restarts active publisher when required, starts if inactive, stops/disables when the final integration is disabled, skips unchanged idempotent configuration, restarts collector only when changed, and verifies saved vs live runtime env).
- Runtime verification could report all `MOTO_AI_USAGE_*` keys mismatched during startup/PID races or unreadable/empty `/proc/<PID>/environ`. Verification now re-resolves the live MainPID with bounded retries, confirms PID/unit process association, strictly parses NUL-delimited `/proc/<PID>/environ`, compares values using systemd `EnvironmentFile` assignment semantics, distinguishes unreadable/empty/mismatch states with key-only sanitized diagnostics, and fails closed if unconfirmed.
- Failed AI configuration rollback disabled/stopped unrelated Docker Publisher and could touch other services because prior service state/scoping was incomplete. Rollback now captures actual prior enabled/active state (including Docker Publisher), scopes restoration strictly to services/env/units modified by the transaction, preserves provider config/credentials/SQLite state/releases/unrelated services, and reports rollback failures explicitly.
- Opt-in workspace verification failed under `set -u` because `scripts/workspace-verify.sh` referenced `SCRIPT_DIR` without initialization. It now resolves its script directory from `BASH_SOURCE` independently of cwd and preserves fail-closed opt-in checks (with regression coverage executing the actual opt-in verification path).

**Not verified / limitations (not claimed)**
- Native host reboot with AI usage monitoring active.
- Full native release rollback of the AI usage publisher deployment.
- Native post-fix induced failure-path rollback; rollback failure/restart rollback behavior is covered by automated regression tests only, not claimed as natively exercised.
- No additional native reboot, full release rollback, or failure-path rollback claim is inferred from the successful deployment, isolation, provider freshness, or temporary smoke-test results above.

## Native-host Docker monitoring (disabled by default, explicit approval required)

An isolated Docker metadata publisher/bridge is implemented in this change and remains **disabled by default**. Production install/upgrade leaves `MOTO_DOCKER_METADATA_DIR=` blank, `MOTO_DOCKER_ENABLED=false`, and the `moto-dev-center-docker-publisher.service` unit disabled/inactive. No API, collector, or workspace publisher ever receives Docker socket access or `docker` group membership.

Activation is an explicit manual operator action requiring root on the host after risk review:

```bash
# Explicit risk acceptance is required; without the second flag activation is refused.
sudo deploy/scripts/deploy-production.sh configure \
  --enable-docker-monitoring --accept-docker-socket-risk
# Disable again (stops/disables publisher, removes collector bridge configuration):
sudo deploy/scripts/deploy-production.sh configure --disable-docker-monitoring
```

What activation provisions:

- `moto-dev-center-docker-publisher.service` running `moto-docker-publisher` as dedicated non-root account `moto-dev-center-docker-publisher`, primary dedicated bridge group `moto-dev-center-docker`, and systemd-only supplementary `docker` group. Only this unit gets Docker socket access.
- Dedicated bridge `/run/moto-dev-center-docker` (`0750`, owner Docker publisher, group `moto-dev-center-docker`) with root-owned `/etc/moto-dev-center/docker-publisher.env`; snapshots are atomic `0640` strict schema-v1 files. The bridge group is distinct from workspace, agent, socket, and Docker daemon groups.
- Collector receives read-only access through `moto-dev-center-docker` and `ReadOnlyPaths=/run/moto-dev-center-docker` with bridge settings while keeping `ProtectHome=yes`, `MOTO_DOCKER_ENABLED=false`, and no Docker socket/group access. API and workspace publisher receive no access.
- The publisher unit hides home/Pi/workspace/collector paths, has `PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX`, empty capability sets, `NoNewPrivileges=yes`, bounded restart/shutdown, and journald logs without environment/secrets/logs/labels/mounts.

**Residual risk and alternatives:** Docker socket access is root-equivalent on the host even though the publisher uses only fixed read-only application operations and sandboxing. The fixed endpoint allowlist (`/v1.41/_ping`, `/v1.41/containers/json?all=1`, bounded inspect state, bounded non-streaming two-sample stats with validated IDs; no redirects/forwarding/arbitrary paths) reduces requested data and actions, but does not reduce OS-level Docker socket privilege; publisher compromise can still affect the Docker daemon and host. This risk must be explicitly accepted by the operator. Alternatives considered and rejected: keeping monitoring disabled (safe default); granting socket access to API, collector, or workspace publisher (violates isolation); exposing a generic Docker API proxy or remotely callable gateway (broader operation surface and network boundary); relying on rootless/container assumptions for the host daemon (not applicable to the native host). Native-host activation and verification are not performed by repository automation; separate explicit operator-approved native verification was performed and is recorded below. Mock tests do not prove host behavior.

## Host prerequisites (manual)

- Arch Linux host with systemd and an enabled boot target.
- Tailscale installed, logged in, MagicDNS/HTTPS enabled, and manually configured with Serve HTTPS to loopback; repository scripts do not log in to Tailscale or configure ACLs.
- `bash`, `coreutils` (`sha256sum`, `stat`, `install`), `util-linux`/`shadow` tools (`useradd`, `groupadd`, `usermod`, `getent`), `readelf`/`binutils`, and `ldd` for release compatibility checks.
- `curl` and `iproute2` (`ss`) for production verification; `util-linux` (`nsenter`, `setpriv`) for live isolation probes when Docker monitoring is activated.
- Optional Docker monitoring activation also requires the host Docker daemon/socket `/var/run/docker.sock` and `docker` group (root-equivalent privilege), exposed only to the dedicated Docker publisher unit via explicit operator approval. Do not add API/collector/workspace publisher users to the `docker` group.
- Rust toolchain on the host only if the compatibility gate requires a manual host rebuild from the locked source. The repository never installs host packages.
- No repository/workspace ACL grant or `/home` permission change is a prerequisite for the current workspace metadata bridge deployment.

## Release packaging and compatibility

Releases are root-owned, versioned directories under `/opt/moto-dev-center/releases/<version>-<short-sha>` with `bin/moto-dev-center-api`, `bin/moto-collector`, `bin/moto-workspace-publisher`, `bin/moto-docker-publisher`, `bin/moto-ai-usage-publisher`, `bin/moto-workspace-operator` (manual CLI; no service), `share/web/`, `README.md`, `SHA256SUMS` (including `release.json`), and `release.json`. Packaging rejects symlinks, unsafe roots, and missing compatibility metadata; validation checks checksum paths, root ownership, group/world writability, binary compatibility, and requires/checks the operator binary when `has_workspace_operator: true`. `/opt/moto-dev-center/current` is an atomically switched relative symlink constrained to `releases/`. The operator binary is invoked by absolute path through that release symlink; it is not installed into `PATH`.

Non-privileged packaging example (after `just build`):

```bash
deploy/scripts/package-release.sh \
  --output-root "$PWD/target/production-release" \
  --api-bin target/release/moto-dev-center-api \
  --collector-bin target/release/moto-collector \
  --publisher-bin target/release/moto-workspace-publisher \
  --docker-publisher-bin target/release/moto-docker-publisher \
  --ai-usage-publisher-bin target/release/moto-ai-usage-publisher \
  --workspace-operator-bin target/release/moto-workspace-operator \
  --static-dir web/build \
  --version 0.1.0 \
  --git-commit "$(git rev-parse --short HEAD)" \
  --activate
```

When validation runs as root, binary `--version` self-checks execute unprivileged (`runuser`/`setpriv`) rather than as root. The compatibility self-check prefers the invoking `SUDO_USER` (or the artifact/path owner when no sudo user is available), falling back to `nobody`, so unprivileged artifacts under private home/worktree paths validate without weakening root-execution restrictions or changing `/home` permissions. If DevContainer-built binaries fail Arch compatibility, rebuild the locked source manually on Arch with the host Rust toolchain. Release name retention supports rollback without deleting earlier releases.

## systemd services

Templates live in `deploy/systemd/`:

- `moto-dev-center-collector.service` — runs `moto-collector` as `moto-dev-center-collector` (primary group `moto-dev-center-collector`, supplementary bridge group `moto-dev-center-agent-status`), with `RuntimeDirectory=moto-dev-center` (owned by `User=`/`Group=`, mode `0750`; no unsupported `RuntimeDirectoryGroup`), start-limit directives in `[Unit]`, journald logging, bounded restart, graceful stop timeout, `ProtectSystem=strict`, `ProtectHome=yes`, `InaccessiblePaths` for user `.ssh`/`.pi`/`.gnupg` and `/srv/pi`, `RestrictAddressFamilies=AF_UNIX`, and no Docker socket/group access.
- `moto-dev-center-api.service` — runs `moto-dev-center-api` as `moto-dev-center-api` with supplementary socket group `moto-dev-center-collector`, journald logging, bounded restart, `ProtectSystem=strict`, `ProtectHome=yes`, loopback-only env configuration, and no Docker access. `Wants=`/`After=` order it after the collector without making API availability depend on collector health.
- `moto-dev-center-docker-publisher.service` — optional disabled-by-default Docker metadata publisher (`moto-docker-publisher`) with dedicated non-root account `moto-dev-center-docker-publisher`, primary group `moto-dev-center-docker`, supplementary `docker` group only for this unit, `RuntimeDirectory=moto-dev-center-docker` (`0750`, preserved on stop), root-owned `/etc/moto-dev-center/docker-publisher.env`, `Environment=MOTO_DOCKER_REQUIRE_ISOLATION=1`, empty capability sets, `NoNewPrivileges=yes`, `ProtectSystem=strict`, `ProtectHome=yes`, `PrivateNetwork=yes`, `RestrictAddressFamilies=AF_UNIX`, `ReadWritePaths=/run/moto-dev-center-docker`, and inaccessible `/srv/pi`/`/run/user`/collector runtime/workspace bridge. It is the only production unit with Docker socket/group access and is not enabled/started by install or upgrade.
- `moto-dev-center-workspace-publisher.service` — runs `moto-workspace-publisher` as the unprivileged workspace owner (`moto`) with primary group `moto-dev-center-workspace`. systemd `SupplementaryGroups=` is not used because it extends rather than removes the human user's supplementary group memberships (for example Docker); instead the unit grants only transient `CAP_SETGID CAP_SETPCAP` with `NoNewPrivileges=yes` and `Environment=MOTO_WORKSPACE_REQUIRE_ISOLATION=1`. Before reading project roots or writing snapshots the publisher verifies non-root UID and primary bridge GID, clears all supplementary groups with `setgroups(0, NULL)`, drops `CAP_SETGID`/`CAP_SETPCAP` from the bounding set, clears ambient/permitted/effective/inheritable capabilities, sets and verifies no-new-privileges, and exits non-zero without writing a snapshot if any required isolation step fails. The unit also has `RuntimeDirectory=moto-dev-center-workspace` (`0750`, preserved on stop), `ProtectSystem=strict`, `ProtectHome=read-only`, `ReadOnlyPaths=<owner>/projects`, inaccessible `.ssh`/`.pi`/`.gnupg`/`/srv/pi`/`/run/user`/`/run/moto-dev-center`, `PrivateNetwork=yes`, `PrivateTmp=yes`, `RestrictAddressFamilies=AF_UNIX`, journald logging, bounded restart and graceful shutdown. Collector template in this release has `ProtectHome=yes`, `SupplementaryGroups=moto-dev-center-workspace`, read-only `/run/moto-dev-center-workspace`, and no raw agent group; it never mounts or reads repositories/home directly.

The units use `[Install] WantedBy=multi-user.target`. Environment files are root-owned `/etc/moto-dev-center/api.env`, `collector.env`, `publisher.env`, and `docker-publisher.env` (templates `deploy/systemd/*.env.example`). Install preserves existing env files; upgrade additively migrates missing managed workspace-bridge keys into existing secure collector env files while preserving operator keys and rejects conflicting direct-source/unsafe settings before switching releases.

## Unix socket security

Development defaults are preserved: `MOTO_COLLECTOR_SOCKET` defaults to `/tmp/moto-dev-center-collector.sock` with mode `0600`. Production configures:

- `MOTO_COLLECTOR_SOCKET=/run/moto-dev-center/collector.sock`
- `MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector` (collector primary, API supplementary only)
- `MOTO_COLLECTOR_SOCKET_MODE=0660`

The collector validates that the runtime directory is a real `0750` directory owned by the collector user/group and that the process can access the group before binding. Unit `UMask=0077` plus protected directory permissions ensure no world-accessible window; ownership/mode are applied and verified. Unrelated local users cannot traverse `/run/moto-dev-center` or connect to the socket. Development mode remains `0600`.

## Private network access (Tailscale Serve)

The production API binds only to loopback (`MOTO_DEV_CENTER_HOST=127.0.0.1`, `MOTO_DEV_CENTER_PORT=3000`, `MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true`) and serves the static SPA and API from one origin. Static trees are validated against symlinks/traversal; unknown `/api` routes remain JSON 404.

Tailscale Serve provides HTTPS termination to loopback; restricted tailnet policy example is `deploy/tailscale/acl-example.hujson`. Never enable Tailscale Funnel, a public listener/reverse proxy, or port forwarding. Tailnet policy is the access boundary; no application auth is added by this change.

## Authenticated web job boundary (disabled by default; explicit manual opt-in)

The API includes an authenticated, single-operator web job boundary (intake, lifecycle, step-up approval, side-effect-free manual handoff reads, operator-reported outcomes, and the session-gated `/jobs` UI). Production install/upgrade keeps `MOTO_JOBS_ENABLED=false`; **no default configuration, quality gate, or repository check activates it**, and no new listener, CORS policy, executor, agent launch, Git/shell execution, Docker access, or public exposure is added. Explicit activation requires a single canonical HTTPS `MOTO_JOBS_TRUSTED_ORIGIN`, an operator-generated Argon2id PHC hash (`MOTO_JOBS_PASSPHRASE_HASH`), a canonical `MOTO_JOBS_WORKTREE_ROOT`, bounded session/approval/intake TTLs, and a validated `MOTO_JOBS_STATE_DIR` (`0700` API-user-owned directory with `0600` `jobs.sqlite3` and sidecars, outside `/home` and `/srv/pi`). Missing, plaintext, malformed, over-budget, multi-value, or unsafe configuration fails closed (`503`) without opening job storage, while health, collector, projects, Tasks, AI Usage, and other read-only endpoints remain unchanged. The audit hash chain is **tamper-evident within API-owned storage, not tamper-proof** against a compromised API process, root/owner with database write access, or whole-database replacement.

**Recommended authentication architecture:** application-managed single-operator authentication. Trusted identity-provider (OIDC/SSO) integration and Tailscale identity integration (`Tailscale-User-Login`, forwarded identity headers, or `tailscale whois`) are **rejected as MVP authenticators**: IdP integration adds external availability, callback, secret, and multi-user authorization surface; Tailnet membership and Tailscale Serve are network-access boundaries that depend on tailnet/control-plane state and must not be treated as application authentication. The API must never contact `tailscaled` or trust `Host`, `X-Forwarded-*`, `Forwarded`, `Tailscale-User-Login`, or `X-Forwarded-User` for identity or privilege. Explicit login is required even when accessing the dashboard through Tailscale Serve and even on direct loopback (`127.0.0.1`), where Origin/Content-Type/CSRF checks provide CSRF protection only. Step-up approval is deliberate reauthorization of the same human, **not independent two-person approval**. Application authentication does not defend against a local root/owner host process; document this limitation and never widen API privileges to compensate.

### Secure credential provisioning and bounded Argon2id verification

Generate a high-entropy passphrase (>= 80 bits) and pre-hash it outside the API with Argon2id PHC (`$argon2id$v=19$m=65536,t=3,p=1$<salt>$<hash>`; memory 32..256 MiB, iterations 1..10, parallelism 1..4, salt >= 16 bytes, hash >= 32 bytes). Store only the PHC string in root-owned `0640` `/etc/moto-dev-center/api.env` or an API-user-owned `0600` secret file; never commit, log, or store it in browser storage, and never pass plaintext via environment. Startup rejects missing, plaintext, non-Argon2id, malformed, or over-budget PHC parameters fail-closed (`503`) without opening job storage.

Verification is constant-time behind `MOTO_JOBS_ARGON2_MAX_CONCURRENCY` (default 2, max 4), `MOTO_JOBS_ARGON2_MAX_MEMORY_KIB` (default 65536, max 262144), and `MOTO_JOBS_ARGON2_TIMEOUT_MS` (default 2000, max 10000), with bounded login body (`8 KiB`) and failed-attempt lockout (`MOTO_JOBS_MAX_FAILED_LOGINS` default 5, `MOTO_JOBS_LOCKOUT_SECS` default 300). Saturation or lockout returns a uniform `429` with no session created. Sessions store only SHA-256 token hashes and CSRF hashes, bound to `credential_hash_digest` (SHA-256 of the active PHC string), with `__Host-moto_job_session` cookies (`HttpOnly; Secure; SameSite=Strict; Path=/`), idle (`MOTO_JOBS_IDLE_TTL_SECS`, default 900, max 3600) and absolute (`MOTO_JOBS_ABS_TTL_SECS`, default 28800, max 86400) expiry, and session-bound `X-Moto-CSRF-Token`.

### Owner-only jobs database permissions

`/var/lib/moto-dev-center-jobs` (or the explicitly configured `MOTO_JOBS_STATE_DIR`) SHALL be a real non-symlink directory owned by the API service user with mode `0700`; `jobs.sqlite3` and `-wal`/`-shm` sidecars SHALL be regular files owned by that user with mode `0600`. `JobStore::open` validates absolute path, non-symlink, owner UID, modes, and schema version before opening and refuses unsafe or newer-schema storage fail-closed. The database is **separate** from `/var/lib/moto-dev-center-tasks` (`tasks.sqlite3`) and AI usage storage; collector, workspace publisher, Docker publisher, and AI usage publisher have no read or write grant. The API systemd unit keeps `UMask=0077`, `ProtectSystem=strict`, `ProtectHome=yes`, `NoNewPrivileges=yes`, loopback-only bind, no capabilities, and no Docker/tmux/SSH agent access. No ACL, chown, wildcard `safe.directory`, account, group, or socket grant is created by repository automation.

### Explicit activation and disablement (manual operator action only)

Before first Jobs activation, **retain a genuinely compatible rollback release** (see below). Then:

1. Verify restrictive Tailnet policy, tailnet-only Tailscale Serve HTTPS to the loopback API, and Funnel/public listeners disabled.
2. Generate the Argon2id PHC hash outside the API and place only the PHC string in a root-owned `0600` regular non-symlink file; never pass hash contents in argv, environment on a command line, logs, or output.
3. Preview with `deploy/scripts/deploy-production.sh configure --enable-jobs --jobs-trusted-origin https://<canonical-host> --jobs-worktree-root <canonical-dir> --jobs-credential-file <root-owned-0600-file> --accept-single-operator-tailnet-trust --dry-run`, then run the same command without `--dry-run` as an explicit root operator action. It validates the single canonical HTTPS origin, canonical worktree root, PHC bounds, bounded TTL defaults, API-owned `0700` jobs state directory, and rendered conditional `StateDirectory=moto-dev-center-jobs`/`StateDirectoryMode=0700` unit directives (`systemd-analyze verify`), writes only managed `MOTO_JOBS_*` keys while keeping `MOTO_DEV_CENTER_HOST=127.0.0.1` and `MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true`, restarts only `moto-dev-center-api`, and runs bounded loopback verification (`/api/health` `200 ok`, `/api/auth/session` `authenticated: false`, `/api/jobs` `401`). Any failure restores exact prior API environment, unit, and service enablement/activity state while preserving job data.
4. Confirm `/api/tasks` and `/api/ai-usage` keep their prior behavior and `/api/workspace-operations/*` remains JSON 404; `deploy/scripts/deploy-production.sh status` reports `jobs_enabled=true` and `jobs_trusted_origin_configured=true` without printing secrets.
5. Disablement is `deploy/scripts/deploy-production.sh configure --disable-jobs`: clear managed `MOTO_JOBS_*` keys, remove the jobs `StateDirectory` directive, restart only the API, and verify `/api/auth/session` and `/api/jobs` return `503 jobs_disabled` while preserving `jobs.sqlite3`, the `0700` state directory, the operator's separate credential file, and unrelated services.

Repository automation (`just check`, `just build`, `just smoke-dev`, fixture tests) never performs these steps; `deploy/` defaults keep `MOTO_JOBS_ENABLED=false` and blank managed keys.

### Credential rotation and session revocation

- **Rotation:** generate a new Argon2id PHC hash in a root-owned `0600` file, run `deploy/scripts/deploy-production.sh configure --rotate-jobs-credential --jobs-credential-file <file>` (only the managed `MOTO_JOBS_PASSPHRASE_HASH` value is replaced without exposing it in argv/logs, and only `moto-dev-center-api` restarts). On startup, `revoke_sessions_except_credential` deletes all sessions whose `credential_hash_digest` differs from the active hash, invalidating every existing session and old approving session; handoff/outcome requests bound to old sessions fail `403 approval_scope_mismatch` / `job_replay_unauthorized`. Destroy superseded secret material after verifying login with the new credential.
- **Single-session revocation:** logout deletes the session immediately; a successful login rotates and invalidates prior sessions for the single operator.
- **Emergency revocation:** stop `moto-dev-center-api`, delete rows from the API-owned `sessions` table in `jobs.sqlite3` (static backup first), verify file ownership/modes remain unchanged, and restart. Never expose a web endpoint for bulk revocation.

### Backup and restore of the jobs database

Take a consistent owner-safe online backup before upgrades, schema changes, or maintenance. Root coordinates only; **root never opens a live production SQLite database or its WAL/SHM sidecars as a SQLite connection**, never reads job instructions or session secrets, and never overwrites an earlier reviewed verifier copy. The reviewed verifier `scripts/dr-backup-verify.py` (SHA-256 `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`) runs an owner-UID worker with `mode=ro&query_only=ON` into private owner-only staging, validates SHA-256, `PRAGMA integrity_check`, `PRAGMA foreign_key_check`, `PRAGMA user_version` (currently `1`, defined by `SCHEMA_VERSION` in `crates/api/src/jobs/store.rs`), and isolated restore, then preserves only a `0600 root:root` no-follow copy in protected `/var/backups/moto-dev-center` (`0700`). Provision the reviewed copy conditionally into the **new** versioned directory `/usr/local/lib/moto-dev-center/dr-review-jobs-v1` (`0700 root:root`, `0500 root:root` file, hash gate before execution) following `docs/dr-backup-restore-runbook.md`; earlier reviewed copies (`dr-review`, `dr-review-v2`, `dr-review-v7`, `dr-review-v8`) and their historical evidence remain untouched.

```bash
LABEL="$(date -u +%Y%m%dT%H%M%SZ)"
PY=/usr/bin/python3
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
VERIFIER_PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
# Conditional reviewed-copy provisioning and hash gate: docs/dr-backup-restore-runbook.md
printf '%s  %s\n' "$VERIFIER_PIN" "$REVIEWED_DIR/dr-backup-verify.py" | sudo sha256sum -c -

sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_DIR/dr-backup-verify.py" preflight --jobs-only \
  --jobs-db /var/lib/moto-dev-center-jobs/jobs.sqlite3 \
  --expected-jobs-schema 1 --expected-jobs-owner moto-dev-center-api --label "$LABEL"

sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_DIR/dr-backup-verify.py" verify --jobs-only \
  --jobs-db /var/lib/moto-dev-center-jobs/jobs.sqlite3 \
  --expected-jobs-schema 1 --expected-jobs-owner moto-dev-center-api --label "$LABEL"
```

Omit `--jobs-only` to include `tasks.sqlite3` and `usage.sqlite3` in the same owner-worker verification. Isolated restore verification runs only in a private temporary directory created by the verifier and is removed on completion; **live production Jobs database replacement is out of scope and is not claimed by isolated restore evidence**. Recovery from a corrupted or schema-incompatible database uses a separately approved maintenance window: stop only the API, take a fresh owner-safe backup, reconcile stale `-wal`/`-shm` sidecars, restore an API-user-owned `0600` `jobs.sqlite3` from a verified backup without opening live state as root, run `PRAGMA integrity_check` and `PRAGMA user_version` as the API user, and restart only the API after checks pass. Audit events remain tamper-evident within API-owned storage only; backups and host root remain outside that boundary. No automatic purge or hard delete exists in the MVP.

### Upgrade, rollback, and preservation of Tasks / AI Usage state

`jobs.sqlite3` is independent of `tasks.sqlite3` and AI usage storage. Install, upgrade, disablement, rollback, and default uninstall never migrate, delete, or read job/task/AI usage contents or change ownership/modes. An older API release that lacks job support leaves `jobs.sqlite3` untouched and reports job endpoints disabled; a newer API release encountering a `PRAGMA user_version` greater than its supported `SCHEMA_VERSION` refuses job reads/writes (`job_storage_schema_incompatible`) without altering the file.

Release manifests derive `job_schema_version` from `crates/api/src/jobs/store.rs::SCHEMA_VERSION`. Before release activation, the deployment reads `PRAGMA user_version` from any existing `jobs.sqlite3` read-only as its non-root owner, regardless of `MOTO_JOBS_ENABLED`. Missing or incompatible declarations fail closed. When no Jobs database exists, older retained releases without `job_schema_version` remain usable. Existing Tasks and AI Usage rollback guards and recovery procedures are unchanged.

#### Jobs schema compatibility baseline (Release A)

Release A ships existing Jobs authentication and manual handoff, but no owner runner, execution endpoints, or forward-migration command. A new Jobs database initializes at schema 1; starting or restarting against an existing schema 1 or 2 leaves its schema unchanged, even if `MOTO_JOBS_EXECUTION_ENABLED` is present. Existing schema-2 execution evidence is retained, not made actionable by Release A.

Checksummed metadata declares `job_schema_existing_min_version: 1`, `job_schema_version: 2` (highest existing schema supported), and `job_schema_startup_migration_target: null`. This intrinsic policy allows an ordinary upgrade from a schema-1-only release without a migration override. Legacy declarations of a higher schema still imply possible startup migration and are refused for an ordinary transition. Use the reviewed deployment script that understands the new fields (it needs Python 3 for the policy check); do not edit a retained manifest to force a transition.

The deployment reads the live schema as the non-root database owner before switching releases, revalidates any protected staged copy, and checks the schema again after activation, including once a started API is ready. An unexpected schema change or unverified recovery compatibility leaves the selected release link in place. The script reports `recovery incomplete`, attempts to stop and disable only the API, and retains the release artifacts, Jobs database and sidecars, and any unit/env backups. It does not downgrade or restore the database.

##### Operator recovery after `recovery incomplete`

1. Keep the API down. Check `systemctl show -p ActiveState -p SubState -p MainPID -p UnitFileState moto-dev-center-api.service` and confirm there is no running API process and the unit is disabled. If the script could not confirm stop/disablement, an authorized operator must stop and disable that unit before continuing. Do not restart the stack or rerun the failed deployment as a recovery shortcut.
2. Record the selected `current` target, previous release, reported schema, and retained unit/env backup paths. Save deployment diagnostics without disclosing environment values or credential material. Preserve `jobs.sqlite3`, `-wal` and `-shm` sidecars, owner-only permissions, and both release trees. Use the reviewed Jobs schema reader below as the database's non-root owner to confirm `PRAGMA user_version` read-only. Do not open the live database as root, force `user_version`, remove sidecars, or replace state. If schema or integrity cannot be confirmed, leave the API stopped and use the separately approved Jobs backup/restore runbook.
3. Identify an independently verified retained release that can open the observed schema without migrating it; check its provenance, manifest, checksums, and binaries. A schema-1-only release is not a candidate on schema 2, and the still-selected artifact is not trusted merely because `current` points to it. With the reviewed tooling, use `validate --release <candidate>` and `rollback --dry-run --release <candidate>` to check the proposed selection. If a check fails or no compatible release can be verified, leave the API stopped and disabled. Do not edit release metadata, bypass the guards, or switch `current` by hand.
4. Obtain separate approval before selecting the compatible release or restoring any unit/env configuration. Compare the saved and current files against the verified candidate rather than copying backups wholesale. After selecting the candidate through the reviewed procedure and validating the resulting unit/env, explicitly start the API and restore its intended enablement. Verify health, authenticated Jobs/manual handoff, and the unchanged Jobs schema as its owner. Treat any failed check as incomplete recovery, not a successful rollback.

##### Release A baseline acceptance (isolated only)

The accepted baseline retains authenticated Jobs, approval and manual handoff, including operator-reported outcomes. It opens existing schemas **1 and 2**, initializes a new store at **1**, and refuses unknown newer versions. Isolated fixtures verified repeated process restarts with `MOTO_JOBS_EXECUTION_ENABLED=true` (inert in Release A), session/approval reuse, and preservation of execution-grant/attempt rows and the audit chain. They also verified safe recovery while schema 1 is unchanged, refusal of schema-1-only rollback after an injected schema advance, and fail-closed behavior for invalid or unchecksummed startup policy. Release A has no execution routes, runner, activation command, or forward migration path.

| Check | Result |
| --- | --- |
| `just check` | Passed: 384 Rust tests, 277 Bun tests, and Svelte diagnostics with zero errors or warnings. |
| `just deploy-check` | Passed: 112 deployment tests. The separate real distinct-UID fixture was skipped in the unprivileged run. |
| `just build` and local `validate --artifact-only` | Passed: release binaries and static SPA built; the checksummed local package validated with Jobs schema range 1–2, startup migration target `null`, and no runner. |
| `just smoke-dev` | Passed: loopback API health, frontend, and isolated Tasks smoke checks; no smoke listeners remained. |
| `openspec validate add-owner-mediated-job-execution --strict` | Passed. Only the three Release A tasks are complete; the change remains active. |

These results are from local builds and isolated fixtures. They are not evidence of native production deployment, migration, recovery, rollback, activation, or restore.

The later execution release must retain a genuinely independent, schema-2-tested Release A and require separate authorization for offline migration and execution activation. Preparing an artifact, or validating isolated fixtures, is not evidence of production application rollback, live migration, or restore.

**Retain a genuinely compatible rollback release before first Jobs activation:** because rollback to a legacy retained release lacking `job_schema_version` is refused once `jobs.sqlite3` exists, prepare and stage a compatible release declaring the current `job_schema_version` before enabling Jobs. If an older source commit must be retained as a fallback, package it under a **new release name** from its original source checkout using `deploy/scripts/package-release.sh --source-repo <original-checkout> --release-name <name>` (never edit retained manifests or checksums), stage it with `stage --source-root ... --release <name>`, and verify its `release.json` supports the live `PRAGMA user_version` without requiring a forward migration. Keep that release alongside the active release until a documented, separately approved rollback; if the live schema advances beyond a retained fallback's supported version, package a new compatible fallback before rollback or use the documented verified backup/isolated-restore procedure.

### Private reviewed-checkout Jobs schema reader

Release `0.1.0-f3ce86b` exposed a tooling-only failure in which `read_jobs_schema_version` dropped to the Jobs database owner before Python opened `deploy/scripts/read-jobs-schema-version.py`. A checkout ancestor such as `/home/moto` with mode `0700` therefore caused `Permission denied` before credential mutation. The fixed coordinator validates the helper as a regular non-symlink, non-group/world-writable file without symlink components, opens **only that reviewed source** through shell stdin redirection before privilege dropping, and invokes `python3 -I -` directly, through `setpriv`, or through `runuser`. Python never opens the helper path as the database owner. The helper still verifies its expected non-root effective UID and owner-only database/sidecars before using the read-only SQLite URI; missing/unreadable/unsafe helpers and invalid schema versions fail closed with only sanitized integer success output. No directory mode, ACL, account, group, repository grant, or production privilege changes are needed.

For the `runuser` fallback, the coordinator does not use the non-portable numeric `#UID` form rejected by Arch Linux. It resolves the numeric owner with `getent passwd UID`, requires exactly one canonical account entry, repeats the lookup by account name, and requires the identical entry and exact non-root UID before invoking `runuser --user "$owner_account"`. Missing, ambiguous, malformed, root, or mismatched mappings abort before Python or SQLite execution. The preopened stdin source and owner-only SQLite checks are unchanged.

This fix changes deployment tooling and tests only, not application binaries or the Jobs schema. **A new application release is not required:** invoke the reviewed fixed script from the private reviewed checkout against retained release `0.1.0-f3ce86b`. A future normal release may include the source fix but is not a prerequisite.

The real distinct-UID regression is intentionally separate from simulated deployment fixtures. It creates only temporary synthetic state, uses the existing non-root `nobody` account (override with `MOTO_JOBS_SCHEMA_TEST_USER`), asserts canonical forward/reverse passwd resolution, proves the old helper-path open is denied beneath a root-owned `0700` source ancestor, then proves both real `setpriv` and named-account `runuser` stdin launches return exactly schema `1` without changing ownership/modes. It also covers missing-helper and invalid-schema failure without skipping either privilege path when run as root. It creates no accounts and touches no production path, credential, or service. Run it explicitly on the native host after reviewing the test:

```bash
REPO=/home/moto/projects/moto-dev-center
sudo env MOTO_JOBS_SCHEMA_TEST_USER=nobody \
  python3 -m unittest discover -s "$REPO/tests" \
  -p 'jobs_schema_owner_uid_fixture.py' -v
```

#### Native Arch Linux distinct-UID fixture acceptance (2026-12-28, operator-confirmed)

The regression history is retained: the original owner-UID helper-path execution failed with `Permission denied` beneath the private checkout before credential mutation, and the follow-up native fixture passed `setpriv` but failed `runuser` because Arch rejected `runuser: user #65534 does not exist or the user entry does not contain all the required fields`. Those failures define the two regression controls; they are not rewritten as successes.

After preopened stdin helper execution and canonical forward/reverse account resolution were implemented, the operator confirmed the isolated native Arch Linux fixture result:

```text
Ran 1 test in 0.383s
OK
EXIT_CODE=0
```

Both real `setpriv` and named-account `runuser` passed all native assertions, including the `0700` source-ancestor denial control, actual distinct worker UID, exact integer output, fail-closed invalid schema behavior, and ownership/mode preservation. This is fixture-only tooling acceptance: **production credential rotation has not passed and is not claimed**, and this record does not claim a production service restart, deployment, or other production mutation.

Routine unprivileged `just deploy-check` reports this one real-UID test as **skipped**, never as passed. The following native commands are explicit operator actions, are not run by repository automation, and are limited to read-only inspection or non-mutating `--dry-run` validation. `REPO` must name the reviewed fixed checkout. Using the active retained release for upgrade/rollback previews intentionally exercises their schema guards without selecting a different release or activating anything:

```bash
REPO=/home/moto/projects/moto-dev-center
RELEASE=0.1.0-f3ce86b
DEPLOY="$REPO/deploy/scripts/deploy-production.sh"
API_STARTED_BEFORE="$(systemctl show -p ActiveEnterTimestamp --value moto-dev-center-api.service)"

# Read-only release/configuration/security inspection.
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" status
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" validate --release "$RELEASE"
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" verify

# Non-mutating schema-guard and transaction previews; no release switch or restart.
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" upgrade --dry-run --release "$RELEASE"
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" rollback --dry-run --release "$RELEASE"

# Optional credential-rotation preview only. Separately provision a valid next
# Argon2id PHC as root-owned 0600 /root/moto-jobs-next.phc without printing it.
# This dry-run reads validation inputs but does not rotate or restart anything.
sudo env MOTO_HUMAN_USER=moto "$DEPLOY" configure \
  --rotate-jobs-credential --jobs-credential-file /root/moto-jobs-next.phc \
  --dry-run

# Read-only confirmation that no API restart occurred during these previews.
API_STARTED_AFTER="$(systemctl show -p ActiveEnterTimestamp --value moto-dev-center-api.service)"
test "$API_STARTED_BEFORE" = "$API_STARTED_AFTER"
printf 'API start timestamp unchanged: %s\n' "$API_STARTED_AFTER"
```

Do not remove `--dry-run` as part of verification. Actual upgrades, rollback, or credential rotation require separate operator approval and are not acceptance steps for this tooling fix.

### Development acceptance record (2026-12-27, operator-confirmed)

Operator-confirmed acceptance in the actual isolated HTTPS Jobs UI (`scripts/jobs-ui-preview.py`, loopback-only temporary certificate, temporary test credential, fixture discovery data, temporary `jobs.sqlite3`): login, create `fix_bug` draft, review (revision `1 → 2`), step-up approval (revision `2 → 3`), display manual handoff bundle, record operator outcome (revision `3 → 4`), terminal `handed_off` state with operator-reported provenance and no API-verified execution claim, logout and protected job UI behavior, and dark-theme visual acceptance. Full security rejection matrix, idempotency/replay/expiry tests, `just deploy-check`, `just smoke-dev`, `just check`, and `just build` passed. **No native workspace commands or agents were executed.** This is isolated development acceptance evidence, not native production activation or verification; production job access remains disabled by default.

**Remaining native production-activation prerequisites:** release manifest metadata, owner-safe schema guards, transactional activation/disablement/rotation, and owner-UID online backup/isolated restore verification are implemented for repository fixtures, but **no native activation, live security verification, live restore, uninstall, or reboot drill has been performed**. Before enabling `MOTO_JOBS_ENABLED=true` on the host, an operator must separately approve and record: retained compatible rollback release preparation, restrictive Tailnet policy and tailnet-only Serve verification, reviewed verifier copy provisioning in `dr-review-jobs-v1`, fresh owner-safe backup and isolated restore evidence, explicit `--enable-jobs` activation with endpoint/security checks, credential rotation and session revocation checks, and unperformed/boundary notes. None of these native steps is performed or claimed by repository automation.

## Docker monitoring security

Docker monitoring is disabled by default (`MOTO_DOCKER_ENABLED=false`, blank `MOTO_DOCKER_METADATA_DIR`, Docker publisher unit disabled/inactive). Default production units grant no Docker socket access or `docker` group membership to API, collector, or workspace publisher; `/var/run/docker.sock` is never mounted into the API/collector/workspace publisher/DevContainer. The only approved activation path is the explicit dedicated Docker metadata publisher and restricted one-way snapshot bridge described above, which still requires operator acceptance of root-equivalent Docker socket risk. No generic Docker API proxy or remotely callable gateway exists. `deploy-production.sh verify` checks default-disabled state and, when explicitly activated, publisher live isolation plus denial of Docker socket access for API, collector, and workspace publisher via `verify-docker-publisher-isolation.sh`; it never modifies host state.

## Deployment operations

All host-mutating actions require root and explicit operator invocation; `--dry-run` previews validation/planned actions without changes. Validation runs before service changes and aborts on incompatible release, non-loopback API host, unsafe socket/bridge settings, missing required host paths, direct collector Docker enablement, or unapproved/invalid Docker publisher/bridge configuration. Release staging/activation, env/account setup, and `systemd-analyze verify` run transactionally after release activation with diagnostics/warnings visible. Failures normally roll back the symlink, newly staged release, env/unit files, runtime directory, and newly created accounts/groups. If the Jobs schema changed unexpectedly or compatible recovery cannot be verified, follow the Release A operator recovery procedure above instead. `--no-start` skips `systemctl` reload/enable/start calls.

```bash
# Validate current/requested release and installed/planned configuration (read-only)
deploy/scripts/deploy-production.sh validate --release 0.1.0-586e48b

# Validate and atomically stage an inactive release without activation
sudo deploy/scripts/deploy-production.sh stage --source-root target/production-release --release <name>

# Preview stage validation and planned publish actions without modifying host state
deploy/scripts/deploy-production.sh stage --dry-run \
  --source-root target/production-release --release <name>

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

# Task management is disabled by default in production; explicit opt-in requires a single
# canonical HTTPS origin and explicit Tailnet-policy/single-operator trust confirmation.
# Activation writes only managed API env/unit state, provisions the API-owned 0700 task directory,
# verifies rendered unit security, and rolls back modified API artifacts on failure.
sudo deploy/scripts/deploy-production.sh configure \
  --enable-tasks --tasks-trusted-origin https://<tailnet-host>.<tailnet>.ts.net \
  --accept-single-operator-tailnet-trust
# Disablement removes API task access/write directive, reports disabled, and preserves task data.
sudo deploy/scripts/deploy-production.sh configure --disable-tasks

# Explicit Docker monitoring activation/disablement (operator risk acceptance; default off)
sudo deploy/scripts/deploy-production.sh configure \
  --enable-docker-monitoring --accept-docker-socket-risk
sudo deploy/scripts/deploy-production.sh configure --disable-docker-monitoring

# Status and security/health verification (read-only, may inspect live services)
deploy/scripts/deploy-production.sh status
sudo deploy/scripts/deploy-production.sh verify

# Roll back to retained compatible release (previous newest by default, or --release)
sudo deploy/scripts/deploy-production.sh rollback [--release <old-name>] [--no-start]

# Uninstall: stops/disables and removes deployment units only by default
sudo deploy/scripts/deploy-production.sh uninstall [--purge-release-root] [--remove-accounts]
```

`stage --source-root DIR --release NAME` is the dedicated inactive staging procedure. It requires root for actual publishing and a non-mutating `--dry-run` previews validation/planned staging without creating directories or changing files. It reuses the release resolution and validation helpers, checks release names and canonical paths, rejects symlink traversal/path escapes/non-regular entries, validates checksums, manifest metadata, safe permissions, required artifacts, and binary compatibility on both the source and the root-owned staged copy (running compatibility self-checks under the invoking unprivileged identity rather than root or an unrelated account that cannot traverse private artifact paths), and only then atomically publishes with no-clobber semantics so existing releases and concurrent attempts cannot be overwritten. Failed transactions remove only their own staging directory and newly created empty deployment directories; success is reported only after final validation. Staging never activates the release or modifies the current release symlink, services, accounts, configuration, credentials, databases, or unrelated state.

`upgrade --source-root` accepts an unprivileged packaged release root, copies it into a root-owned staging directory under the deployment releases path, verifies checksums, manifest compatibility, and binary compatibility, validates migrated environment files and rendered systemd units against the staged release, and only then switches the `current` release symlink. Any failure before or after activation rolls back the current symlink, staged release, unit files, and environment files to their pre-upgrade state while retaining prior releases; `validate --artifact-only --source-root ...` checks package structure and binary compatibility without reading production environment files.

Rollback reuses the same deployment transaction: before mutating it captures the current release reference, deployment env/unit files, and applicable service enabled/active states; if activation, legacy service disablement, configuration/unit rewrite, service reload/restart, or post-activation verification fails, it restores those artifacts/states and reports the failure phase, unresolved recovery failures, and manual recovery guidance without touching task/AI usage databases, credentials, retained releases, or unrelated services. After activation and restarts it runs bounded health verification covering applicable deployment service activity and loopback `/api/health`; bounds are configurable via `MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS` (default 15, 1..120), `MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS` (default 1, 0..10), and `MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS` (default 30, 1..300). Automatic recovery also runs the same bounded verification of the restored service enabled/active states and loopback health; recovery confirmation is printed only when that verification passes. `--no-start` skips service mutations and live health checks without claiming live service verification. Recovery failures are reported explicitly with non-zero exit and sanitized manual recovery instructions, and the transaction never removes retained releases or grants new access to persistent state.

Before rollback mutation, deployment reads only `PRAGMA user_version` (read-only) for an existing task or AI usage database and compares it to `task_schema_version`/`ai_usage_schema_version` declared in the target release manifest. A database schema newer than the target release supports, a target manifest without the required declaration, or a target that could migrate a database beyond what the previous release manifest declares it can open is refused before changing release/config/services; the last check preserves compatibility in the automatic recovery direction. Releases packaged by the current tooling derive these schema fields from the source checkout's `SCHEMA_VERSION` constants. Older retained releases lacking these fields (including `0.1.0-761bcd7`) are refused fail-closed when a relevant database exists; do not edit retained manifests or copy schema fields into them. Native maintenance-window rollback/re-upgrade and other disruptive disaster recovery drills remain separate explicitly approved manual verification tracked by `verify-disaster-recovery`; fixture tests do not perform or claim those native drills.

### Preparing a compatible fallback release from retained source

If an older retained release lacks schema metadata, prepare a new, separately named release from its original source commit without modifying the retained release or manifest:

1. In a temporary checkout/worktree of the original source commit (for example `761bcd7` for `0.1.0-761bcd7`), verify the schema constants (`SCHEMA_VERSION` in `crates/api/src/tasks/store.rs` and `crates/ai-usage-publisher/src/store.rs`) and compare them read-only with the live `PRAGMA user_version` values before proceeding. Do not force a fallback when the original source supports an older schema than the live database.
2. Build the release binaries and static SPA natively for the host from that commit using the locked dependencies; container-built binaries that fail host compatibility checks must not be used.
3. From the current trusted repository, run `deploy/scripts/package-release.sh` with `--source-repo <temporary-original-checkout>`, explicit `--api-bin`/`--collector-bin`/`--publisher-bin`/`--docker-publisher-bin`/`--ai-usage-publisher-bin`/`--workspace-operator-bin` and `--static-dir` pointing at those original-commit builds, and a new `--release-name <unique-fallback-name>` (for example `0.1.0-761bcd7-fallback`). Do not pass `--activate`; the packaging tool reads schema metadata from the original source checkout and records truthful `task_schema_version`/`ai_usage_schema_version` values without overwriting an existing retained release directory.
4. Validate the new release read-only with `deploy/scripts/deploy-production.sh validate --release <unique-fallback-name>` and confirm the original retained release manifest/checksums are unchanged. If the original source schema is compatible, rollback can use the fallback release; otherwise use a compatible release or the documented backup/restore procedure. Remove the temporary build checkout/worktree only after review.

### Automated verification record and remaining native limitations (`harden-deployment-recovery`)

Recorded local automated verification for the deployment recovery hardening (no host deployment, sudo, live credentials, or production access):
- `just check` passed (186 tests, including the deployment fixture suite and frontend/backend quality checks).
- `just build` passed.
- `just deploy-check` passed (syntax checks plus 76 deployment fixture tests).
- `openspec validate harden-deployment-recovery --strict`, `openspec validate --specs --strict`, and `git diff --check` passed.

Fixture evidence covers transactional rollback activation/disable/restart failure recovery, bounded post-activation and post-recovery health verification failures, recovery failure reporting and independent restoration, schema guards for task and AI usage databases in both rollback/recovery directions, legacy unmetadata release refusal, compatible fallback release packaging from source metadata, and preservation of task/AI databases, credentials, local input, retained releases, and unrelated service states. Tests use temporary roots, fake systemctl/curl, and temporary SQLite databases only.

Remaining native verification limitations (not performed or claimed by this change):
- Real systemd service activation, enablement/disablement, restart, and automatic recovery behavior on the native Arch host.
- Live SQLite task/AI schema reads, migrations, and recovery behavior against production databases, including the schema-migration recovery guard with real release binaries.
- Bounded loopback `/api/health` and post-recovery service health behavior against real running services.
- Natively building a fallback release from an original source commit and executing a real retained-release rollback/re-upgrade or failure drill.

These remain explicit operator-approved maintenance-window activities tracked by `verify-disaster-recovery`, whose 19 native drill tasks remain unchecked and unclaimed.

Install/upgrade create deployment-owned service accounts/groups (`moto-dev-center-api`, `moto-dev-center-collector` socket group, `moto-dev-center-agent-status` bridge group—even though the Pi bridge is disabled—`moto-dev-center-workspace` group, and dedicated `moto-dev-center-docker` group/`moto-dev-center-docker-publisher` account), `/run/moto-dev-center`, `/etc/moto-dev-center`, and units. They never install packages, modify global Workmux/Pi configuration, alter Tailscale, activate Docker monitoring, add accounts to the `docker` group, or change repository/home permissions. Rollback switches/revalidates binaries/static assets and restarts services; it does not downgrade unit templates/env/Tailscale policy. Rollback to a retained release without `moto-docker-publisher` disables/stops the Docker publisher, removes collector Docker bridge additions, and preserves system/workspace monitoring. Uninstall stops/disables/removes deployment units (including Docker publisher when deployed), removes empty bridge directories, and preserves releases/env/accounts/Tailscale/DevContainers/repositories/host Docker configuration unless explicit flags remove deployment-owned release/accounts.

## Task management deployment (disabled by default, explicit opt-in)

Task management is **disabled by default in production**. Fresh installs and upgrades keep `MOTO_TASKS_ENABLED=false`, blank `MOTO_TASKS_STATE_DIR`, and blank `MOTO_TASKS_TRUSTED_ORIGIN` in `api.env`, and the rendered API systemd unit contains no task `StateDirectory`/`StateDirectoryMode` directive. Upgrade preserves only an already explicitly enabled valid configuration and never enables tasks implicitly. The API itself also fails closed: task endpoints return a structured disabled error by default, and an enabled configuration without a single valid canonical trusted origin or safe owner-only storage reports configuration/storage unavailable while existing health/collector/read-only endpoints continue serving.

### Explicit activation and disablement

Only the explicit operator command activates production task access:

```bash
sudo deploy/scripts/deploy-production.sh configure \
  --enable-tasks --tasks-trusted-origin https://<tailnet-host>.<tailnet>.ts.net \
  --accept-single-operator-tailnet-trust
```

Activation refuses before changing files/services unless all of the following hold: `--enable-tasks` is present, exactly one canonical HTTPS origin is supplied (`https://host[:port]` with no path, query, fragment, userinfo, wildcard, list, or control/whitespace), and `--accept-single-operator-tailnet-trust` explicitly confirms a restrictive Tailnet access policy plus localized trust assumptions. The configured value should be the exact browser-origin host used through Tailscale Serve HTTPS (the trusted origin is compared exactly; it is never derived from `Host` or `X-Forwarded-*` headers). Activation refuses unsupported/combined options and unsafe existing state paths (symlink, wrong owner, group/world mode). It provisions or validates `/var/lib/moto-dev-center-tasks` owned by the `moto-dev-center-api` user with mode `0700`, renders exactly `StateDirectory=moto-dev-center-tasks`/`StateDirectoryMode=0700` on the API unit, writes only managed task keys and the API unit, restarts only affected API service state when not `--no-start`, verifies rendered unit/security, and transactionally restores modified API env/unit/service artifacts on failure while preserving existing task data and unrelated services. Other units and environments never receive task state paths or `MOTO_TASKS_*` configuration.

Disablement is explicit and preserves data:

```bash
sudo deploy/scripts/deploy-production.sh configure --disable-tasks
```

This clears enablement/origin/state path, removes the API task state-directory write directive, restarts only changed API state, reports task endpoints disabled, and leaves the task database/state directory and unrelated services untouched. Install/upgrade keep tasks disabled unless an operator has explicitly activated them; rollback and uninstall preserve the task state directory/database.

### Security trust boundary (single-operator, CSRF is not authentication)

The task write boundary is part of the existing loopback-only API + tailnet-only Tailscale Serve HTTPS model; it does not add a listener, public proxy, Funnel rule, port forwarding, wildcard CORS, or cross-origin write path. All task mutation methods require exactly one `Origin` header equal to the explicitly configured canonical origin and `Content-Type: application/json` (optional charset). Missing, `null`, empty, malformed, multiple, foreign, or mismatched origins fail with HTTP 403 before body parsing/mutation; non-JSON bodies fail with HTTP 415; no permissive CORS headers or preflight are emitted. `Host`, `X-Forwarded-Host`, `X-Forwarded-Proto`, `Forwarded`, and other headers are never used to derive or expand trust. GET/HEAD task routes are strictly read-only; no task state changes through GET or query strings.

**CSRF protection is not authentication.** The MVP is explicitly a single-operator deployment with no implicit user identity, login/sessions, roles, task owners/assignees, or multi-user authorization claims. Any client permitted by the private network/Tailnet policy and able to send the configured Origin can mutate tasks. Before activation the operator must confirm the active Tailscale policy restricts access to the intended single operator and trusted devices/users, verify Tailscale Serve remains tailnet-only with Funnel/public listeners disabled, and document the localized trust assumptions. Do not expose this writable API beyond a trusted tailnet or use it for multi-user workloads without authentication/authorization design first.

### State isolation and API-only write access

When enabled, the API service user owns `/var/lib/moto-dev-center-tasks` (`0700`) with `tasks.sqlite3` and sidecar files mode `0600`; the only task write path is that dedicated directory via the conditional API `StateDirectory`. Existing API sandboxing (`ProtectSystem=strict`, `ProtectHome=yes`, `NoNewPrivileges=yes`, `UMask=0077`, loopback bind, restricted socket group, no capabilities, no Docker/tmux/SSH access) remains unchanged. Collector, workspace publisher, Docker publisher, and AI usage publisher units/environments have no task state path/group/read or write access; task storage is separate from AI usage storage. `/home` permissions/ACLs, repositories, DevContainers, and unrelated services are never modified.

### Backup, restore, upgrade, rollback, and uninstall procedure

Deployment automation never migrates, deletes, or prunes task data and never reads task contents. API startup applies pending schema migrations transactionally and preserves rows; a failed migration rolls back, and an older binary encountering a newer schema refuses task reads/writes without altering the file. Take a manual consistent backup before schema-changing upgrades (operator root action, outside repository/state directory; never inspect task contents unnecessarily):

```bash
# Manual pre-upgrade backup with the API stopped for a consistent file copy
sudo systemctl stop moto-dev-center-api.service
sudo install -d -m 0700 -o root -g root /var/backups/moto-dev-center
sudo sqlite3 /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  ".backup '/var/backups/moto-dev-center/tasks-<release>-$(date -u +%Y%m%dT%H%M%SZ).sqlite3'"
sudo systemctl start moto-dev-center-api.service
```

To restore after a failed or schema-incompatible rollback, keep the API stopped, restore the backup to `/var/lib/moto-dev-center-tasks/tasks.sqlite3`, restore `moto-dev-center-api` ownership/mode `0600` (and ensure no stale `-wal`/`-shm` sidecars from the replaced database remain), validate with `PRAGMA integrity_check`, then start the API and run read-only verification. Rollback refuses a target release whose manifest cannot support the live task or AI usage database schema before any mutation; use a compatible release or the documented backup/restore procedure. Upgrade/rollback to compatible task-aware releases preserves the database and existing tasks; rollback to a legacy release without task support leaves the database unchanged while task functionality is unavailable; failed rollback validation leaves the active release/services/database unchanged. Uninstall removes deployment units and does not delete `/var/lib/moto-dev-center-tasks`; remove it only by explicit documented manual operator action after backup. The AI usage publisher database uses the same read-only schema guard against the target manifest `ai_usage_schema_version`.

### Status and verification checks

`deploy-production.sh status` reports `tasks_enabled`, `tasks_trusted_origin_configured` (presence, never secrets), and task directory mode/owner when present. Read-only `deploy-production.sh verify` validates task env consistency (disabled requires blank origin/path and no unit directive; enabled requires exact state path/HTTPS canonical origin/directory `0700` owner API user/database file `0600`), checks no collector/publisher task access, and through loopback probes task API behavior without reading task contents: disabled `GET /api/tasks` returns 503; enabled missing-Origin and foreign-Origin mutations return 403, spoofed `Host`/`X-Forwarded-Host` without Origin returns 403, non-JSON returns 415, no CORS header is returned, and same-origin JSON `{}` returns validation 400 without mutation. Repository checks never deploy or claim native results.

### Development acceptance record (`feat/task-management`)

Manual development acceptance was completed in the isolated local development environment using the temporary SQLite task database, isolated collector socket, loopback API port `13000`, and frontend port `15173` with container provenance. This is **development acceptance evidence only** and is not native production verification or operator trust acceptance.

Recorded evidence:
- **Create, edit, and status transitions:** manual UI/API acceptance created and edited tasks and moved tasks across lifecycle statuses; the preserved temporary task list showed updated tasks with advanced revisions (including a `done`/`urgent` task at revision `10`) and task details displayed the updated timestamps/revision.
- **Archive and restore:** manual acceptance verified reversible archive and restore behavior, including archived filtering/read-only state and restoration to the prior status without hard delete.
- **List, search, and filtering:** manual acceptance exercised Kanban/list rendering, search, status/priority/project/worktree/archived filters, sorting, and pagination against the task API.
- **Revision conflict protection and visible notification:** manual acceptance verified stale-revision protection returns a conflict with current state, keeps inline conflict/error state and unsaved drafts, shows the conflict warning notification, and never silently overwrites or retries; the automated notification/dialog regression suite passed.
- **Project, worktree, and OpenSpec associations:** with the isolated development collector discovering only the configured current repository roots, `/api/projects` and `/api/openspec` were `fresh`/`connected` with container provenance and no truncation; the observed task `Review Dashboard` returned `state: "resolved"` and `snapshot_freshness: "fresh"` for all three associations: project `moto-dev-center` (`/home/moto/projects/moto-dev-center`), linked worktree `/home/moto/projects/moto-dev-center-worktrees/feat-task-management` (branch `feat/task-management`), and OpenSpec change `add-task-management` (`implementation`, `24/26`) on that worktree. Existing task data was preserved when the collector was attached.
- **Context truthfulness:** agent integration remained `disabled` with `workmux_native_status` `unsupported` and zero agents, while AI usage metadata/project usage remained `disabled`/unavailable with null summary; no provider credentials, raw Pi sessions, production databases, Docker socket, or production collector sockets were accessed.
- **Cleanup:** only the isolated acceptance collector/API/frontend processes were stopped and their temporary task database/runtime files were removed; production services were not modified.

### Separate manual native verification checklist (not executed by repository automation)

Perform only after explicit operator approval and confirmation of the restrictive Tailnet policy and localized single-operator trust assumptions; record evidence and untested boundaries:

- Confirm production default before activation: `api.env` has `MOTO_TASKS_ENABLED=false`, blank origin/path; API unit has no task `StateDirectory`; `status` reports disabled/origin not configured; `/api/tasks` returns 503 disabled; collector/publisher units/envs contain no task paths/config.
- Run activation with canonical Tailnet HTTPS origin and confirmation flag; verify `/var/lib/moto-dev-center-tasks` is real `0700` owned by API user, any `tasks.sqlite3`/sidecars are `0600`, API unit has exact `StateDirectory=moto-dev-center-tasks`/`StateDirectoryMode=0700`, API still binds loopback only, Tailscale Serve remains tailnet HTTPS only, Funnel/public listeners absent, and collector/publishers have no task access and existing isolation still passes.
- Probe API write security via loopback without reading task content: missing/null/malformed/multiple/mismatched Origin ->403; foreign Origin ->403; `Host`/`X-Forwarded-*` spoof without Origin ->403; same-origin `text/plain` ->415; same-origin JSON `{}` ->400 validation without mutation; no `Access-Control-Allow-Origin` headers; GET/HEAD remain read-only. Confirm documentation states CSRF protection is not authentication and no implicit identity/multi-user authorization is claimed.
- Create/read/edit/transition/archive/restore via the dashboard/API; verify task data persists across API restart and an upgrade, revision conflicts return 409/current state, Archived tasks remain restorable with no hard-delete/automatic purge, and OpenSpec/repository files are never mutated by task actions.
- Exercise the documented manual backup/restore procedure and a retained-release rollback (task-aware and legacy targets if available); verify task database bytes/data are preserved, disablement removes API write access and reports disabled while preserving data, and uninstall preserves `/var/lib/moto-dev-center-tasks` and unrelated services/config/repositories/home permissions.
- Record sanitized evidence, exact release, command outcomes, and any untested boundary (for example reboot, failed migration path, or schema-incompatible restore) without claiming unverified behavior.

### Native-host verification record (`add-task-management`, RC1)

Native-host verification was completed manually by the operator outside repository automation for RC1 (`0.1.0-rc1-dirty-20261220T164154Z-2d185ab`):

- **Upgrade path:** RC1 was deployed through an upgrade from stable release `0.1.0-2d185ab`, not a fresh install; RC1 deployment, upgrade, and production isolation verification passed.
- Task management was confirmed **disabled by default** before activation (`api.env` disabled with blank task state path/origin and no API task state-directory write directive).
- API loopback binding (`127.0.0.1`) and tailnet-only Tailscale Serve HTTPS access were confirmed; public/Funnel exposure remained absent.
- Explicit single-operator Tailnet trust assumptions were accepted before activation; task Origin/Content-Type checks remained documented as CSRF protection, not authentication, with no implicit user identity or multi-user authorization claims.
- Native task activation, task creation, and project/worktree/OpenSpec associations worked; loopback mutation probes rejected missing/foreign `Origin` with HTTP `403`, and invalid content type with HTTP `415`.
- Task disablement and re-enablement preserved the existing task; no task data was deleted.
- Owner-only SQLite state permissions were verified for `/var/lib/moto-dev-center-tasks` and the task database files; collector/publisher isolation from task state was preserved.
- Online SQLite `.backup` and **isolated temporary-directory restore verification** passed: backup integrity check returned `ok`, schema version was `1`, the restored copy contained one active task, the expected task was present, and its revision was `2`.
- **Revised acceptance scope and explicit operator approval:** the operator explicitly approved separating disruptive native disaster recovery verification into the active planning-only follow-up OpenSpec change `verify-disaster-recovery`. The `add-task-management` acceptance scope is therefore limited to the verified upgrade/deployment, default-disabled, private-network/trust, activation/security, persistence/disable-re-enable, owner-only permission, and online-backup/isolated-restore evidence above. Full retained-release rollback and re-upgrade, live production task database restore, production uninstall/state-preservation verification, and host reboot/service recovery are **deferred, unperformed, and not claimed passed**; all implementation, persistence, security, backup, rollback, and uninstall safety requirements remain in force.

**Scope distinction and untested boundaries:** the restore evidence is **isolated restore verification** into a temporary directory only. It is **not** a live production database replacement. Full native release rollback, live task database replacement/restore, production uninstall verification, and reboot verification were **not** performed and are not claimed by this record; they remain unchecked in `verify-disaster-recovery`.

## Verification status

Verified locally by repository quality gates: `just check`, `just build`, `just deploy-check`, `just smoke-dev`, and strict OpenSpec validation.

Verified manually on the native Arch host for the prior deployment: release `0.1.0-a4e1c45` installation/validation on Arch Linux with systemd 262 and glibc 2.44; root-owned release assets and separate service users; runtime directory `0750` and collector socket `0660`; API bound to `127.0.0.1:3000`; denied unauthorized local socket/directory access; native host metrics and dashboard with project/Pi/Docker disabled; Tailscale Serve HTTPS configured tailnet-only; graceful shutdown/restart and journald lifecycle logs; collector disconnection and stale state at 31 seconds with automatic recovery to connected/fresh; native partial metric handling; dashboard inaccessible with Tailscale disconnected; API/collector enabled and started after reboot with API health and Tailscale Serve restored without starting the DevContainer. No independent external-network access test was performed or is claimed.

Verified manually on the native Arch host for release `0.1.0-586e48b`: production upgrade succeeded; API, collector, and publisher active and enabled; 7 real GitHub/GitLab projects and 15 linked worktrees discovered; publisher runtime isolation (UID `1000`, bridge GID `964`, empty supplementary groups, zero capability sets, `NoNewPrivs=1`) and Docker socket denial passed; bridge directory `0750` and snapshot `0640` verified; two real Pi agents reported with active integration, mode `0600` metadata files, and Idle -> Working -> Idle lifecycle verified; publisher stale at 32 seconds and automatic recovery verified; all workspace domains available, fresh, and not truncated; collector isolation retained with `ProtectHome=yes`, blank direct project/Pi source settings, and Docker disabled. No new reboot test was performed for this release.

## Workspace metadata bridge deployment (natively verified)

`bin/moto-workspace-publisher` is included in versioned releases alongside API/collector, with `moto-dev-center-workspace-publisher.service`, `publisher.env.example`, dedicated group `moto-dev-center-workspace`, and `/run/moto-dev-center-workspace` (`0750`) with `0640` `snapshot.json`. Production publisher env defaults to `MOTO_PROJECT_ROOTS=/home/moto/projects`, `MOTO_WORKSPACE_METADATA_DIR=/run/moto-dev-center-workspace`, and blank `MOTO_AGENT_STATUS_DIR` (Pi metadata opt-in); collector env uses validated bridge mode with direct project/raw Pi settings blank and `MOTO_DOCKER_ENABLED=false`. Deployment validation rejects bridge/direct-source conflicts, unsafe bridge paths/modes/groups, publisher roots outside the explicit production root, missing publisher binaries, and direct collector Docker enablement; Docker monitoring remains disabled unless the explicit isolated publisher activation command with risk acceptance is used. No `/home` permissions or repository ACLs are changed; the collector retains `ProtectHome=yes` and has no direct repository/Pi access.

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

## Native-host Docker monitoring verification (manual, separate approval)

Native-host Docker monitoring was explicitly activated and verified manually on Arch Linux after separate operator approval. Repository tests, builds, packaging, and deployment fixtures still use temporary mock sockets/bridges only and do not prove live Docker daemon behavior, systemd namespace behavior, or host least privilege.

### Recorded native verification evidence (`add-secure-docker-monitoring`)

- Explicit operator approval for root-equivalent Docker socket risk was recorded before activation.
- RC3 release `0.1.0-rc3-dirty-20261219T170302Z-545986b` installed successfully on Arch Linux.
- Native Docker inventory discovered 9 containers: 3 running and 6 stopped.
- Native CPU, RAM, health, and port metrics worked in the running production stack.
- Production security verification passed.
- Docker publisher runtime identity and isolation passed: UID `965`, primary bridge GID `963`, expected Docker group, zero capability sets, and `NoNewPrivs=1`.
- Denied-path probes passed and unauthorized API/collector/workspace-publisher Docker socket access checks passed.
- Docker monitoring deactivation and subsequent reactivation were tested successfully.
- Docker metadata freshness behavior was verified: stale at 34 seconds, then fresh after recovery.

### Not tested / not claimed

- Native Docker daemon shutdown was **not** tested.
- Host reboot with Docker monitoring active was **not** tested.
- Full native release rollback was **not** tested. Rollback behavior remains covered by deployment fixture tests only and is not claimed as natively verified.

### Manual verification checklist (retained for future operator verification)

- `/etc/moto-dev-center/docker-publisher.env` and `/etc/moto-dev-center/collector.env` are root-owned/mode `0644`, collector has `MOTO_DOCKER_ENABLED=false` and bridge settings, API/collector/workspace publisher have no Docker socket or `docker` group access, and workspace bridge/Pi permissions are unchanged.
- `moto-dev-center-docker-publisher.service` is enabled/active only when explicitly activated; `/run/moto-dev-center-docker` is real `0750` owned by publisher/group; `snapshot.json` is regular `0640`; `deploy-production.sh verify` passes including `verify-docker-publisher-isolation.sh`.
- `systemctl show -p MainPID` publisher process has dedicated non-root UID/GID, only expected `docker` supplementary group, zero capability sets, `NoNewPrivs=1`; mount-namespace probes deny home/Pi/workspace/collector paths; API/collector/workspace publisher user probes deny Docker socket.
- Real `/api/containers` reports host provenance, bounded ports/counts/statistics with unavailable-vs-zero semantics, fresh bridge source status; restarting publisher produces stale age and recovery on next publication; daemon disconnect/recovery and partial metrics are truthful; no secrets/environment/labels/mounts/bind addresses/logs appear in responses or journald.
- `configure --disable-docker-monitoring` stops/disables publisher, removes collector bridge additions, and returns Docker to disabled without touching workspace/Pi services; retained-release rollback to a release without `moto-docker-publisher` behaves safely.

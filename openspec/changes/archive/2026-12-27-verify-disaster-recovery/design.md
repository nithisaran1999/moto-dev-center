# Design

## Context

`add-task-management` and its production RC1 (`0.1.0-rc1-dirty-20261220T164154Z-2d185ab`, upgraded from stable `0.1.0-2d185ab`) verified deployment/upgrade, default-disabled task access, loopback plus tailnet-only HTTPS, explicit single-operator trust acceptance, activation/creation/associations, Origin `403` and content-type `415` protections, disable/re-enable persistence, owner-only SQLite permissions, and online backup plus **isolated temporary-directory restore** (`integrity_check` `ok`, schema version `1`, one active task, expected task present, revision `2`). The operator explicitly approved separating disruptive native disaster recovery verification into this active, planning-only follow-up change. No disaster recovery drill has been executed as part of creating this change.

Operator-reported current production baseline (not yet recaptured by this planning-only audit): release `0.1.0-cb0be56` on the native Arch Linux host, all five production services active (`moto-dev-center-api`, `moto-dev-center-collector`, `moto-dev-center-workspace-publisher`, `moto-dev-center-docker-publisher`, `moto-dev-center-ai-usage-publisher`), production and isolation verification passed, and the manual Workspace Operator CLI installed at `/opt/moto-dev-center/current/bin/moto-workspace-operator`. `docs/production-deployment.md` still records older verified releases (`0.1.0-586e48b`, RC1 `0.1.0-rc1-dirty-20261220T164154Z-2d185ab`), a task-restore isolated evidence set, and 76 deployment fixture tests while the current `just deploy-check` runs 90 passing fixture tests; recorded evidence must therefore be treated as historical, and each approved drill must begin with a read-only `status`/`verify` and release/checksum baseline capture. No production path, credential, database, or service was inspected or mutated during this planning audit.

Existing safety requirements remain authoritative: production task access is disabled by default; activation requires explicit canonical HTTPS origin and Tailnet/single-operator trust acceptance; task writes use Origin/JSON protections; API-only owner-only `/var/lib/moto-dev-center-tasks` state is outside releases/home; collector/publisher isolation is preserved; backup, rollback, disablement, and uninstall procedures preserve task data and unrelated host state; repository automation never deploys, uses sudo, or performs destructive drills.

## Goals / Non-Goals

**Goals:**

- Gate every disruptive native drill behind separate explicit operator approval, a documented maintenance window, verified owner-only backups, documented recovery procedures, and post-recovery checks.
- Plan native verification for retained-release rollback and re-upgrade, live task database restore, uninstall/state preservation, and host reboot/service recovery.
- Require sanitized evidence and explicit untested/failed boundaries; never claim unperformed checks passed.
- Keep all verification tasks unchecked until actually executed and evidenced.

**Non-Goals:**

- Executing any disaster recovery drill, live database replacement, production rollback/re-upgrade, uninstall, reboot, deployment, sudo action, or production modification while preparing or archiving planning artifacts.
- Changing application code, database schema, service units, packaging behavior, automatic deployment, authentication, task security defaults, or existing safety requirements.
- Replacing isolated restore verification with live restore or claiming isolated restore proves live recovery.
- Automating destructive native drills in repository checks, startup, or deployment scripts.

## Decisions

### Planning-only change with operator-gated drills

- This change modifies `deployment-operations` requirements rather than adding application behavior or automation. Each drill is an operator-owned manual procedure; repository checks stay non-destructive.
- Requirement blocks are separate per drill (approval/window, backup/recovery prerequisites, retained-release rollback/re-upgrade, live restore, uninstall, reboot, evidence) so each can remain unchecked and evidenced independently.

### Mandatory pre-drill conditions

Before any disruptive drill approved for a specific window, the operator must record:

1. Separate explicit approval naming the drill, target release(s), host, maintenance window, responsible operator, and service impact.
2. Verified owner-only online SQLite backup including committed WAL transactions, with `integrity_check`, `foreign_key_check`, schema/task-record checks, and successful isolated temporary-directory restore verification.
3. Exact recovery procedure and rollback-of-drill criteria, including how to restore previous release/unit/env/task state without touching unrelated services, repositories, `/home` permissions/ACLs, `/srv/pi`, credentials, or bridges.
4. Post-recovery verification checklist covering health, task data/schema, API/security behavior, loopback/tailnet boundary, unit/env isolation, and unrelated-service preservation.

### Deferred drill scope

- **Retained-release rollback and re-upgrade:** switch to a retained compatible release and back using the documented deployment procedure; verify checksum/compatibility, task configuration/state preservation, service health/isolation, and failure recovery behavior. This does not delete retained releases or alter unrelated services.
- **Live task database restore with verified backup:** only after approval, stop only the related API service if required, reconcile stale WAL/SHM sidecars, restore the production task database from the verified backup with API-user ownership/mode `0600`, validate integrity/schema/task records, restart API, and perform post-recovery verification. Isolated temporary restore remains explicitly distinct from live restore.
- **Uninstall/state preservation:** run the documented manual uninstall procedure in the approved window; remove only selected deployment-owned units/artifacts; explicitly record any optional destructive flags; verify task state, repositories, home permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, and unrelated services remain preserved.
- **Host reboot and service recovery:** reboot only within the approved window; verify enabled services recover, loopback and tailnet-only HTTPS boundaries remain, task configuration/records persist, and collector/publisher freshness reconnects truthfully. No automatic repair; failures are recorded.

### Evidence and claiming rules

- Evidence records approvals, window, backup checks, commands/outcomes, affected/unchanged artifacts, failures, and untested boundaries. Secrets, credentials, raw Pi content, provider data, and unrelated private data are never recorded.
- A drill task stays unchecked unless every required pre-drill, execution, post-recovery, and evidence check succeeded. Partial/failed/blocked drills report failures and remaining unchecked steps without claiming success.
- Mock/deployment fixture coverage and prior isolated restore verification do not substitute for live native disaster recovery evidence.

## Audit of existing automation and verification status

Non-mutating audit of `deploy/`, `scripts/`, `tests/deployment.test.ts`, and `docs/production-deployment.md`:

| Area | Existing asset / evidence | Verified | Unverified or drift |
| --- | --- | --- | --- |
| Packaging and compatibility | `package-release.sh`, `check-binary-compat.sh`, manifest/schema metadata, `SHA256SUMS` | Fixture suite (90 passing `just deploy-check` tests) including root-owned-intent packaging, checksum/manifest/permission checks, unprivileged compatibility self-check identity, manual operator CLI inclusion | Native build of a compatible fallback release from an original source commit; host release `0.1.0-cb0be56` artifact and schema baseline not recaptured in this audit |
| Staging | `deploy-production.sh stage [--dry-run]`, `validate --artifact-only` | 10 staging fixture tests: no-clobber publish, checksum/manifest/permission validation, concurrency, transactional cleanup, dry-run non-mutation | Native root-owned staging of a new inactive release on the `0.1.0-cb0be56` host |
| Install / upgrade / rollback | `install`, `upgrade`, `rollback`, transactional unit/env/account/service state capture, bounded health checks, schema compatibility guard, fallback preparation | 90 fixture tests covering transactional activation/restart recovery, bounded health failures, task/AI usage schema guards, recovery failure reporting, legacy publisher disablement | Native retained-release rollback and re-upgrade on the current host, live schema reads against production task/AI databases, native rollback failure drill |
| Configure | `configure --enable-tasks`, `--disable-tasks`, Docker/AI usage opt-in flags and trust acceptance | Fixture matrix for default-disabled, refusal conditions, activation/disablement, provider and Docker isolation | Re-verification of live effective configuration under the five-service `0.1.0-cb0be56` baseline |
| Status / verify / isolation | `status`, `verify`, `verify-collector-isolation.sh`, `verify-publisher-isolation.sh`, `verify-docker-publisher-isolation.sh`, `access-probe.sh`, `access-manage.sh` | Automated access-probe/isolation fixtures; historical native isolation verification for prior releases | Read-only runtime recapture for `0.1.0-cb0be56` and all five active services before any drill |
| Uninstall | `uninstall [--purge-release-root] [--remove-accounts]` | Fixture assertions that task/AI state, credentials, repositories, `/home`, `/srv/pi`, DevContainers, and unrelated services are preserved by default | Native uninstall and state-preservation drill; explicit optional destructive flags are not approved by this change |
| Backup / restore | Documented manual online SQLite `.backup`, isolated temp restore, stopped-service live restore in `docs/production-deployment.md`; no automated backup/restore command in `deploy-production.sh` | RC1 online backup + isolated temporary-directory restore (`integrity_check ok`, `user_version 1`, one active task, revision `2`) | Live production database replacement, stale `-wal`/`-shm` reconciliation, post-live-restore API recovery, AI usage database backup/restore drill |
| Read-only native acceptance | `scripts/workspace-operator-native-acceptance.py` (Python 3, temporary fixture repos, explicit release binary, no sudo/jq/Cargo) | Seven-check native owner CLI acceptance passed on 2026-12-25 with acceptance-only release `0.1.0-add-safe-workspace-operations-acceptance-20261225T145847Z` | Drill-specific native dry-run/fixture previews; native root/sudo/wrong-owner refusal, timeout/partial-failure recovery, and host Workmux/DevContainer usability remain unverified |
| Reboot / service recovery | systemd `enable`/`start` templates and historical native reboot evidence | Historical reboot verification for retained `0.1.0-a4e1c45` (API/collector/health/Serve restored) | Reboot recovery under `0.1.0-cb0be56` with all five services active, task/AI state persistence, and truthful freshness reconnection |

## Recovery dependency inventory (metadata/paths only, no secrets read)

Recorded from repository scripts, systemd unit templates, env examples, and documentation; live content and credentials are never read by this planning phase:

- **Task state:** `/var/lib/moto-dev-center-tasks` (`0700`, owner `moto-dev-center-api`), `tasks.sqlite3` and `-wal`/`-shm` sidecars (`0600`), schema version `1` (`SCHEMA_VERSION` in `crates/api/src/tasks/store.rs`); backups under `/var/backups/moto-dev-center/tasks-<release>-<UTC>.sqlite3` (`0700`/`0600`, root-owned, outside releases/home). Preserve bytes and expected records/revisions/statuses; never delete or prune via deployment automation.
- **AI usage state:** `/var/lib/moto-dev-center-ai-usage` (`0700`, `StateDirectory`, owner `moto-dev-center-ai-usage`), `usage.sqlite3` (schema `1`), `/var/lib/moto-dev-center-ai-usage/codex` isolated auth, `/var/lib/moto-dev-center-ai-usage-local` (manually provisioned `0750` group input), `/run/moto-dev-center-ai-usage/snapshot.json` (`0750`/`0640` bridge), and credential path `/etc/moto-dev-center/credentials/opencode-api-key` (`LoadCredential`, never read or printed). Rollback schema guard uses manifest `ai_usage_schema_version`; disablement preserves state/history/credentials.
- **Configuration and identities:** `/etc/moto-dev-center/{api,collector,publisher,docker-publisher,ai-usage-publisher}.env` (root-owned `0644`, never print values), collector integration drop-in, service accounts/groups (`moto-dev-center-api`, `-collector`, `-workspace`, `-docker`, `-docker-publisher`, `-ai-usage`, `-ai-usage-local`, `-ai-usage-creds`), and five systemd unit files under `/etc/systemd/system`.
- **Release artifacts:** `/opt/moto-dev-center/current` symlink, retained `/opt/moto-dev-center/releases/<name>` directories with `release.json` (including `task_schema_version`, `ai_usage_schema_version`, `has_workspace_operator`), `SHA256SUMS`, `bin/*` (including `moto-workspace-operator`), and `share/web` static SPA.
- **Runtime bridges and host state:** `/run/moto-dev-center/collector.sock` (`0750` dir/`0660` socket), `/run/moto-dev-center-workspace` (`0750`, `0640` snapshot), `/run/moto-dev-center-docker` (`0750`, `0640` snapshot), `/run/moto-dev-center-ai-usage`; `/home/moto/projects` (repositories and linked worktrees), `/home/moto/.local/state/moto-dev-center/agent-status` (`0700`, `0600` records), `/srv/pi` read-only shared Pi config, Pi sessions outside `/srv/pi` and the repository, DevContainer configuration, Tailscale Serve tailnet-only policy, host Docker socket `/var/run/docker.sock` (access only via the dedicated publisher), and unrelated services.

## Phased disaster recovery test matrix

| Phase | Scope and environment | Commands / fixtures | Entry gate | Acceptance evidence | Status |
| --- | --- | --- | --- | --- | --- |
| **A — Isolated fixtures** | Temporary roots, fake systemctl/curl, fixture releases/users/groups, synthetic SQLite databases; no real systemd, sudo, credentials, production paths, or host services | `just deploy-check` (`bash -n` + 90 Bun deployment fixtures), Rust/Bun quality gates, isolated SQLite `.backup`/temp-dir restore fixtures, `deploy-production.sh validate --artifact-only --source-root ...` on acceptance-only roots | Clean worktree, locked dependencies, no production state access | 90/90 deployment fixtures pass; schema guards, transactional recovery, staging no-clobber, task/AI/credential preservation asserted; no fixture may be reported as native evidence | **Verified locally (fixtures only)** |
| **B — Native acceptance (non-destructive)** | Real Arch host, non-root owner identity, acceptance-only release artifacts outside `/opt/moto-dev-center`, temporary fixture Git repos/directories; no production service stop/start, no rollback/restore/uninstall/reboot | `python3 scripts/workspace-operator-native-acceptance.py --release-dir /opt/moto-dev-center/current` (already executed on an acceptance-only release), `deploy-production.sh validate --release <current>`, `stage --dry-run`, `rollback --dry-run`, `uninstall --dry-run`, `status`, `verify`, native build of a compatible fallback release from source | Read-only baseline recapture, separate approval for any new native acceptance activity, no sudo/wrong-owner execution | Sanitized command outcomes, exact release/checksum/UID/GID/isolation assertions, fixture cleanup verified, no production mutation | **Partially verified** (manual CLI acceptance only); drill-specific dry-runs and fallback build pending |
| **C — Production maintenance-window drills** | Live native production with all five services; strictly operator-owned manual execution in an approved window | Tasks 1.1-6.3: pre-drill approval/backup/isolated restore, retained-release rollback + re-upgrade, live task DB restore, uninstall/state preservation, host reboot/service recovery, post-recovery evidence | Every gate in Phase 1 tasks satisfied for that specific drill, window, release(s), and operator; verified pre-drill online backup + isolated restore; documented rollback-of-drill criteria | Per-drill sanitized evidence, health/isolation/security/data-preservation checks, explicit untested/failed boundaries; only fully verified drills may be checked | **Not executed; all 19 drill tasks unchecked** |

Phase order is mandatory: A before B, B before C, and Phase 1 prerequisites before any C drill. Prior isolated restore evidence and passing fixtures do not advance any C task.

## Exact acceptance criteria, rollback conditions, and cleanup

**Acceptance criteria (all required for a drill task to be checked):**
1. Recorded approval naming drill, target release(s), host, maintenance window, operator, affected services, and recovery criteria; read-only `status`/`verify` baseline captured before mutation.
2. Pre-drill online SQLite backup with committed WAL transactions, `0700`/`0600` ownership, `PRAGMA integrity_check` `ok`, empty `PRAGMA foreign_key_check`, expected `user_version` and task records/revisions/statuses, checksum recorded, and isolated temporary-directory restore passed without touching the live database.
3. Drill outcome matches the documented procedure exactly: for rollback/re-upgrade, release/checksum/compatibility checks and active symlink switch plus bounded loopback `/api/health` verification; for live restore, API-only service stop if required, stale `-wal`/`-shm` reconciliation, `moto-dev-center-api` ownership and `0600` mode, integrity/schema/record validation, API restart and negative Origin `403`/content-type `415`/disabled-behavior probes; for uninstall, exact removed unit/bridge list and verified preservation of task/AI state and host data; for reboot, enabled-service recovery, loopback-only API binding, tailnet-only HTTPS with no Funnel/public exposure, persisted task/AI state, and truthful collector/publisher freshness.
4. Post-recovery `status`/`verify` and isolation verifiers pass, all five applicable services are in their intended enabled/active state (or documented disabled state for an optional publisher), task and AI usage data/credentials are intact, no unrelated service or host path changed, and sanitized evidence lists every untested or failed boundary.

**Rollback-of-drill / abort conditions (stop immediately and follow the documented recovery procedure):**
- Missing, stale, unverified, or permission-incorrect backup, or failed isolated restore verification before any live path change.
- Release/checksum/manifest/binary-compatibility or schema-compatibility refusal (`PRAGMA user_version` vs target manifest `task_schema_version`/`ai_usage_schema_version`, including automatic-recovery direction).
- Bounded post-activation or post-recovery health check failure, service restart/enablement failure, or transaction recovery failure (record all failures and manual guidance; never silently ignore).
- Failed live restore integrity/foreign-key/schema/record check, stale WAL/SHM sidecar mismatch, or API failing to recover.
- Any unexpected change to task state, AI usage state/credentials, repositories, `/home` permissions/ACLs, `/srv/pi`, DevContainer/Pi configuration, bridges, Tailscale policy, or unrelated services.
- Approval/window expiry, operator ambiguity, or an attempt to combine drills without separate approval.

**Cleanup procedures:**
- Phase A: remove only temporary fixture roots, mock sockets, and synthetic databases created by the test; never touch production paths.
- Phase B: remove only temporary fixture repos, acceptance-only artifacts, and isolated temp restore directories; leave `/opt/moto-dev-center/current`, retained releases, env files, services, and `/home` data untouched.
- Phase C: remove only the operator-created isolated backup-verification temp directory and drill-specific temporary files; retain verified pre-drill backups and sanitized evidence under the approved record location. Do not purge `/opt/moto-dev-center/releases`, accounts, `/var/lib/moto-dev-center-tasks`, `/var/lib/moto-dev-center-ai-usage`, credentials, or task records unless a specific optional destructive uninstall flag was explicitly approved and recorded; never delete unrelated host state.
- Evidence cleanup: verify no secrets, credentials, provider data, raw Pi content, transcripts, or private task contents are recorded before storing sanitized evidence.

## Phase A fixture coverage audit and missing coverage

Executed in the container worktree (no native/production access): `just check` passed after locked frontend dependency setup (`bun install --frozen-lockfile` in `web/`; Rust fmt/clippy/tests, Prettier/ESLint/svelte-check, and 245 Bun tests across 14 files passed), and `just deploy-check` passed (`bash -n`, Python AST parse, 90/90 deployment fixture tests).

| Area | Fixture coverage confirmed | Missing coverage (no production-behavior change) |
| --- | --- | --- |
| Backup / restore | RC1 manual online `.backup` + isolated temp restore is **historical native evidence only**; no automated fixture executes the documented backup/restore procedure | No fixture for SQLite `.backup` + isolated restore of task DB, no AI usage DB backup/isolated restore fixture, no backup checksum/retention fixture, no stale `-wal`/`-shm` sidecar reconciliation fixture |
| Rollback | Transactional activation/disable/restart rollback, bounded health checks, legacy publisher disablement, recovery-failure reporting, `--no-start`, dry-run preview (`tests/deployment.test.ts`, 90 tests) | No native retained-release rollback/re-upgrade on `0.1.0-cb0be56`; no fixture for an existing `0.1.0-761bcd7-fallback` inventory against live manifest/schema values |
| Schema compatibility | Read-only `PRAGMA user_version` guards for task and AI usage DBs in both rollback and automatic-recovery directions; legacy unmetadata refusal; fallback release packaging from source metadata | No fixture where a fallback release is already present on a real retained-release root; no live production `user_version` recapture; no live-schema migration failure drill |
| Uninstall preservation | Default `uninstall` preserves synthetic task/AI state, credentials, local input marker, retained releases, and unrelated services; optional flags guarded by `run_or_print` | No fixture verifying `--purge-release-root` or `--remove-accounts` exact scope (intentionally omitted from approval); no native uninstall/reinstall recovery |
| Interrupted recovery | Injected fake `systemctl` restart/disable/start failures and fake `curl` health failures in both activation and recovery phases; staging no-clobber/concurrency and transaction cleanup on checksum/manifest/publish failure | No real process kill/power-loss interruption mid-transaction, no real WAL/SHM corruption or interrupted backup/restore fixture, no systemd restart-limit/rate-limit simulation |

## Phase B native-host preparation (operator-owned commands; not executed)

All commands below are **prepared only** for the operator's approved Phase B window. They use existing host tools (`python3` stdlib, `sqlite3`, `sha256sum`, `stat`, `systemctl`, `curl`, `tailscale`, `readlink`, `getent`, `id`, `bash`, `runuser`/`setpriv` via deployment scripts); **no `jq`, no Cargo, no new packages, no host directory creation, and no repository automation**. Replace `<REPO>` with the operator-reviewed checkout path containing this repo's `deploy/scripts`. Do not read env contents, credentials, provider data, raw Pi content, transcripts, or task rows.

**B.0 Tool availability (non-root):**

```bash
for c in python3 sqlite3 sha256sum readlink stat systemctl curl tailscale setpriv runuser find sort id getent bash; do
  command -v "$c" >/dev/null 2>&1 || printf 'MISSING: %s\n' "$c"
done
python3 --version
REPO=<REPO>
test -x "$REPO/deploy/scripts/deploy-production.sh"
test -x "$REPO/deploy/scripts/check-binary-compat.sh"
test -x "$REPO/scripts/workspace-operator-native-acceptance.py"
```

**B.1 Read-only baseline recapture (non-root):**

```bash
CURRENT_NAME="$(basename "$(readlink -f /opt/moto-dev-center/current)")"
printf 'current_release=%s\n' "$CURRENT_NAME"
"$REPO/deploy/scripts/deploy-production.sh" status

# Release manifest metadata only (Python 3, never jq; no secrets)
python3 - <<'PY'
import json, pathlib
m = pathlib.Path("/opt/moto-dev-center/current/release.json")
d = json.loads(m.read_text())
for k in ("release", "version", "git_commit", "manifest_schema_version",
          "task_schema_version", "ai_usage_schema_version",
          "has_workspace_operator", "components"):
    print(f"{k}={d.get(k)}")
PY
(cd /opt/moto-dev-center/current && sha256sum -c SHA256SUMS)

for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status

# Metadata-only ownership/mode checks (never print file contents)
for p in /opt/moto-dev-center/current /opt/moto-dev-center/releases \
  /etc/moto-dev-center/api.env /etc/moto-dev-center/collector.env \
  /etc/moto-dev-center/publisher.env /etc/moto-dev-center/docker-publisher.env \
  /etc/moto-dev-center/ai-usage-publisher.env /etc/moto-dev-center/credentials \
  /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /run/moto-dev-center-workspace /run/moto-dev-center-workspace/snapshot.json \
  /run/moto-dev-center-docker /run/moto-dev-center-docker/snapshot.json \
  /run/moto-dev-center-ai-usage /run/moto-dev-center-ai-usage/snapshot.json \
  /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/lib/moto-dev-center-ai-usage-local /var/backups/moto-dev-center \
  /home/moto/projects /home/moto/.local/state/moto-dev-center/agent-status /srv/pi; do
  [ -e "$p" ] || [ -L "$p" ] && stat -c '%n mode=%a owner=%U:%G type=%F' "$p" || printf '%s ABSENT\n' "$p"
done

# Schema-version metadata only (integer PRAGMA, no row reads, no credentials)
sqlite3 -readonly /var/lib/moto-dev-center-tasks/tasks.sqlite3 'PRAGMA user_version;'
sqlite3 -readonly /var/lib/moto-dev-center-ai-usage/usage.sqlite3 'PRAGMA user_version;'
```

**B.2 Root-required read-only verification (operator `sudo`, never automated):**

```bash
sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release "$CURRENT_NAME"
sudo "$REPO/deploy/scripts/deploy-production.sh" verify

sudo "$REPO/deploy/scripts/verify-publisher-isolation.sh" \
  --publisher-user moto --bridge-group moto-dev-center-workspace
sudo "$REPO/deploy/scripts/verify-docker-publisher-isolation.sh" \
  --publisher-user moto-dev-center-docker-publisher --bridge-group moto-dev-center-docker \
  --collector-user moto-dev-center-collector --api-user moto-dev-center-api \
  --workspace-publisher-user moto --human-home /home/moto
sudo "$REPO/deploy/scripts/verify-collector-isolation.sh" \
  --collector-unit /etc/systemd/system/moto-dev-center-collector.service \
  --collector-env /etc/moto-dev-center/collector.env --deploy-root /opt/moto-dev-center \
  --workspace-group moto-dev-center-workspace --workspace-bridge-dir /run/moto-dev-center-workspace \
  --docker-group moto-dev-center-docker --docker-bridge-dir /run/moto-dev-center-docker \
  --ai-usage-group moto-dev-center-ai-usage --ai-bridge-dir /run/moto-dev-center-ai-usage \
  --collector-unit-name moto-dev-center-collector.service \
  --socket-group moto-dev-center-collector --collector-user moto-dev-center-collector \
  --credential-group moto-dev-center-ai-usage-creds --ai-local-group moto-dev-center-ai-usage-local \
  --agent-group moto-dev-center-agent-status \
  --credential-source /etc/moto-dev-center/credentials/opencode-api-key \
  --ai-state-dir /var/lib/moto-dev-center-ai-usage \
  --ai-local-dir /var/lib/moto-dev-center-ai-usage-local --human-home /home/moto
```

`verify` uses `systemctl is-enabled/is-active`, `runuser ... test`, loopback `curl`, and one temporary header file created/removed under `TMPDIR`; it does not modify production units, env, bridges, services, or databases. Substitute actual names from B.1 if any identity differs.

**B.3 Retained-release inventory and compatibility checks (Python 3, no jq):**

```bash
python3 - <<'PY'
import json, pathlib
root = pathlib.Path("/opt/moto-dev-center/releases")
for d in sorted(root.iterdir(), key=lambda p: p.stat().st_mtime, reverse=True):
    if not d.is_dir() or d.name.startswith("."):
        continue
    m = d / "release.json"
    if not m.is_file():
        print(f"{d.name}: missing release.json")
        continue
    j = json.loads(m.read_text())
    print(f"{d.name}: version={j.get('version')} commit={j.get('git_commit')} "
          f"task_schema={j.get('task_schema_version')} ai_schema={j.get('ai_usage_schema_version')} "
          f"has_workspace_operator={j.get('has_workspace_operator')} components={j.get('components')}")
PY

for rel in /opt/moto-dev-center/releases/*; do
  name="$(basename "$rel")"
  (cd "$rel" && sha256sum -c SHA256SUMS >/dev/null) && echo "$name checksums=ok" || echo "$name checksums=FAILED"
  for bin in moto-dev-center-api moto-collector moto-workspace-publisher \
    moto-docker-publisher moto-ai-usage-publisher moto-workspace-operator; do
    [ -x "$rel/bin/$bin" ] || continue
    "$REPO/deploy/scripts/check-binary-compat.sh" "$rel/bin/$bin" || echo "$name/$bin incompatible"
  done
done
```

**Existing retained fallback `0.1.0-761bcd7-fallback` — do not assume compatibility:**
- Existing fixture evidence only proves *packaging* a fallback with truthful schema metadata (`task_schema_version=1`, `ai_usage_schema_version=1`) from a fixture source commit; it does **not** prove the native host's `0.1.0-761bcd7-fallback` artifacts, checksums, binaries, component list, or compatibility with live `PRAGMA user_version` values.
- Operator must verify from B.3 that `0.1.0-761bcd7-fallback` declares both schema fields, includes the required publisher/operator components for the five active services, passes `sha256sum -c` and `check-binary-compat.sh`, and passes `sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release 0.1.0-761bcd7-fallback` plus `rollback --dry-run --release 0.1.0-761bcd7-fallback` (which reads `PRAGMA user_version` and refuses incompatible rollback/recovery directions before mutation). Legacy releases without schema metadata (for example original `0.1.0-761bcd7`) remain fail-closed.

**B.4 Non-mutating dry-run review before recommending execution:**
- `stage --dry-run --source-root <acceptance-only-packaged-root> --release <unique-new-name>`: `require_root` returns early under `--dry-run`; source permissions/checksums/manifest/binary compatibility are validated read-only, `[dry-run]` lines are printed, and the function returns before creating `.staging.*`, publishing a release, or switching `current`. Keep `--source-root` outside `/opt/moto-dev-center`.
- `rollback --dry-run [--release <target>]`: resolves retained target, validates release/env files and `PRAGMA user_version` schema compatibility read-only, prints `[dry-run]` plan, and returns before `begin_install_tx`, symlink switch, env/unit rewrite, or `systemctl` calls.
- `uninstall --dry-run` (and optional flags routed through `run_or_print`): prints `[dry-run]` lines only; skips `systemctl disable --now`, `rm -f`, `rmdir`, `userdel`, and `groupdel`. Do not add `--purge-release-root` or `--remove-accounts` without separate explicit approval.
- Operator preview commands: `"$REPO/deploy/scripts/deploy-production.sh" rollback --dry-run --release a3895e3`, `"$REPO/deploy/scripts/deploy-production.sh" rollback --dry-run --release 0.1.0-761bcd7-fallback`, `"$REPO/deploy/scripts/deploy-production.sh" uninstall --dry-run`, and the exact staging dry-run below.

**Prepared acceptance-only artifact and exact native-host staging dry-run (not executed on the host):**

Built from reviewed production source at commit `cb0be56` via `git archive cb0be56` into an isolated source checkout, `cargo build --workspace --release` and `bun install --frozen-lockfile && bun run build`, then packaged with `deploy/scripts/package-release.sh` (no `--activate`, no `--force`) into an isolated artifact root. Acceptance-only release identifier: `0.1.0-cb0be56-dr-acceptance`; manifest `git_commit=cb0be56`, `version=0.1.0`, `task_schema_version=1`, `ai_usage_schema_version=1`, all six components (`api`, `collector`, `workspace_publisher`, `docker_publisher`, `ai_usage_publisher`, `workspace_operator`), no `current` symlink in the artifact root. Checksums (`sha256sum -c SHA256SUMS`) and six-binary `check-binary-compat.sh` self-checks passed in the container (glibc 2.41), and `deploy-production.sh validate --artifact-only --source-root <artifact-root> --release 0.1.0-cb0be56-dr-acceptance` passed. A local non-production `stage --dry-run` on an isolated destination root confirmed identical before/after directory hashes (`NON_MUTATING_CONFIRMED`) and no created release or staging directory.

Caveat: this artifact is **container-built** (`root_owned: false`, glibc 2.41) and is acceptance/dry-run evidence only; it must not be activated. On the native Arch host (glibc 2.44), `stage --dry-run` re-runs manifest/checksum and compatibility self-checks under the invoking unprivileged identity; if that check fails, stop and build natively from `cb0be56` rather than proceeding. Do not copy into `/opt/moto-dev-center` or overwrite any production artifact.

Exact native-host command (operator-owned, no `sudo` required for `--dry-run`, no production mutation):

```bash
REPO=<operator-reviewed-checkout>
ACC_ROOT=<isolated-artifact-root-containing-releases/0.1.0-cb0be56-dr-acceptance>
test ! -e /opt/moto-dev-center/releases/0.1.0-cb0be56-dr-acceptance
MOTO_DEPLOY_ROOT=/opt/moto-dev-center "$REPO/deploy/scripts/deploy-production.sh" stage --dry-run \
  --source-root "$ACC_ROOT" --release 0.1.0-cb0be56-dr-acceptance
```

Post-dry-run preservation checks (operator-owned; `verify` remains root-required):

```bash
readlink -f /opt/moto-dev-center/current
find /opt/moto-dev-center/releases -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort
# expected: 17 retained releases, no 0.1.0-cb0be56-dr-acceptance, no .staging.*
"$REPO/deploy/scripts/deploy-production.sh" status
sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release 0.1.0-cb0be56
sudo "$REPO/deploy/scripts/deploy-production.sh" verify
for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
sqlite3 -readonly /var/lib/moto-dev-center-tasks/tasks.sqlite3 'PRAGMA user_version;'
sqlite3 -readonly /var/lib/moto-dev-center-ai-usage/usage.sqlite3 'PRAGMA user_version;'
stat -c '%n mode=%a owner=%U:%G' /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3
tailscale serve status
```

Expected: current release still `0.1.0-cb0be56`, 17 retained releases unchanged, all five services active, API health OK, both `user_version` values `1`, both database files `0600`, isolation verification passed, and no public/Funnel exposure.

**B.5 Five-service and persistent-state preservation gates:**
- All five units (`api`, `collector`, `workspace-publisher`, `docker-publisher`, `ai-usage-publisher`) are in their baseline enabled/active state (or documented explicitly disabled optional publisher state); collector socket `0660`/`0750`, workspace/Docker/AI bridges `0750` dir/`0640` snapshot, no API/collector Docker group, no home ACL changes.
- Task state `/var/lib/moto-dev-center-tasks` (`0700`, API user) and `tasks.sqlite3` (`0600`) plus backups preserved; AI usage state `/var/lib/moto-dev-center-ai-usage` (`0700`), `usage.sqlite3` (`0600`), isolated Codex auth, `/var/lib/moto-dev-center-ai-usage-local`, and credential path preserved without reading credential contents; `/etc/moto-dev-center/*.env`, five units, accounts/groups, `/opt/moto-dev-center/current` and all retained releases, `/home/moto/projects`, Pi status dir, `/srv/pi`, DevContainer, Tailscale tailnet-only policy, and unrelated services unchanged.

## AI usage database backup and isolated restore acceptance criteria (proposed)

**Live AI usage database replacement is explicitly out of scope** for `verify-disaster-recovery`. The proposed acceptance covers backup consistency and isolated restore capability only; rollback schema guards (`ai_usage_schema_version`), disablement data preservation, and credential isolation remain authoritative.

- **Backup creation:** operator-owned manual consistent backup of `/var/lib/moto-dev-center-ai-usage/usage.sqlite3` using the documented online SQLite `.backup` procedure with WAL-aware consistency (AI usage publisher stopped only if the documented procedure requires it), written outside releases/home to `/var/backups/moto-dev-center/ai-usage-<release>-<UTC>.sqlite3` with directory `0700` and file `0600`, root-owned; record SHA-256 checksum, timestamp, release, and schema version without reading provider/credential/private content.
- **Backup validation:** `PRAGMA integrity_check` returns `ok`, `PRAGMA foreign_key_check` is empty, `PRAGMA user_version` matches the release manifest `ai_usage_schema_version`, and expected metadata-only schema/record counts match the documented baseline; live database bytes are unchanged by backup validation.
- **Isolated restore:** restore the backup only into an operator-owned temporary directory with mode `0700`, verify checksum, `integrity_check`, `foreign_key_check`, `user_version`, expected metadata-only records, and owner-only permissions, then remove **only** that temporary directory. Never overwrite `/var/lib/moto-dev-center-ai-usage/usage.sqlite3`, its WAL/SHM sidecars, isolated auth, local input, or credentials; evidence explicitly labels this as isolated restore, not live restore.
- **Claiming rule:** if any check fails, the AI usage backup/isolated restore acceptance task remains unchecked and the failure/untested boundary is recorded. Passing isolated restore does not authorize or imply live AI usage database replacement.

## Operator-confirmed 2026-12-26 native backup/isolated restore acceptance (`current native`)

Operator-confirmed on native Arch Linux under release `0.1.0-cb0be56`:

- Native fixture acceptance v2 passed (reviewed root-owned hash-pinned coordinator/worker, real privilege drop, no root-owned source/sidecars, no-follow protected handoff, isolated restore, bounded timeout, cleanup).
- Production online backups and isolated restores passed for **both** Tasks and AI Usage; schemas `user_version` `1`; source identities and owner permissions preserved; no live database replacement performed.
- Stored backups in `/var/backups/moto-dev-center`: `tasks-20261226T072454Z.sqlite3`, `ai-usage-20261226T072454Z.sqlite3`; both stored SHA-256 checks passed.
- Post-backup production and isolation verification passed; all five services active; current release remained `0.1.0-cb0be56`.
### Operator-confirmed 2026-12-26 native rollback/recovery drill (`current native`)

Operator `moto` approved a **20-minute** native maintenance window under `docs/dr-rollback-recovery-runbook.md`:

- Fresh backup and isolated restore passed before execution (new label; hash-pinned reviewed v2 verifier).
- Rollback `0.1.0-cb0be56` → `0.1.0-a3895e3` passed; post-activation health passed on **attempt 1/15**.
- Return `0.1.0-a3895e3` → retained `0.1.0-cb0be56` **without reinstalling** passed; post-activation health passed on **attempt 1/15**.
- Final production and isolation verification passed at **08:02:49 UTC**; all five services active; task count preserved at `1`, AI local event count preserved at `1389`; both database schemas remained `1`; database permissions and ownership preserved; manual Workspace Operator CLI available.
- **Window overrun recorded honestly:** final verification extended slightly beyond the approved 20-minute window (completed at 08:02:49 UTC). Future drill windows should include additional buffer for final verification; this overrun is recorded as a boundary rather than omitted or reframed as within window.
- **Untested boundary:** native rollback/re-upgrade failure injection and automatic recovery failure were **not** exercised (both activations succeeded on attempt 1/15); `2.3` remains unchecked and failure-handling evidence remains fixture-only. Live task database replacement (`3.1-3.3`), uninstall (`4.1-4.3`), and reboot (`5.1-5.3`) were not performed.

### Ownership/traversal audit and SQLite diagnostics (`dr-live-task-restore.py`)

Native acceptance v6 reproduced `SQLITE_CANTOPEN` (sqlite_errorcode `14`) at `recovery_prepare` under `uid=65534 gid=65534`: the `nobody` online backup attempted to open the standalone recovery destination inside root-owned `0700` protected backup storage, which is not traversable by the DB owner. Root cause fixed by staging the coherent recovery backup in an owner-private `0700` directory beneath the traverse-only `0711` stage parent, then having root install the completed flat `0600 root:root` file into protected storage.

| Path / transition | Mode & owner | Who accesses | Operation |
| --- | --- | --- | --- |
| `/var/backups/moto-dev-center` | `0700 root:root`, flat regular files only | root only | store fresh backup, evidence JSON, standalone `tasks-recovery-<label>.sqlite3`; never traversed by non-root worker |
| `--stage-tmp-root` and `moto-dr-live-restore.*` | `0711 root:root` | root rw; owner traverse-only | guarded staging parent; owner reaches only its own private subdir |
| `recovery-.*` / owner-private staging subdir | `0700 owner:owner` | DB owner only | SQLite online backup of quiesced original DB+WAL into `standalone.sqlite3` |
| `/var/lib/moto-dev-center-tasks` and `tasks.sqlite3` | `0700 owner:owner`, `0600 owner:owner` | DB owner only | `mode=ro` queries, `BEGIN IMMEDIATE` quiescence, atomic `os.replace`; root never opens live DB |
| `tasks.sqlite3.restore.<label>` / `tasks.sqlite3.recovery.<label>` | `0600 owner:owner` in owner dir | root installs; owner validates and atomically renames | validation before rename, durable file + directory fsync, no old WAL/SHM attached |
| Standalone recovery snapshot preservation | `0600 root:root` flat file in protected backup dir | root installs/copies; owner never opens | coherent original restore on any post-boundary failure |

All SQLite failures now emit sanitized `sqlite_errorcode`, `sqlite_errorname`, `operation`, `uid`, `gid`, `errno`, and `detail` in `RestoreError` and `WORKER_DIAGNOSTIC`; `RESTORE_ERROR` reports `mutation_boundary_reached`, `recovery_performed`, `recovery_outcome`, `api_started_after_verification`, `fixture_isolation`, `systemctl_source`, and `privilege_drop_enabled`.

**Environment limitation:** this container (`uid=1000`) supports `unshare -Ur` with a single mapped UID but has no `newuidmap`/`newgidmap`, so it cannot execute real distinct Linux UID privilege drops (e.g. root→`nobody` 65534). Container integration tests exercise the **actual helper** (success + all 11 failure injections + SQLite `SQLITE_CANTOPEN` diagnostics + real filesystem permission boundaries) under same-UID ownership. Real distinct-UID privilege-drop fixture acceptance was subsequently confirmed by the operator in the disposable Docker integration test and native Arch Linux acceptance v8 (below), but live production restore (`3.1-3.3`) remains unexecuted.

### Next drill runbook prepared and fixture-validated

`docs/dr-live-task-restore-runbook.md` now invokes a dedicated reviewed helper `scripts/dr-live-task-restore.py` (pinned SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`) instead of inline Bash/Python DB manipulation. The helper fails closed on API stop/quiescence/handle failures, prepares and validates BOTH a coherent flat standalone recovery snapshot (`tasks-recovery-<label>.sqlite3`, `0600 root:root`, no subdirectories so `dr-backup-verify.py` stays compatible) and a staged replacement BEFORE the first live sidecar modification (the mutation boundary), recovers the verified original after any post-boundary failure, never starts the API with unverified DB state, uses real owner UID/GID dropping for live reads/renames, bounded timeouts, checksums, durable fsync, guarded staging, and sanitized JSON reports. `scripts/dr-live-task-restore-acceptance.py` (pinned SHA-256 `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`) is the hash-pinned native fixture-only acceptance harness using temporary SQLite databases and real non-root ownership (success + all 11 failure stages + systemctl stop failure). Container fixture tests drive the ACTUAL helper (`tests/dr_live_task_restore_helper_test.py`, 11 `unittest` cases wired into `just deploy-check`), plus `scripts/dr-live-task-restore-fixtures.py` + `tests/dr_live_task_restore_fixtures.py` and `tests/dr_live_task_restore_acceptance_test.py` (6 acceptance-harness regression cases). **Not executed against production**; `3.1-3.3` remain unchecked.

### Docker integration runner UnboundLocalError diagnosis and diagnostics hardening

The disposable Docker integration run reported `NATIVE_LIVE_RESTORE_ACCEPTANCE_FAILED: unexpected (UnboundLocalError)` and `DOCKER_TEST_EXIT_CODE=2` while all three source and reviewed-copy SHA-256 pins passed. Root cause: in `scripts/dr-live-task-restore-acceptance.py`, `safe_rep` was assigned only inside the `if proc.returncode != 0:` branch of the success case, but the `raise Stop(f"success case failed: {json.dumps(safe_rep, ...)}")` path was reachable on a non-zero-return success-case assertion failure with `safe_rep` unbound. The `raise Stop` now occurs inside that branch with the initialized sanitized `safe_rep` summary plus `diagnostic_excerpt(proc)`.

Unexpected exceptions in both the acceptance harness and `scripts/dr-live-task-restore.py` now emit a sanitized `UNEXPECTED_DIAGNOSTIC` JSON line (script basename, exception type name, `uid`, `gid`, and last five traceback frames as basename/line/function only, no paths, message text, private values, or credentials); the helper also embeds it in `RESTORE_ERROR`. Regression coverage in `tests/dr_live_task_restore_acceptance_test.py` reproduces the fake `RESTORE_OK` success-case failure (no `UnboundLocalError`), covers the initialized `safe_rep` non-zero-report path, and asserts sanitized `UNEXPECTED_DIAGNOSTIC` frames; `tests/dr_live_task_restore_helper_test.py` asserts the helper's sanitized unexpected-exception diagnostics and absence of leaked private strings.

`scripts/dr-live-task-restore-docker-test.sh` (and the paired `scripts/dr-live-task-restore-docker-it.sh`) retain all three updated SHA-256 pins, disposable `--network none` root-only-inside-container isolation with no production mounts/socket/privileges/credentials, and now capture harness output to an owner-only `/tmp` file, surface sanitized `DOCKER_TEST_DIAGNOSTIC:`/`DOCKER_IT_DIAGNOSTIC:` lines on failure, and remove the temporary file on exit; both runners are syntax-checked by `just deploy-check`. **No Docker CLI exists in this container, so the disposable Docker integration test was not re-executed here**; operator execution on the native host remains required, and `3.1-3.3` remain unchecked.

### `api_stop` sidecar assertion correction (acceptance-harness defect, not helper defect)

A subsequent disposable Docker integration run failed at `api_stop: stale sidecar attached after recovery` with all three checksums passing. Investigation of the actual helper showed `api_stop` is a **pre-boundary** injection: the helper stops the API, fails before quiescence, prepares no recovery snapshot or replacement, verifies the original database via `owner_basic_verify` (`logical_digest(immutable=False)`), and restarts the API. The original DB file and its valid `-wal`/`-shm` sidecars remain attached; no recovery or database replacement occurred. The acceptance harness applied its post-recovery "no sidecar" check unconditionally to every failure stage, so it mislabeled valid original WAL/SHM files as stale sidecars. Deleting those sidecars would have destroyed valid original state and was not done.

The acceptance harness (`scripts/dr-live-task-restore-acceptance.py`, now pinned SHA-256 `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`) now distinguishes the two phases with sanitized `lstat` identities (device/inode/UID/GID/mode) plus logical digests:
- **Pre-boundary (`api_stop`, `quiescence`, `handles`, `backup_prepare`, `recovery_prepare`, `staged_copy`):** original DB file identity preserved; valid owner-only `0600` regular `-wal`/`-shm` files remain present (SQLite may legitimately recreate their inodes on quiescence/reopen); no `-journal`; `logical_digest(immutable=False)` equals the original expected digest.
- **Post-boundary / success:** replacement DB inode differs from the original with `0600` owner ownership; `-journal` absent; any present `-wal`/`-shm` must be NEW owner-only `0600` regular files whose `(dev, ino)` differ from the original sidecars (never stale original sidecars); logical digest equals the fresh replacement (success) or the verified recovered original (failure recovery), and the standalone recovery snapshot digest equals the verified original.

Regression coverage: `tests/dr_live_task_restore_acceptance_test.py` (6 cases) unit-tests both assertion branches including SQLite sidecar inode recreation, missing/deleted original sidecars, stale sidecar rejection, and rollback-journal rejection, plus an end-to-end 12-case matrix driving the ACTUAL helper (success + all 11 failure stages) through the corrected assertions. `tests/dr_live_task_restore_helper_test.py` (11 cases) now asserts pre-boundary original DB inode + valid owner-only WAL/SHM preservation and post-boundary DB inode replacement + no stale sidecar inode reuse + recovery snapshot digest. All three Docker-runner pins, the runbook pins, and planning-record pins were updated to the new acceptance-harness hash; helper and verifier hashes are unchanged. Container fixture evidence is not native distinct-UID or production acceptance; `3.1-3.3` remain unchecked.

### Operator-confirmed distinct-UID Docker integration acceptance (isolated fixture evidence)

Operator-confirmed on the reviewed checkout via `scripts/dr-live-task-restore-docker-test.sh` in a disposable `--network none` container with no production mounts, Docker socket, privileges, host namespaces, or credentials; all three source and reviewed-copy SHA-256 pins passed.

- **Result:** `NATIVE_LIVE_RESTORE_ACCEPTANCE_PASSED` — **13/13 cases passed**: successful restore, all 11 injected failure stages (`api_stop`, `quiescence`, `handles`, `backup_prepare`, `recovery_prepare`, `staged_copy`, `sidecar_unlink`, `atomic_replace`, `pre_start_verify`, `api_start`, `post_start_verify`), and `systemctl stop` failure; `DOCKER_TEST_EXIT_CODE=0`.
- **Real distinct-UID privilege drop:** owner UID/GID `65534` (`nobody`), verifying pre-boundary original DB/WAL/SHM preservation, post-boundary replacement with no stale original sidecars, logical digests and file identities, standalone recovery snapshot, and guarded cleanup under real non-root ownership.
- **Exact tested script pins (unchanged):** verifier `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`; helper `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`; acceptance harness `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`. No helper or acceptance-harness defect was demonstrated after the assertion correction, so neither script was modified.
- **Claim boundary:** this is isolated disposable-container fixture acceptance with real distinct-UID privilege dropping, **not** native Arch Linux host acceptance and **not** live production restore evidence. `3.1-3.3` remain unchecked.
- **Prepared final native Arch Linux fixture-only acceptance command:** `docs/dr-live-task-restore-runbook.md` Stage 3 specifies the exact command using these three pins and the new versioned reviewed directory `/usr/local/lib/moto-dev-center/dr-review-v8` (root-owned `0700` dir, `0500` hash-gated copies, absolute `/usr/bin/python3 -I`, `env -i`, `--owner-user nobody`, `--tmp-root /tmp`, `--timeout-secs 60`).

### Operator-confirmed native Arch Linux fixture acceptance v8 and final production command plan

- **Operator-confirmed native fixture acceptance v8 PASSED** on Arch Linux from the root-owned `0500` hash-gated copies in `/usr/local/lib/moto-dev-center/dr-review-v8`: **13/13 cases passed**, real owner UID/GID `65534`, `EXIT_CODE=0`, helper SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`, verifier `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`, acceptance harness `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`. No production paths or services were touched. Neither the tested helper nor the acceptance harness was modified. This completes fixture-only native distinct-UID acceptance, **not** live production restore; `3.1-3.3` remain unchecked.
- **Final production Live Task Database Restore operator commands prepared** in `docs/dr-live-task-restore-runbook.md` for a **separately approved** maintenance window following the unexpected host shutdown: Stage 0a fresh read-only post-shutdown baseline (release/manifest/checksums, five-service states, loopback health, tailnet-only boundary, database/bridge metadata, owner-UID read-only integrity/schema/count checks, no root database open); Stage 0b verified fresh online backups via `dr-review-v8/dr-backup-verify.py verify` (Tasks + preservation-only AI Usage backup, flat `0600 root:root`, checksums, isolated restore) and `dr-review-v8/dr-live-task-restore.py preflight`; Stage 1 API-only downtime and `restore` with verified recovery/abort criteria; Stage 2 post-drill owner-UID read-only integrity/schema/count, file-identity and sidecar checks, AI Usage preservation evidence, backup SHA-256 and staging-residue checks, five-service health/isolation/negative-probe verification; Stage 4 sanitized evidence and claiming rules. Live AI usage database replacement remains out of scope and is never executed; prior 2026-12-26 evidence is historical only.
- **Execution boundary:** the command plan above was prepared without production access, sudo, deployment, commit, or archive; live execution was performed separately by the operator under approval and is recorded below.

### Operator-confirmed 2026-12-27 production Live Task Database Restore (`current native`, tasks 3.1–3.3)

Executed by the operator in a separately approved maintenance window on release `0.1.0-cb0be56` using the exact tested `/usr/local/lib/moto-dev-center/dr-review-v8` scripts and backup label `20261227T040044Z` (fresh post-shutdown baseline and verified online backups; API-only downtime; preservation-only AI usage backup with no AI usage database replacement).

- **Outcome:** `RESTORE_OK`, `EXIT_CODE=0`; task count `1` before and after; task inode `3222311` → `4757239` (API owner, `0600`); AI usage inode unchanged `2951776`; both schemas `user_version` `1`; all three backup/recovery checksums verified; all five services active; production health and isolation verification passed.
- **Timing and honest overrun:** restore executed at `04:05:25 UTC`; final verification completed at `05:06:22 UTC` (61 minutes from restore to final verification). **Maintenance-window overrun recorded honestly as a boundary** — the approved window duration/overrun is not minimized or reframed as within window; future live-restore windows should include a larger final-verification buffer.
- **Claim boundary:** tasks `3.1`, `3.2`, `3.3` are marked complete on this direct operator-confirmed evidence. `2.3`, `4.1-4.3`, `5.1-5.3` remain unchecked. Historical 2026-12-26 backup/rollback evidence remains historical and does not replace fresh pre-drill backups for later drills.

### Prepared uninstall and state-preservation runbook (tasks 4.1–4.3; drill executed under approval)

`docs/dr-uninstall-state-preservation-runbook.md` was reviewed and hardened before production approval:`deploy/scripts/deploy-production.sh do_uninstall` default scope removes only the five deployment units and empty runtime bridge directories (`/run/moto-dev-center-workspace`, `/run/moto-dev-center-docker`, `/run/moto-dev-center-ai-usage`) plus `daemon-reload`, preserving `/var/lib/moto-dev-center-tasks`, `/var/lib/moto-dev-center-ai-usage`, `/var/backups/moto-dev-center`, `/etc/moto-dev-center/*.env` and credentials, service accounts/groups, `/opt/moto-dev-center` releases/`current`, `/home`, `/srv/pi`, DevContainers, Tailscale policy, and unrelated services. Optional destructive flags (`--purge-release-root`, `--remove-accounts`) are **out of scope** and `4.3` is **deferred/unverified**.

- **Fixture proof (91 deployment fixture tests, not native evidence):** new `tests/deployment.test.ts` case `default uninstall and retained release reinstall with all five services active` (115 assertions) proves with all five units initially enabled/active: non-mutating `uninstall --dry-run`; exact default uninstall removing **only** the five expected units while preserving an unrelated unit, env files, synthetic credentials, local input marker, task/AI SQLite databases, backups, retained releases/`current`, and no `userdel`/`groupdel`; failing reinstall (`FAKE_SYSTEMD_ANALYZE_FAIL=1`) rolling back to **post-uninstall** state (units absent, services disabled/inactive, `current` retained) rather than original running state; clean `install --release 1.0.0-cb0be56` recovering units and preserving state; and separately approved `configure --enable-docker-monitoring --accept-docker-socket-risk` restoring the fifth active service.
- **Hardening:** all production deployment commands use explicit `MOTO_HUMAN_USER=moto` via `deploy_prod` and `set -euo pipefail` fail-closed blocks; protected-directory `sudo stat` distinguishes `ENOENT` from permission errors (never reports `ABSENT` on `EACCES`); protected backup checksums use `sudo sha256sum`; preservation verifies main DB inode/mode/ownership plus owner-UID read-only logical digest, integrity, `foreign_key_check`, `user_version`, and row count instead of requiring identical WAL/SHM inodes after graceful shutdown; exact `comm`/`diff` checks prove only the five expected unit files are removed; separately approved AI Usage provider prerequisites (`LoadCredential`, isolated Codex auth, `0750` local input) and Docker activation requirements (distinct non-root publisher account, `0750` bridge, fixed `/var/run/docker.sock`, risk acceptance, no Docker access for API/collector) are documented to return all five services to the original state. Tested reinstall-failure recovery is a clean re-run of `deploy_prod install --release 0.1.0-cb0be56` (then separately approved publisher re-activation), never manually recreating units or purging state. Final targeted safety correction: `stat_checked` handles expected ENOENT under `set -euo pipefail` without terminating while permission/other errors fail closed; `systemctl_state`/`assert_service_active`/`assert_service_removed` report exact `not-found`/`inactive` without appending `unknown` and fail closed on unexpected bus/permission errors; persistent Tasks DB inode/logical-digest preservation is separated from legitimate AI Usage publisher writes (`row_count >=` baseline) and runtime socket/bridge inode recreation; all five services are asserted active before the drill and after final reinstallation plus approved Docker re-activation; recovery explicitly avoids leaving services stopped because of harmless assertion drift. Focused regression coverage in `tests/dr_uninstall_runbook_test.py` (3 cases, wired into `just deploy-check`) executes the extracted runbook helpers against mocked `sudo`/`systemctl` and checks the runbook safety gates.

### Operator-confirmed 2026-12-27 production Uninstall & Reinstall Drill (`current native`, tasks 4.1–4.2)

Executed by the operator in an approved 30-minute maintenance window on release `0.1.0-cb0be56` with backup label `20261227T083822Z` (maintenance start `08:38:22 UTC`, actual uninstall `08:45:52 UTC`, final verification `08:47:39 UTC` — **completed within the approved window**).

- **Outcome:** exact five deployment units removed; all five services successfully restored; approved Docker monitoring successfully reactivated; existing database identities, ownership, and permissions preserved; both databases passed integrity checks before reinstall; both backup checksums remained valid. Initial production verification reported missing native collector provenance and passed on first retry without changes. Final API health, isolation, and Tailscale verification passed (`FINAL_VERIFICATION_PASSED`, `EXIT_CODE=0`).
- **Claim boundary:** tasks `4.1` and `4.2` are marked complete on this direct evidence. Independent credential and repository preservation beyond default uninstall scope and passing production/isolation verification was **not** separately recorded and is **not claimed**. Destructive optional flags (`--purge-release-root`, `--remove-accounts`) were not used; `4.3` remains deferred/unchecked.

### Prepared Host Reboot & Recovery Drill runbook (tasks 5.1–5.3, not executed)

`docs/dr-host-reboot-recovery-runbook.md` prepared the separately approved host reboot drill for release `0.1.0-cb0be56`: fresh pre-reboot baseline and verified backup gate, operator-owned reboot command only in the approved window, bounded post-reboot service/health/Tailscale/task/AI/collector-publisher freshness verification, explicit no-automatic-repair and truthful-unavailable-vs-zero rules, and manual recovery/failure handling for `5.3`. The drill was subsequently executed by the operator under approval and is recorded below.

### Operator-confirmed 2026-12-27 Host Reboot & Recovery Drill (`current native`, tasks 5.1–5.2)

- Release `0.1.0-cb0be56`; approved 30-minute maintenance window starting `2026-12-27 09:10:46 UTC`; backup label `20261227T091046Z`; new boot started `09:12:24 UTC`; final production verification `09:14:35 UTC`; boot ID changed `f8562225-f83e-4945-a958-155e4d956342` → `e5ed072e-246a-4c2c-8276-1aa3ff548f93`.
- Production services recovered automatically; production health and isolation verification passed; task count `1` and AI usage local event count `1676` preserved; database identities, ownership, and permissions preserved; both fresh backup checksums passed; Tailscale boundary preserved; worktree status remained unchanged (`POST_REBOOT_VERIFICATION_COMPLETED`, `EXIT_CODE=0`).
- **Claim boundary:** `5.1` and `5.2` are complete on direct evidence. `5.3` remains unchecked because no production service or task-state recovery failure occurred, so production failure recovery was not natively exercised. No separate collector/publisher stale-to-fresh transition timing was recorded for this reboot beyond passing production verification.

### Separate development environment finding (not production recovery)

The existing `dev-moto-dev-center` container failed to start after reboot because its SSH agent bind-mount source disappeared. The operator restored the old socket path using a private directory and symlink to the current valid SSH agent socket; the original container then started successfully without rebuilding. This is a **temporary development environment recovery workaround** recorded separately from production recovery and is **not** evidence for `5.3`. A durable SSH agent mount strategy (for example a stable host socket path or explicit post-reboot mount refresh) is documented as **future work** and is **not implemented** in this change.

### Final disaster recovery acceptance report

`docs/dr-acceptance-report.md` summarizes all evidence classes, completed drill evidence (17 → 19 tasks), and the remaining deferred/unverified boundaries (`2.3`, `4.3`, `5.3`).

- **Earlier drill runbook (executed 2026-12-26):** `docs/dr-rollback-recovery-runbook.md` covers retained-release rollback `0.1.0-cb0be56` → `0.1.0-a3895e3` → return to retained `0.1.0-cb0be56` without reinstalling, with mandatory fresh backup/isolated-restore verification, Stage 0 compatibility and dry-run checks, per-stage health/isolation/data preservation checks, abort and recovery steps, and explicit exclusion of production DB replacement.
- Claim boundary (as of 2026-12-26; `3.1-3.3`, `4.1-4.2`, `5.1-5.2` subsequently completed on 2026-12-27 evidence above): the 2026-12-26 backup evidence completes `1.3`, `1.4`, `7.1-7.3`; the 2026-12-26 rollback/recovery evidence completes `1.1`, `1.2`, `2.1`, `2.2`, `6.1-6.3`. Live AI database replacement remains out of scope; native failure-injection handling (`2.3`), destructive uninstall flag verification (`4.3`), and production failure recovery during reboot (`5.3`) remain unchecked. Historical backup evidence from 2026-12-26 does not replace fresh pre-drill backup verification for later drills.

## Operator-confirmed Phase B native evidence (`current native` class; not drill completion)

Confirmed by the operator on the native Arch host during Phase B preparation; recorded here from operator confirmation without reading production contents, credentials, or databases directly. This is **read-only/dry-run evidence only** and does not mark any live recovery drill (tasks 1.1-6.3 or 7.1-7.3) complete.

- Production release: `0.1.0-cb0be56`; current release remained unchanged throughout dry-runs.
- All five production services active; loopback API health OK.
- Live task and AI usage database schema versions (`PRAGMA user_version`): `1` and `1`; both database files mode `0600`.
- Retained-release inventory: 17 retained releases.
- Checksums verified for `cb0be56`, `a3895e3`, and `761bcd7-fallback`.
- Rollback dry-runs passed for `a3895e3` and `0.1.0-761bcd7-fallback` (so the fallback passed the read-only schema compatibility guard; no rollback was executed).
- Uninstall dry-run passed; no units, artifacts, or accounts changed.
- Post-dry-run production and isolation verification passed.
- **Operator-confirmed Phase B staging dry-run acceptance (subsequent current native confirmation):** acceptance-only artifact validation passed on native Arch Linux; the acceptance release was **not installed**; no staging directory was created; current remained `0.1.0-cb0be56`; all five services remained active. This completes Phase B preparation evidence without executing production staging or any live recovery drill.
- Detailed per-command sanitized outputs may be attached to the evidence record as available.

## Phase C backup and isolated restore verifier (prepared, not run against production)

`scripts/dr-backup-verify.py` (Python 3 stdlib only) and `docs/dr-backup-restore-runbook.md` implement the reviewable operator procedure for task and AI usage databases. Exact operator commands for later approval are in the runbook; no production command, sudo, service stop, or live restore was performed.

- **Root execution safety and hash gate:** never execute a user-writable worktree script as root. All root-only directory commands, reviewed-copy checksum/metadata checks, and conditional provisioning run via operator `sudo`; existing reviewed copy/directories are verified only, never overwritten or chmod/chowned. Ancestor paths are verified with symlinks rejected. The runbook pins SHA-256 `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`, `install -m 0500 -o root -g root`, absolute native interpreter `/usr/bin/python3 -I`, `env -i` sanitized environment, and chains `sha256sum -c - &&` so the script cannot execute before its hash matches. The verifier itself aborts (`2`) under root without a root-owned non-writable reviewed copy, non-symlinked ancestors, absolute `sys.executable`, and no `PYTHON*` overrides.
- **Fail-closed backup provisioning:** `/var/backups/moto-dev-center` is manually provisioned (`0700 root:root`) outside repositories/home/`srv/pi`/release root; the script never creates, chmods, or chowns it and aborts (`2`) on mode/ownership/symlink/location mismatch or any existing backup artifact that is not `0600` expected owner.
- **Owner-UID worker, private staging, root coordination only:** root (`coordinator_uid=0`) reads only source metadata, creates a private root-owned `moto-dr-stage.*` directory with an owner-owned `0700` subdir per DB, and forks a worker that drops to `setgroups([])`/`setgid(db_gid)`/`setuid(db_uid)` before opening the live DB with `mode=ro&query_only=ON`. Root never opens a live production DB/WAL/SHM, so root-owned production sidecars cannot be created. The worker writes a private staged snapshot; root validates its SHA-256/integrity/FK/schema/metadata and isolated restore, then preserves a verified `0600 root:root` copy in protected backup storage with no-overwrite semantics. Fixed source ownership/mode/inode and sidecar set are enforced (abort `5`), while normal concurrent commits are recorded as `concurrent_live_activity` rather than misreported as corruption or a stationary live DB. Sanitized evidence includes `backup_worker_uid` and `backup_worker_ran_as_db_owner` for native confirmation.
- **Protected backup preservation:** `0600` backups created with `O_EXCL|O_NOFOLLOW` and unique label; existing successful backups are never overwritten or automatically deleted; incomplete current-run backups and isolated temp restore dirs are removed on any failure or interruption, leaving prior backups intact.
- **Verification and bounded aborts:** SHA-256, `integrity_check` `ok`, empty `foreign_key_check`, `PRAGMA user_version` equal to expected schema (`1`), bounded sanitized metadata (table names and row counts only), `--timeout-secs` (default 60, max 600) via monotonic deadline/SQLite progress handler, exit `2` unsafe/permission/existing/interrupt (`130` on KeyboardInterrupt), `3` verification/backup failure, `4` deadline, `5` source identity; no sensitive values or tracebacks printed; `--json-report` writes owner-only `0600` sanitized evidence.
- **Fixture tests:** `tests/dr_backup_verify_fixtures.py` (16 `unittest` cases, wired into `just deploy-check`) covers uncheckpointed WAL inclusion, active background WAL writer concurrent commits, source identity preservation, private staged snapshot + isolated restore validation/cleanup, sanitized output/report, read-only preflight, wrong schema, foreign-key violation, fail-closed backup dir (loose/symlinked/in-repo/wrong owner), root execution guard (user-writable/clean env), symlink-ancestor rejection, mocked root-coordinator worker privilege-drop paths, missing `-shm` refusal, source identity/sidecar-set mutation, bounded timeout/incomplete backup removal, interruption/permission/corrupt snapshot handling, and previous backup preservation. **Fixture tests do not prove native UID isolation**; that requires native-host approval and evidence.
- **Additional dependencies not covered by DB backups:** env/unit configuration and accounts, current symlink and 17 retained releases with manifests/checksums/binaries, credentials and isolated Codex auth/local Pi input, runtime bridges, repositories/home/Pi/DevContainer/Tailscale policy, and unrelated services (full inventory above and in the runbook).

**Bun duplicate-count investigation (resolved):** `just deploy-check` briefly reported 180 Bun tests across 2 files instead of 90 across 1. Cause was not duplicate test execution inside `tests/deployment.test.ts`; the temporary acceptance-only source checkout `target/dr-acceptance/source-cb0be56/tests/` created during Phase B contained 14 duplicate `*.test.ts` files that Bun auto-discovered from the repository cwd even when passed an explicit path. Removing that temporary source checkout (retaining only the acceptance-only artifact root, which has no test files) restored `90 pass / 0 fail` across 1 file.

## Final native fixture-only acceptance harness (prepared, not executed)

`scripts/dr-backup-native-acceptance.py` (pinned SHA-256 `2b34804efcacbca625b10ac242ff67f6817943719fb6921e3e37e00af7945677`) is a fixture-only operator acceptance harness for the reviewed verifier (`0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`) on native Arch Linux. Exact conditional root-only reviewed-copy provisioning, hash-gate commands, absolute `/usr/bin/python3 -I` + `env -i` execution, and expected sanitized JSON results are recorded in `docs/dr-backup-restore-runbook.md`. It uses only temporary SQLite databases under `/tmp`, an explicitly specified existing non-root account (`nobody` by default), and Python 3 stdlib; no new accounts/packages, no production DB/credentials, no services stopped. The operator retry installs into a new versioned reviewed-copy directory `/usr/local/lib/moto-dev-center/dr-review-v2` without overwriting earlier root-reviewed copies. The native failure `owner backup worker failed (exit 2)` was traced to `EACCES` (errno 13) from non-traversable root-owned `0700` ancestors after privilege drop; fixed with `0711` root-owned traverse-only staging parents (verifier `moto-dr-stage.*` and harness fixture staging root) plus owner-traversable fixture root, and sanitized `WORKER_DIAGNOSTIC` operation/errno reporting, without changing production directory permissions or reading live databases as root.

The harness verifies: actual privilege drop to the intended non-root UID/GID (`coordinator_uid=0`, `worker_uids == fixture_owner_uid`, `setgroups([])`/`setgid`/`setuid`), worker access to its private `0700` owner-owned snapshot dir beneath root-owned `moto-dr-stage.*`, unchanged non-root ownership/mode/inode of source DB and `-wal`/`-shm` (no root-owned sidecars), no-follow `0600 root:root` protected backup handoff with SHA-256 and integrity/foreign-key/schema validation of the final copy, isolated restore and integrity verification, bounded timeout exit `4` with prior backups preserved and staging cleaned, symlink no-follow negative check exit `2`, and guarded fixture-only cleanup. It has **not** been executed here; fixture code checks on the native host do not by themselves prove production native UID isolation.

## Sanitized Phase B evidence checklist and evidence classes

**Evidence classes (never conflate):** `historical` = recorded native results for older releases (for example RC1 isolated task restore, `0.1.0-a4e1c45` reboot, 2026-12-25 CLI acceptance); `fixture` = container/temporary-root automated tests, container-built acceptance-only artifact checks, and isolated temp restore; `current native` = operator-confirmed Phase B read-only recaptures/dry-runs and any separately approved Phase C drill on `0.1.0-cb0be56`.

For each Phase B item record: approval/window reference (if applicable), host and release `0.1.0-cb0be56`, UTC timestamps, exact commands, exit codes, sanitized stdout/stderr summaries, current vs baseline differences, retained-release inventory/checksum/compatibility results, five-service enabled/active states, state/bridge/env mode+owner metadata, `PRAGMA user_version` integers, isolation verifier outcomes, and all untested/failed boundaries. **Never record** env values, credentials, provider data, token usage rows, task titles/contents, raw Pi content, transcripts, or private repository contents. Cleanup removes only temporary fixture/restore directories; verified backups and sanitized evidence are retained at the approved record location.

## Risks / Trade-offs

- **Live restore or rollback could lose/corrupt task data or disrupt production** → Require verified online backup + isolated restore proof, explicit approval, maintenance window, documented recovery/rollback-of-drill, and stop only related API service; never mutate live DB during backup/isolation checks.
- **Uninstall/reboot could affect unrelated services or host state** → Restrict to explicitly selected deployment-owned artifacts/services, preserve repositories/home/Pi/credentials/unrelated services, record exact flags and post-checks, and follow manual recovery only.
- **Evidence could overstate partial drills** → Separate unchecked tasks per drill and require post-recovery/evidence completion before checking any task; explicitly record untested/failed boundaries.
- **Maintenance window drift or operator ambiguity** → Approval names drill/release/window/operator; approval does not carry across drills/windows; documentation is recorded before execution.
- **Operational cost/downtime** → Keep drills deferred and opt-in; isolated restore remains the routine safe verification, while disruptive live drills occur only when the operator explicitly schedules them.

## Migration Plan

1. Review and approve this planning-only change; keep it active and unarchived.
2. For each approved drill, record separate operator approval and maintenance window, create/verify pre-drill backups and recovery procedures, execute the drill, run post-recovery verification, and record sanitized evidence in the production deployment documentation.
3. Mark only actually completed drill tasks as checked; if a drill fails or is deferred, retain the relevant tasks unchecked and document blockers/failures and untested boundaries.

No rerun of the disaster recovery tasks is performed by repository automation. Existing task-management safety requirements remain unchanged.

## Open Questions

- Exact maintenance-window scheduling and operator approval identifier/record location can be selected at drill time without changing the requirements.
- Which retained target release(s) beyond stable `0.1.0-2d185ab` and RC1 should be included in a future rollback/re-upgrade drill can be chosen when scheduling; the requirement to verify retained compatible rollback and re-upgrade remains.
- Confirmation of the operator-reported `0.1.0-cb0be56` baseline via read-only `status`/`verify` (including which of the five services are enabled and which optional bridges are active) and selection of the exact approval record/maintenance-window location are deferred to drill scheduling.
- Whether an uninstall drill includes any optional destructive flag (`--purge-release-root`, `--remove-accounts`) requires separate explicit operator selection; the default planning scope intentionally omits them.

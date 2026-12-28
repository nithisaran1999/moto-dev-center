# Native live task database restore drill runbook (dedicated reviewed helper)

**Scope:** Phase C task `3.1-3.3` for `verify-disaster-recovery` on native Arch Linux (`0.1.0-cb0be56`). **Not executed** in preparing this runbook; every production command below is for a **separately approved maintenance window only**. Native fixture-only acceptance v8 **PASSED** on Arch Linux (13/13 cases, real owner UID/GID `65534`, `EXIT_CODE=0`, helper SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`) using the exact `dr-review-v8` pinned scripts; fixture acceptance is a prerequisite, **not** live restore evidence.

- **Only** `moto-dev-center-api.service` is stopped, and only by the reviewed helper during the replacement window; the other four production services stay active.
- **Live AI usage database replacement remains out of scope** (`/var/lib/moto-dev-center-ai-usage/usage.sqlite3`, sidecars, isolated auth, local input, credentials are never modified). The online backup verifier creates a preservation-only AI usage backup; no AI usage database is replaced.
- Implementation: `scripts/dr-live-task-restore.py` (dedicated reviewed coordinator; no inline Bash/Python database procedure). It fails closed on API stop/quiescence/handle failures, prepares and validates **both** a coherent flat standalone recovery snapshot and a staged replacement **before** the first live sidecar modification (the mutation boundary), recovers the verified original after any failure beyond that boundary, never starts the API with unverified database state, uses owner-only live reads/renames with real UID/GID dropping, preserves flat `0600 root:root` backup files (compatible with `dr-backup-verify.py`), bounded timeouts, checksums, durable fsync, guarded staging, and sanitized JSON reports.

## Pinned hashes and variables (operator approval first)

Record separate explicit operator approval naming this drill, the current release confirmed by the fresh post-shutdown baseline below, host, maintenance window, responsible operator, API-only downtime, expected task count, abort criteria, and recovery steps. Earlier approvals (including rollback/recovery and fixture acceptance) do **not** authorize this live drill.

- `scripts/dr-backup-verify.py`: `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`
- `scripts/dr-live-task-restore.py`: `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`
- `scripts/dr-live-task-restore-acceptance.py`: `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`

```bash
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1   # new versioned dir; never overwrite earlier copies
PY=/usr/bin/python3
VERIFIER_NAME=dr-backup-verify.py
HELPER_NAME=dr-live-task-restore.py
ACCEPTANCE_NAME=dr-live-task-restore-acceptance.py
VERIFIER_DEST="$REVIEWED_DIR/$VERIFIER_NAME"
HELPER_DEST="$REVIEWED_DIR/$HELPER_NAME"
ACCEPTANCE_DEST="$REVIEWED_DIR/$ACCEPTANCE_NAME"
VERIFIER_PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
HELPER_PIN="e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9"
ACCEPTANCE_PIN="206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab"
TASK_DIR=/var/lib/moto-dev-center-tasks
BACKUP_DIR=/var/backups/moto-dev-center
LABEL="$(date -u +%Y%m%dT%H%M%SZ)"
FRESH="tasks-${LABEL}.sqlite3"
```

## Stage 0 — Conditional root-owned reviewed copies, hash gate, baseline and fresh backup

Never overwrite existing reviewed copies or change existing directory ownership/permissions. Verify ancestor ownership/mode and reject symlinks. No script executes before its hash matches.

```bash
for f in "$VERIFIER_NAME" "$HELPER_NAME" "$ACCEPTANCE_NAME"; do
  case "$f" in
    "$VERIFIER_NAME") pin="$VERIFIER_PIN" ;;
    "$HELPER_NAME") pin="$HELPER_PIN" ;;
    "$ACCEPTANCE_NAME") pin="$ACCEPTANCE_PIN" ;;
  esac
  printf '%s  %s\n' "$pin" "$REPO/scripts/$f" | sha256sum -c -
done
sudo test -x "$PY"
sudo "$PY" --version
sudo env REPO="$REPO" REVIEWED_DIR="$REVIEWED_DIR" \
  VERIFIER_NAME="$VERIFIER_NAME" HELPER_NAME="$HELPER_NAME" ACCEPTANCE_NAME="$ACCEPTANCE_NAME" \
  VERIFIER_PIN="$VERIFIER_PIN" HELPER_PIN="$HELPER_PIN" ACCEPTANCE_PIN="$ACCEPTANCE_PIN" \
  bash -c '
    set -euo pipefail
    for p in /usr /usr/local /usr/local/lib /usr/local/lib/moto-dev-center; do
      [ -d "$p" ] && [ ! -L "$p" ] || { echo "STOP: ancestor missing or symlink: $p"; exit 2; }
      [ "$(stat -c %U:%G "$p")" = "root:root" ] || { echo "STOP: ancestor not root:root: $p"; exit 2; }
      mode="$(stat -c %a "$p")"
      [ "$(( 8#$mode & 022 ))" -eq 0 ] || { echo "STOP: ancestor group/world writable: $p ($mode)"; exit 2; }
    done
    [ ! -L "$REVIEWED_DIR" ] || { echo "STOP: symlink reviewed directory"; exit 2; }
    if [ -e "$REVIEWED_DIR" ]; then
      [ -d "$REVIEWED_DIR" ] || { echo "STOP: existing path is not a real directory"; exit 2; }
      [ "$(stat -c %a "$REVIEWED_DIR")" = "700" ] && [ "$(stat -c %U:%G "$REVIEWED_DIR")" = "root:root" ] \
        || { echo "STOP: existing directory mode/owner mismatch; not changed"; exit 2; }
    else
      install -d -m 0700 -o root -g root "$REVIEWED_DIR"
    fi
    for spec in "$VERIFIER_NAME:$VERIFIER_PIN" "$HELPER_NAME:$HELPER_PIN" "$ACCEPTANCE_NAME:$ACCEPTANCE_PIN"; do
      name="${spec%%:*}"; pin="${spec#*:}"
      dest="$REVIEWED_DIR/$name"; src="$REPO/scripts/$name"
      if [ -e "$dest" ] || [ -L "$dest" ]; then
        [ -f "$dest" ] && [ ! -L "$dest" ] || { echo "STOP: existing copy is not a regular file: $dest"; exit 2; }
        [ "$(stat -c %a "$dest")" = "500" ] && [ "$(stat -c %U:%G "$dest")" = "root:root" ] \
          || { echo "STOP: existing copy mode/owner mismatch; not changed: $dest"; exit 2; }
        printf "%s  %s\n" "$pin" "$dest" | sha256sum -c -
      else
        install -m 0500 -o root -g root "$src" "$dest"
        printf "%s  %s\n" "$pin" "$dest" | sha256sum -c -
      fi
      stat -c "%n mode=%a owner=%U:%G" "$dest"
    done
  '
```

### Stage 0a — Fresh production baseline after the unexpected host shutdown (read-only)

The unexpected host shutdown invalidates any assumption that the 2026-12-26 release, service, bridge, or database state still holds. Recapture the complete read-only baseline in this approved window before any backup or service action; all earlier backups/evidence are **historical only** and do not authorize live replacement. Never print env values, credentials, provider data, or task contents; root never opens live databases.

```bash
CURRENT_NAME="$(basename "$(readlink -f /opt/moto-dev-center/current)")"
printf 'current_release=%s\n' "$CURRENT_NAME"
"$REPO/deploy/scripts/deploy-production.sh" status
sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release "$CURRENT_NAME"
sudo "$REPO/deploy/scripts/deploy-production.sh" verify
(cd /opt/moto-dev-center/current && sha256sum -c SHA256SUMS)
python3 - <<'PY'
import json, pathlib
d = json.loads(pathlib.Path("/opt/moto-dev-center/current/release.json").read_text())
for k in ("release", "version", "git_commit", "task_schema_version", "ai_usage_schema_version", "components"):
    print(f"{k}={d.get(k)}")
PY
for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
for p in /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/backups/moto-dev-center /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /run/moto-dev-center-workspace/snapshot.json /run/moto-dev-center-docker/snapshot.json \
  /run/moto-dev-center-ai-usage/snapshot.json; do
  stat -c '%n mode=%a owner=%U:%G inode=%i size=%s type=%F' "$p"
done
for sfx in "" -wal -shm -journal; do
  p="/var/lib/moto-dev-center-tasks/tasks.sqlite3${sfx}"
  [ -e "$p" ] && stat -c '%n mode=%a owner=%U:%G inode=%i' "$p" || printf '%s ABSENT\n' "$p"
done
# Owner-UID read-only metadata checks (no root database open, no row contents).
sudo -u moto-dev-center-api "$PY" -I -c '
import sqlite3
c = sqlite3.connect("file:/var/lib/moto-dev-center-tasks/tasks.sqlite3?mode=ro", uri=True)
print("tasks_integrity=", c.execute("PRAGMA integrity_check").fetchone()[0])
print("tasks_foreign_key_check=", len(c.execute("PRAGMA foreign_key_check").fetchall()))
print("tasks_user_version=", c.execute("PRAGMA user_version").fetchone()[0])
print("tasks_count=", c.execute("SELECT count(*) FROM tasks").fetchone()[0])
c.close()'
sudo -u moto-dev-center-ai-usage "$PY" -I -c '
import sqlite3
c = sqlite3.connect("file:/var/lib/moto-dev-center-ai-usage/usage.sqlite3?mode=ro", uri=True)
print("ai_user_version=", c.execute("PRAGMA user_version").fetchone()[0])
c.close()'
```

Record the baseline release, five-service states, health, tailnet boundary, database ownership/modes/inodes, task count, and both `user_version` integers. **Stage 0a stop:** any release/service/health/isolation deviation, database integrity failure, wrong schema/ownership/mode, or unexpected backup-directory permissions → stop and do not proceed to backup or API downtime.

### Stage 0b — Verified fresh online backups and live restore preflight

`dr-backup-verify.py verify` creates owner-worker WAL-consistent online backups for Tasks and AI Usage into fail-closed `/var/backups/moto-dev-center` (`0700 root:root`, flat `0600 root:root` files) and validates checksum, integrity, foreign keys, schema, metadata, and isolated restore. The AI usage backup is **preservation evidence only**; no AI usage database replacement is performed. Use a fresh `$LABEL` that does not collide with any existing backup.

```bash
printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_DEST" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$VERIFIER_DEST" verify \
  --label "$LABEL" \
  --expected-task-schema 1 --expected-ai-schema 1 \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api --expected-ai-owner moto-dev-center-ai-usage \
  --stage-tmp-root /tmp --timeout-secs 60 \
  --json-report "$BACKUP_DIR/dr-evidence-${LABEL}.json"
sha256sum "$BACKUP_DIR/$FRESH" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"

printf '%s  %s\n' "$HELPER_PIN" "$HELPER_DEST" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$HELPER_DEST" preflight \
  --fresh-backup "$FRESH" --label "$LABEL" \
  --expected-task-schema 1 --expected-task-count 1 \
  --timeout-secs 120 \
  --json-report "$BACKUP_DIR/dr-live-preflight-${LABEL}.json"
```

**Stage 0 stop:** any hash/metadata failure, verifier or preflight exit `2`/`3`/`4`/`5`, existing backup collision, or baseline/service deviation → stop; no API stop, no live replacement.

## Stage 1 — API-only downtime and verified restore/recovery (dedicated reviewed helper)

Only `moto-dev-center-api.service` is stopped by the helper; record UTC start/end timestamps of the API-only downtime from the helper JSON report (`stages` includes `api_stopped` and `api_started_after_verification`). The other four services are never stopped or modified. Run only after Stage 0a baseline and Stage 0b verified backups + preflight all pass.

```bash
printf '%s  %s\n' "$HELPER_PIN" "$HELPER_DEST" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$HELPER_DEST" restore \
  --fresh-backup "$FRESH" --label "$LABEL" \
  --expected-task-schema 1 --expected-task-count 1 \
  --timeout-secs 120 \
  --json-report "$BACKUP_DIR/dr-live-restore-${LABEL}.json"
```

Expected: exit `0`, `"result": "RESTORE_OK"`, `coordinator_uid=0`, `mutation_boundary_reached=true`, `recovery_performed=false`, `api_started_after_verification=true`, `fresh_metadata` equals stored backup SHA-256 and evidence JSON, `tasks-recovery-${LABEL}.sqlite3` exists as a flat `0600 root:root` file in `/var/backups/moto-dev-center` (no subdirectories), staging cleaned. Verify `sudo stat -c '%n mode=%a owner=%U:%G inode=%i' "$BACKUP_DIR/tasks-recovery-${LABEL}.sqlite3"` and that the live DB inode changed from the Stage 0a baseline while remaining `0600` owner-owned.

**Helper-enforced stop/recovery conditions:**
- API stop failure or quiescence/fd-handle failure → abort before mutation boundary; API restarted only after read-only integrity/schema/count verification.
- Any failure at or after the first live sidecar modification → automatic atomic recovery from the validated standalone recovery snapshot; API started only after recovered database verification; report `"recovery_performed": true`, `"recovery_outcome": "recovered_original"`, and original task state restored with no stale original WAL/SHM attached.
- Non-zero `RESTORE_ERROR` reports are sanitized JSON with `code`, `stage`, `reason`, `mutation_boundary_reached`, `recovery_performed`, `recovery_outcome`, and `api_started_after_verification` (no contents, credentials, or tracebacks). Any non-zero exit means **do not mark `3.1-3.3` complete**; record the failure and follow the documented manual recovery using `tasks-recovery-${LABEL}.sqlite3` only under separate explicit approval.

## Stage 2 — Post-drill integrity, health, isolation, and preservation verification

Compare every check against the fresh Stage 0a baseline (not older historical records). No AI usage database or sidecar was replaced.

```bash
readlink -f /opt/moto-dev-center/current   # matches Stage 0a baseline
"$REPO/deploy/scripts/deploy-production.sh" status
sudo "$REPO/deploy/scripts/deploy-production.sh" verify
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done
# Owner-UID read-only post-drill task integrity/schema/count (no root database open, no row contents).
sudo -u moto-dev-center-api "$PY" -I -c '
import sqlite3
c = sqlite3.connect("file:/var/lib/moto-dev-center-tasks/tasks.sqlite3?mode=ro", uri=True)
print("tasks_integrity=", c.execute("PRAGMA integrity_check").fetchone()[0])
print("tasks_foreign_key_check=", len(c.execute("PRAGMA foreign_key_check").fetchall()))
print("tasks_user_version=", c.execute("PRAGMA user_version").fetchone()[0])
print("tasks_count=", c.execute("SELECT count(*) FROM tasks").fetchone()[0])
c.close()'
for sfx in "" -wal -shm -journal; do
  p="/var/lib/moto-dev-center-tasks/tasks.sqlite3${sfx}"
  [ -e "$p" ] && stat -c '%n mode=%a owner=%U:%G inode=%i' "$p" || printf '%s ABSENT\n' "$p"
done
# AI Usage preservation evidence only (read-only metadata + schema; no replacement).
stat -c '%n mode=%a owner=%U:%G inode=%i size=%s' \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3
sudo -u moto-dev-center-ai-usage "$PY" -I -c 'import sqlite3; c=sqlite3.connect("file:/var/lib/moto-dev-center-ai-usage/usage.sqlite3?mode=ro", uri=True); print("ai_user_version=", c.execute("PRAGMA user_version").fetchone()[0]); c.close()'
sha256sum "$BACKUP_DIR/$FRESH" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3" \
  "$BACKUP_DIR/tasks-recovery-${LABEL}.sqlite3"
find /tmp -maxdepth 1 -name 'moto-dr-live-restore.*' -print
test -x /opt/moto-dev-center/current/bin/moto-workspace-operator && echo "workspace_operator_cli=available"
```

Expected: `tasks_integrity=ok`, empty `tasks_foreign_key_check`, `tasks_user_version=1`, task count unchanged from Stage 0a baseline; live task DB `0600` `moto-dev-center-api` with changed inode and no stale original sidecars; AI Usage DB identity/mode/inode/schema unchanged from Stage 0a; all stored flat backups `0600 root:root` with matching SHA-256; no `moto-dr-live-restore.*` staging residue in `/tmp`; five services in baseline enabled/active states; loopback `200 OK`, tailnet-only HTTPS with no Funnel/public exposure.

`deploy-production.sh verify` covers negative Origin `403`, invalid content-type `415`, spoofed headers `403`, no CORS, disabled/enabled task behavior, collector/publisher task denial, loopback binding, socket/bridge modes, and cross-service isolation without reading task contents.

**Stage 2 stop/recovery:** any verification/isolation/task/AI deviation → do not mark `3.1-3.3` complete; follow documented manual recovery in `docs/production-deployment.md` using the preserved `tasks-recovery-${LABEL}.sqlite3` only under separate explicit approval; never overwrite live state automatically or start the API with unverified database state.

## Stage 3 — Native Arch Linux fixture-only acceptance (operator-confirmed v8 PASSED)

**Operator-confirmed native fixture evidence (`dr-review-v8`):** all **13/13 cases passed** (successful restore, all 11 injected failure stages, `systemctl stop` failure), real owner UID/GID `65534`, `EXIT_CODE=0`, helper SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`, verifier `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`, acceptance harness `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`. No production paths or services were touched; this is fixture acceptance, **not** live restore evidence.

Exact reproducible acceptance command (root-owned `0500` hash-gated copies in `/usr/local/lib/moto-dev-center/dr-review-jobs-v1` for the updated verifier, earlier `dr-review-v8` evidence retained as historical, temporary SQLite databases under `/tmp`, real privilege drop to `nobody`, no new accounts/packages):

```bash
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
PY=/usr/bin/python3
VERIFIER_NAME=dr-backup-verify.py
HELPER_NAME=dr-live-task-restore.py
ACCEPTANCE_NAME=dr-live-task-restore-acceptance.py
OWNER_USER=nobody   # existing non-root Arch account; may be set to another existing non-root login
VERIFIER_PIN=2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045
HELPER_PIN=e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9
ACCEPTANCE_PIN=206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab

# Hash gates on the reviewed source checkout before any root command.
for spec in "$VERIFIER_NAME:$VERIFIER_PIN" "$HELPER_NAME:$HELPER_PIN" "$ACCEPTANCE_NAME:$ACCEPTANCE_PIN"; do
  name="${spec%%:*}"; pin="${spec#*:}"
  printf '%s  %s\n' "$pin" "$REPO/scripts/$name" | sha256sum -c -
done

# Stage 0 above conditionally installs all three root-owned 0500 reviewed copies into $REVIEWED_DIR.
sudo test -d "$REVIEWED_DIR" && test "$(sudo stat -c %a "$REVIEWED_DIR")" = 700
printf '%s  %s\n' "$VERIFIER_PIN" "$REVIEWED_DIR/$VERIFIER_NAME" | sudo sha256sum -c - && \
printf '%s  %s\n' "$HELPER_PIN" "$REVIEWED_DIR/$HELPER_NAME" | sudo sha256sum -c - && \
printf '%s  %s\n' "$ACCEPTANCE_PIN" "$REVIEWED_DIR/$ACCEPTANCE_NAME" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_DIR/$ACCEPTANCE_NAME" \
  --helper "$REVIEWED_DIR/$HELPER_NAME" \
  --pin "$HELPER_PIN" \
  --python-bin "$PY" \
  --owner-user "$OWNER_USER" \
  --tmp-root /tmp \
  --timeout-secs 60
```

Expected: `"result": "NATIVE_LIVE_RESTORE_ACCEPTANCE_PASSED"` with all 13 cases (success + 11 injected failure stages + `systemctl stop` failure); no production paths or services touched.

**Verified disposable Docker integration acceptance (isolated fixture evidence, not production acceptance):** `scripts/dr-live-task-restore-docker-test.sh` ran the reviewed acceptance harness in a disposable `--network none` container with no production bind mounts or Docker socket, no privileged/host namespaces/credentials, and all three SHA-256 pins verified. Operator-confirmed result: **13/13 cases passed** (successful restore, all 11 injected failure stages, `systemctl stop` failure), **owner UID/GID `65534`** (`nobody`), helper SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`, verifier `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`, acceptance harness `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`, `DOCKER_TEST_EXIT_CODE=0`. This complements the operator-confirmed native Arch Linux fixture acceptance v8 above; it does **not** mark production tasks `3.1-3.3` complete.

**Remaining boundary:** native fixture-only acceptance with `dr-review-v8` is complete, but live production task database replacement (`3.1-3.3`) requires a separately approved maintenance window, the fresh post-shutdown baseline, verified online backups, preflight, API-only downtime, verified restore/recovery, and post-drill integrity/health checks above. None of those live steps has been performed; `3.1-3.3` remain unchecked.

## Stage 4 — Evidence and claiming

Record sanitized evidence: approval/window, fresh post-shutdown baseline, UTC timestamps, commands/exit codes, API-only downtime, preservation-only AI usage backup plus fresh Tasks backup and standalone recovery snapshot filenames/SHA-256, helper JSON reports, post-drill integrity/health/isolation verification, failures, and untested boundaries; no env values, credentials, provider data, task contents, raw Pi content, or transcripts. Mark `3.1`, `3.2`, `3.3` complete only after all live stages pass; keep `2.3`, `4.1-4.3`, `5.1-5.3` unchecked unless separately evidenced.

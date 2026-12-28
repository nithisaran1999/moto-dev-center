# Disaster recovery backup and isolated restore operator runbook

**Scope:** Phase C preparation for `verify-disaster-recovery` on the native Arch Linux host (`0.1.0-cb0be56`). Covers consistent online SQLite backups of the **task** and **AI usage** databases plus **isolated temporary-directory restore verification** for both.

**Explicitly out of scope:** live task or AI usage database replacement, stopping/restarting services, rollback, uninstall, reboot, deployment, sudo by repository automation, and reading task contents, provider records, credentials, tokens, or raw Pi data. Isolated restore verification is **not** live restore evidence.

**Native UID isolation boundary:** fixture tests mock privilege-drop paths and do **not** prove native UID isolation. Only the operator's native-host verification (reviewed copy hash, `backup_worker_uid`/`backup_worker_ran_as_db_owner` evidence, and sidecar ownership checks) can establish that the worker ran as each database owner and created no root-owned production WAL/SHM sidecars.

## Exact native operator commands for later approval

Set these variables in the operator shell; all directory checks, provisioning, checksum verification, and execution below are explicit operator actions (never automated):

```bash
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
REVIEWED_SCRIPT="$REVIEWED_DIR/dr-backup-verify.py"
PY=/usr/bin/python3
PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
LABEL="$(date -u +%Y%m%dT%H%M%SZ)"
```

### 1. Absolute interpreter, ancestor verification, conditional reviewed copy, and hash gate

Never execute any script before its hash matches. Root-only directory commands use `sudo`; the `&&` chain stops before execution on any checksum, metadata, ancestor, or provisioning failure. An existing reviewed copy or directory is **verified only**, never overwritten or chmod/chowned.

```bash
# Worktree source review (unprivileged) and absolute native interpreter check.
(cd "$REPO" && printf '%s  scripts/dr-backup-verify.py\n' "$PIN" | sha256sum -c -)
sudo test -x "$PY"
sudo "$PY" --version

sudo env PIN="$PIN" REPO="$REPO" bash -c '
  set -euo pipefail
  dir=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
  f="$dir/dr-backup-verify.py"
  for p in /usr/local /usr/local/lib /usr/local/lib/moto-dev-center "$dir"; do
    [ ! -L "$p" ] || { echo "STOP: symlink ancestor $p"; exit 2; }
  done
  if [ -e "$dir" ] || [ -L "$dir" ]; then
    [ -d "$dir" ] && [ ! -L "$dir" ] || { echo "STOP: existing path is not a real directory"; exit 2; }
    [ "$(stat -c %a "$dir")" = "700" ] && [ "$(stat -c %U:%G "$dir")" = "root:root" ] \
      || { echo "STOP: existing directory mode/owner mismatch; not changed"; exit 2; }
  else
    install -d -m 0700 -o root -g root "$dir"
  fi
  if [ -e "$f" ] || [ -L "$f" ]; then
    [ -f "$f" ] && [ ! -L "$f" ] || { echo "STOP: existing reviewed copy is not a regular file"; exit 2; }
    [ "$(stat -c %a "$f")" = "500" ] && [ "$(stat -c %U:%G "$f")" = "root:root" ] \
      || { echo "STOP: existing copy mode/owner mismatch; not changed"; exit 2; }
  else
    install -m 0500 -o root -g root "$REPO/scripts/dr-backup-verify.py" "$f"
  fi
  (cd "$dir" && printf "%s  dr-backup-verify.py\n" "$PIN" | sha256sum -c -)
  stat -c "%n mode=%a owner=%U:%G" "$dir" "$f"
' && echo "REVIEWED_COPY_VERIFIED"
```

Expected: directory `0700 root:root`, file `0500 root:root`, no symlink ancestors, hash `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`. If any check fails, **stop**; do not run the verifier.

### 2. Conditional fail-closed backup-directory verification/provisioning

```bash
# Only if /var/backups/moto-dev-center does not already exist:
sudo install -d -m 0700 -o root -g root /var/backups/moto-dev-center

# Verify-only if it already exists; never change mode/ownership.
sudo stat -c '%n mode=%a owner=%U:%G type=%F' /var/backups/moto-dev-center
# Expected: mode=0700 owner=root:root type=directory.
```
The verifier itself never creates, chmods, or chowns this directory and aborts (`2`) on wrong mode `0700`, wrong owner/group, symlink components, unsafe location, or any existing backup artifact not `0600 root:root`.

### 3. Read-only preflight (sanitized absolute interpreter; hash gate enforced)

```bash
printf '%s  %s\n' "$PIN" "$REVIEWED_SCRIPT" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_SCRIPT" preflight \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api \
  --expected-ai-owner moto-dev-center-ai-usage \
  --timeout-secs 60 \
  --json-report "/var/backups/moto-dev-center/dr-preflight-${LABEL}.json"
```

### 4. Owner-UID online backup into private staging, then root validation and preservation

```bash
printf '%s  %s\n' "$PIN" "$REVIEWED_SCRIPT" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_SCRIPT" verify \
  --label "$LABEL" \
  --expected-task-schema 1 --expected-ai-schema 1 \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api \
  --expected-ai-owner moto-dev-center-ai-usage \
  --stage-tmp-root /tmp \
  --timeout-secs 60 \
  --json-report "/var/backups/moto-dev-center/dr-evidence-${LABEL}.json"
```

**How this protects live state:**
- Root coordinates only: `coordinator_uid=0`, reviewed root-owned `0500` script, absolute `/usr/bin/python3 -I`, `env -i` sanitized environment, no `PYTHON*` overrides, non-symlinked ancestors.
- For each database, root reads only metadata (stat/header), creates a private root-owned `moto-dr-stage.*` directory, creates an owner-owned `0700` subdir for that DB's existing UID/GID, and forks a worker that drops to `setgroups([])`, `setgid(db_gid)`, `setuid(db_uid)` before opening the live DB with `mode=ro&query_only=ON`. Root never opens a live production DB/WAL/SHM, so root-owned production sidecars cannot be created.
- The worker writes a private staged snapshot in its owner-only directory; root validates SHA-256, `integrity_check`, `foreign_key_check`, `user_version`, sanitized metadata, and an isolated restore of that completed snapshot, then preserves a verified `0600 root:root` copy in `/var/backups/moto-dev-center` with no-overwrite semantics. Previous successful backups are never overwritten or deleted.
- Confirm in sanitized evidence: `coordinator_uid=0`, `backup_worker_uid` equals each database owner UID (`moto-dev-center-api` and `moto-dev-center-ai-usage`), `backup_worker_ran_as_db_owner=true`, `source_identity_preserved=true`, `concurrent_live_activity` recorded truthfully.

### 5. Post-verification preservation checks (read-only)

```bash
readlink -f /opt/moto-dev-center/current
"$REPO/deploy/scripts/deploy-production.sh" status
sudo "$REPO/deploy/scripts/deploy-production.sh" verify
for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
sudo stat -c '%n mode=%a owner=%U:%G' \
  /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-tasks/tasks.sqlite3-wal \
  /var/lib/moto-dev-center-tasks/tasks.sqlite3-shm \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3-wal \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3-shm
sqlite3 -readonly /var/lib/moto-dev-center-tasks/tasks.sqlite3 'PRAGMA user_version;'
sqlite3 -readonly /var/lib/moto-dev-center-ai-usage/usage.sqlite3 'PRAGMA user_version;'
tailscale serve status
```
Sidecars must retain their original service-owner UID/GID (never root-owned); staging roots (`/tmp`) must have no remaining `moto-dr-stage.*` or `moto-dr-restore.*` directories.

## Final native fixture-only acceptance test (reviewed coordinator/worker)

Prepared for operator execution on native Arch Linux **before** any Phase C production backup. Uses only temporary SQLite databases under `/tmp`, an explicit existing non-root account (`nobody` by default, or another existing non-root login), Python 3 stdlib, and the hash-pinned reviewed verifier in the **new versioned reviewed-copy directory** `/usr/local/lib/moto-dev-center/dr-review-jobs-v1` (never overwriting earlier reviewed copies such as `/usr/local/lib/moto-dev-center/dr-review`, `dr-review-v2`, or `dr-review-v8`).

**Resolved native failure (`owner backup worker failed (exit 2)`):** root-owned `0700` ancestors blocked traverse after `setuid()`/`setgid()` (`EACCES`, errno 13) both to the fixture source DB and to the staged snapshot destination. The verifier now creates its root-owned `moto-dr-stage.*` parent with traverse-only `0711` while each per-DB owner snapshot dir remains private `0700 owner:owner`; the harness makes its fixture root traversable by the fixture owner and its root-owned staging parent `0711`. Worker failures now emit sanitized `WORKER_DIAGNOSTIC: uid=... gid=... stage=... errno=... detail=...` lines naming the failing operation and errno (basenames only, no paths or contents). Production directory permissions are unchanged and root still never reads live databases. **No new accounts or packages, no production database or credentials, no services stopped, no live restore, no deploy.** Fixture success does **not** by itself prove production native UID isolation; it verifies the reviewed coordinator/worker code paths on the actual host.

Pinned hashes:
- `scripts/dr-backup-verify.py`: `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`
- `scripts/dr-backup-native-acceptance.py`: `2b34804efcacbca625b10ac242ff67f6817943719fb6921e3e37e00af7945677`

Exact operator commands (conditional root-only reviewed-copy provisioning; existing copies verified only, never overwritten; hash gate before any script execution):

```bash
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
PY=/usr/bin/python3
VERIFIER_NAME=dr-backup-verify.py
ACCEPTANCE_NAME=dr-backup-native-acceptance.py
VERIFIER_DEST="$REVIEWED_DIR/$VERIFIER_NAME"
ACCEPTANCE_DEST="$REVIEWED_DIR/$ACCEPTANCE_NAME"
VERIFIER_SRC="$REPO/scripts/$VERIFIER_NAME"
ACCEPTANCE_SRC="$REPO/scripts/$ACCEPTANCE_NAME"
VERIFIER_PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
ACCEPTANCE_PIN="2b34804efcacbca625b10ac242ff67f6817943719fb6921e3e37e00af7945677"
OWNER_USER=nobody   # existing non-root Arch account; may be set to an existing non-root operator account (e.g. moto)

printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_SRC" | sha256sum -c - && \
printf '%s  %s\n' "$ACCEPTANCE_PIN" "$ACCEPTANCE_SRC" | sha256sum -c - && \
sudo test -x "$PY" && \
sudo "$PY" --version && \
sudo env REPO="$REPO" REVIEWED_DIR="$REVIEWED_DIR" \
  VERIFIER_NAME="$VERIFIER_NAME" ACCEPTANCE_NAME="$ACCEPTANCE_NAME" \
  VERIFIER_DEST="$VERIFIER_DEST" ACCEPTANCE_DEST="$ACCEPTANCE_DEST" \
  VERIFIER_PIN="$VERIFIER_PIN" ACCEPTANCE_PIN="$ACCEPTANCE_PIN" \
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
    for spec in "$VERIFIER_NAME:$VERIFIER_PIN:$VERIFIER_DEST:$REPO/scripts/$VERIFIER_NAME" \
                "$ACCEPTANCE_NAME:$ACCEPTANCE_PIN:$ACCEPTANCE_DEST:$REPO/scripts/$ACCEPTANCE_NAME"; do
      name="${spec%%:*}"; rest="${spec#*:}"
      pin="${rest%%:*}"; rest="${rest#*:}"
      dest="${rest%%:*}"; src="${rest#*:}"
      if [ -e "$dest" ] || [ -L "$dest" ]; then
        [ -f "$dest" ] && [ ! -L "$dest" ] || { echo "STOP: existing copy is not a regular file: $dest"; exit 2; }
        [ "$(stat -c %a "$dest")" = "500" ] && [ "$(stat -c %U:%G "$dest")" = "root:root" ] \
          || { echo "STOP: existing copy mode/owner mismatch; not changed: $dest"; exit 2; }
      else
        install -m 0500 -o root -g root "$src" "$dest"
      fi
      printf "%s  %s\n" "$pin" "$dest" | sha256sum -c -
      stat -c "%n mode=%a owner=%U:%G" "$dest"
    done
  ' && \
printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_DEST" | sudo sha256sum -c - && \
printf '%s  %s\n' "$ACCEPTANCE_PIN" "$ACCEPTANCE_DEST" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$ACCEPTANCE_DEST" \
  --reviewed-verifier "$VERIFIER_DEST" \
  --pin "$VERIFIER_PIN" \
  --python-bin "$PY" \
  --owner-user "$OWNER_USER" \
  --tmp-root /tmp \
  --timeout-secs 60
```

**Expected results:**
- Both reviewed copies: `0700 root:root` directory, `0500 root:root` files, `sha256sum -c` OK; no symlink ancestors.
- Acceptance harness prints `"result": "NATIVE_FIXTURE_ACCEPTANCE_PASSED"` and exits `0` with sanitized JSON:
  - `coordinator_uid: 0`, `fixture_owner_uid`/`fixture_owner_gid` equal `id -u/-g "$OWNER_USER"`, `worker_uids` equal that non-root UID for both `tasks` and `ai-usage` (actual privilege drop via `setgroups([])`/`setgid`/`setuid`).
  - `source_sidecars_root_owned: false`; fixture DB, `-wal`, and `-shm` keep original non-root UID/GID, `0600`, unchanged inode.
  - Worker accessed its private `0700` owner-owned snapshot dir beneath the root-owned `moto-dr-stage.*` dir; no-follow `0600 root:root` protected backup copies match reported SHA-256 and pass `integrity_check=ok`, `foreign_key_check=empty`, `user_version=1`, expected synthetic row counts.
  - Isolated restore of the final protected backup copies passed checksum and metadata verification; `moto-dr-stage.*` and `moto-dr-restore.*` directories cleaned.
  - `bounded_timeout_exit: 4` with prior successful backups byte-identical and no leftover staging dirs; symlink-in-backup-dir negative check failed closed with exit `2`.
  - `cleanup_verified: true`; only `/tmp/moto-dr-native-acceptance.*` fixture root removed; no `/var/lib/moto-dev-center-*`, `/var/backups/moto-dev-center`, credentials, or services touched.
- On any failure the harness prints `NATIVE_FIXTURE_ACCEPTANCE_FAILED: <reason>` (no sensitive data) plus any sanitized `WORKER_DIAGNOSTIC` operation/errno line, removes only its fixture root, and exits `2`; do not proceed to production backup drills until resolved.

## Safety guarantees and snapshot semantics

- **Read-only sources:** `mode=ro&query_only=ON`; WAL-mode sources require pre-existing regular `-wal`/`-shm` files before opening. Fixed source ownership/mode/inode and sidecar set are enforced (abort `5`), while normal concurrent commits changing live DB/`-wal` size or mtime are recorded as `concurrent_live_activity` rather than misreported as corruption or as a stationary live database. Each point-in-time snapshot is validated against its isolated temporary-directory restore.
- **Bounded checks:** `--timeout-secs` (default 60, max 600) enforced by monotonic deadline, SQLite progress handler, and bounded parent wait with worker kill on timeout; SHA-256, `integrity_check`, `foreign_key_check`, `user_version`, bounded sanitized metadata (table names/row counts only); no contents, credentials, tokens, or tracebacks printed; `--json-report` writes owner-only `0600` sanitized evidence.
- **Cleanup and preservation:** guarded cleanup removes only the tool's own `moto-dr-stage.*` and `moto-dr-restore.*` directories; incomplete current-run snapshots are removed, while all previous successful backups and `0600` evidence files are retained.

## Explicit stop conditions

| Code / trigger | Required operator action |
| --- | --- |
| `2` (hash mismatch, root-only metadata failure, symlink ancestor, wrong reviewed-copy/backup-dir mode or owner, existing artifact not `0600`, `PYTHON*` env leak, missing WAL `-shm`, invalid label/timeout, existing backup file, interrupted) | **Stop before execution.** Do not chmod/chown, overwrite, or delete existing artifacts; do not retry with relaxed flags. |
| `3` (SHA-256, `integrity_check`, `foreign_key_check`, schema version, isolated-restore mismatch, or online backup failure) | **Stop.** Incomplete current-run snapshot is removed; previous backups preserved. Do not restore live state or mark tasks complete. |
| `4` (bounded deadline exceeded, including owner worker kill) | **Stop.** Record timeout and untested boundary; review host I/O and database size before rescheduling within a new approved window. |
| `5` (source ownership/mode/inode or sidecar set changed) | **Stop.** Do not assume snapshot consistency; do not delete or checkpoint live WAL/SHM sidecars. |
| `130` (interrupted) | **Stop.** Confirm staging/restore temp dirs are empty and previous backups intact; re-run only under a new approval/window. |
| Worker UID not equal to DB owner UID, root-owned production sidecar, or any unexpected service/release/bridge/home/Pi/credential/task/AI state change | **Stop** and follow documented rollback-of-drill/manual recovery; record sanitized failure. |

## Evidence and additional recovery dependencies

Sanitized evidence record: approval/window reference, release `0.1.0-cb0be56`, UTC timestamps, reviewed script hash, exact commands/exit codes, coordinator UID and worker UIDs, source modes/owners/sidecars, `concurrent_live_activity`, backup filenames/SHA-256/checks/metadata, isolated-restore confirmation, preservation check results, and all untested/failed boundaries. Never record env values, credentials, provider data, task titles, token counts, raw Pi content, or transcripts.

Evidence classes remain distinct: **historical** (RC1 isolated task restore, older releases), **fixture** (15 `unittest` cases on temporary databases; mocked privilege-drop paths do **not** prove native UID isolation), **current native** (operator-confirmed Phase B recaptures and any later approved Phase C drill). Passing fixture or isolated-restore evidence does **not** mark live recovery drills complete.

Database backups protect only `tasks.sqlite3` and `usage.sqlite3` bytes. Preserve separately: `/etc/moto-dev-center/*.env`, collector integration drop-in, five systemd unit files and accounts/groups; `/opt/moto-dev-center/current` and all 17 retained releases with manifests/`SHA256SUMS`/binaries/static SPA; `/etc/moto-dev-center/credentials/opencode-api-key`, isolated Codex auth, `/var/lib/moto-dev-center-ai-usage-local`, `/var/lib/moto-dev-center-ai-usage` (`0700`); `/run/moto-dev-center*` bridges; `/home/moto/projects`, opt-in Pi status dir, `/srv/pi`, Pi sessions, DevContainer, Tailscale Serve tailnet-only policy, and unrelated services.

# Native uninstall and state-preservation drill runbook (tasks 4.1–4.3)

**Scope:** Phase C tasks `4.1-4.3` for `verify-disaster-recovery` on native Arch Linux (`0.1.0-cb0be56`). **Not executed** in preparing this runbook; every command below is for a **separately approved maintenance window only**. This runbook never automates uninstall, purge, account removal, deployment, or reboot.

- **Reviewed default uninstall scope (`deploy/scripts/deploy-production.sh do_uninstall`):** stops/disables and removes only five deployment-owned unit files under `/etc/systemd/system/` (`moto-dev-center-api.service`, `moto-dev-center-collector.service`, `moto-dev-center-workspace-publisher.service`, `moto-dev-center-docker-publisher.service`, `moto-dev-center-ai-usage-publisher.service`), `rmdir` (only if empty) `/run/moto-dev-center-workspace`, `/run/moto-dev-center-docker`, `/run/moto-dev-center-ai-usage`, and runs `systemctl daemon-reload`. It does **not** remove `/run/moto-dev-center`, `/etc/moto-dev-center/*.env`, `/etc/moto-dev-center/credentials`, service accounts/groups, `/opt/moto-dev-center` releases or `current`, any database or backup, repositories, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, Tailscale policy, Docker daemon configuration, or unrelated services.
- **Optional destructive flags are out of scope:** `--purge-release-root` (removes `/opt/moto-dev-center/releases` and `current`) and `--remove-accounts` (`userdel`/`groupdel`) are **not** selected or documented for execution here. Task `4.3` is **deferred/unverified** unless separately approved, executed, and evidenced; preservation is never claimed for paths intentionally removed by such flags.
- **Fixture proof (not native evidence):** `tests/deployment.test.ts` test `default uninstall and retained release reinstall with all five services active` proves with all five services initially enabled/active: non-mutating `uninstall --dry-run`; exact default uninstall removing only the five expected units while preserving an unrelated unit, env files, credentials, local input marker, synthetic task/AI SQLite databases, backups, retained releases/`current`, and no `userdel`/`groupdel`; failing reinstall (`FAKE_SYSTEMD_ANALYZE_FAIL=1`) rolling back to **post-uninstall** state (not the original running state); clean retained-release reinstall preserving state; and separately approved Docker re-activation restoring all five active services. Fixtures use fake `systemctl`/root helpers and do not establish native execution.
- **Identity consistency:** every production deployment command uses `MOTO_HUMAN_USER=moto` explicitly (via `deploy_prod` below) so `PUBLISHER_USER` and human-owner checks are independent of `SUDO_USER`/root shell context. Every command block uses `set -euo pipefail` and fails closed on errors; run the blocks in one shell session so the shared variables and helper functions persist.

## Pinned hashes, approval, and variables (operator approval first)

Record separate explicit operator approval naming this specific uninstall/state-preservation drill, host, release `0.1.0-cb0be56`, window, responsible operator, affected five services, preservation list, exact reinstall and optional re-activation commands, abort criteria, and confirmation that `--purge-release-root` and `--remove-accounts` are **not** selected. Earlier approvals (rollback, live task restore, fixture acceptance) do **not** authorize this drill.

Use the reviewed `dr-review-jobs-v1` verifier for the pre-drill backup gate (earlier reviewed copies preserved):

- `scripts/dr-backup-verify.py`: `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`
- `scripts/dr-live-task-restore.py`: `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9` (not invoked by uninstall)
- `scripts/dr-live-task-restore-acceptance.py`: `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab` (not invoked by uninstall)

```bash
set -euo pipefail
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
PY=/usr/bin/python3
VERIFIER_NAME=dr-backup-verify.py
VERIFIER_DEST="$REVIEWED_DIR/$VERIFIER_NAME"
VERIFIER_PIN=2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045
RELEASE=0.1.0-cb0be56
HUMAN_USER=moto
LABEL="$(date -u +%Y%m%dT%H%M%SZ)"
BACKUP_DIR=/var/backups/moto-dev-center
# Operator-owned 0600 comparison files (remove only these after the drill).
BASELINE_UNITS="$(mktemp /tmp/moto-dr-uninstall-units.XXXXXX)"
CURRENT_UNITS="$(mktemp /tmp/moto-dr-uninstall-current.XXXXXX)"
REMOVED_UNITS="$(mktemp /tmp/moto-dr-uninstall-removed.XXXXXX)"
ADDED_UNITS="$(mktemp /tmp/moto-dr-uninstall-added.XXXXXX)"
EXPECTED_REMOVED="$(mktemp /tmp/moto-dr-uninstall-expected.XXXXXX)"
deploy_prod() { sudo env MOTO_HUMAN_USER=moto "$REPO/deploy/scripts/deploy-production.sh" "$@"; }
FIVE_UNITS=(
  moto-dev-center-api.service moto-dev-center-collector.service
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service
  moto-dev-center-ai-usage-publisher.service
)
# Expected ENOENT is informational under set -euo pipefail; permission/other errors fail closed.
stat_checked() {
  local p="$1" out rc is_enoent=0
  if out="$(sudo stat -c '%n mode=%a owner=%U:%G inode=%i type=%F' -- "$p" 2>&1)"; then
    printf '%s\n' "$out"
    return 0
  else
    rc=$?
  fi
  case "$out" in
    *'No such file or directory'*) is_enoent=1 ;;
  esac
  if [ "$rc" -eq 1 ] && [ "$is_enoent" -eq 1 ]; then
    printf '%s ABSENT\n' "$p"
    return 0
  fi
  printf 'STAT_ERROR: %s rc=%s: %s\n' "$p" "$rc" "$out" >&2
  return "$rc"
}
# Read exact systemd state without appending "unknown"; removed units and inactive services are expected post-uninstall.
systemctl_state() {
  local unit="$1" prop="$2" out rc
  if out="$(systemctl "$prop" "$unit" 2>&1)"; then
    printf '%s\n' "$out"
    return 0
  else
    rc=$?
  fi
  case "$out" in
    not-found|'No such file or directory')
      if [ "$prop" = is-enabled ]; then printf 'not-found\n'; return 0; fi ;;
    inactive)
      if [ "$prop" = is-active ]; then printf 'inactive\n'; return 0; fi ;;
  esac
  printf 'SYSTEMCTL_ERROR: %s %s rc=%s: %s\n' "$prop" "$unit" "$rc" "$out" >&2
  return "$rc"
}
assert_service_active() {
  local unit="$1" enabled active
  enabled="$(systemctl_state "$unit" is-enabled)"
  active="$(systemctl_state "$unit" is-active)"
  [ "$enabled" = enabled ] && [ "$active" = active ] || {
    printf 'SERVICE_NOT_ACTIVE: %s enabled=%s active=%s\n' "$unit" "$enabled" "$active" >&2; return 2;
  }
}
assert_service_removed() {
  local unit="$1" enabled active
  enabled="$(systemctl_state "$unit" is-enabled)"
  active="$(systemctl_state "$unit" is-active)"
  [ "$enabled" = not-found ] && [ "$active" = inactive ] || {
    printf 'POST_UNINSTALL_UNEXPECTED: %s enabled=%s active=%s\n' "$unit" "$enabled" "$active" >&2; return 2;
  }
}
# Owner-UID read-only logical digest (prints only digest and metadata, never row contents).
owner_logical_digest() {
  local db_path="$1" owner="$2"
  sudo -u "$owner" "$PY" -I -c '
import hashlib, sqlite3, sys
p = sys.argv[1]
c = sqlite3.connect("file:" + p + "?mode=ro", uri=True)
h = hashlib.sha256(); total_rows = 0
for (name,) in c.execute("SELECT name FROM sqlite_master WHERE type=\"table\" AND name NOT LIKE \"sqlite_%\" ORDER BY name"):
    q = "\"" + name.replace("\"", "\"\"") + "\""
    cols = ", ".join("\"" + r[1].replace("\"", "\"\"") + "\"" for r in c.execute("PRAGMA table_info(" + q + ")"))
    h.update(name.encode() + b"\0")
    for row in c.execute("SELECT * FROM " + q + " ORDER BY " + cols):
        total_rows += 1
        for v in row:
            h.update(b"N" if v is None else repr(v).encode()); h.update(b"\x1f")
        h.update(b"\x1e")
print("logical_digest=" + h.hexdigest(), "integrity=" + c.execute("PRAGMA integrity_check").fetchone()[0],
      "foreign_key_check=" + str(len(c.execute("PRAGMA foreign_key_check").fetchall())),
      "user_version=" + str(c.execute("PRAGMA user_version").fetchone()[0]),
      "row_count=" + str(total_rows))
c.close()' "$db_path"
}
```

Verify source and reviewed-copy pins before any root command:
```bash
set -euo pipefail
printf '%s  %s\n' "$VERIFIER_PIN" "$REPO/scripts/$VERIFIER_NAME" | sha256sum -c -
printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_DEST" | sudo sha256sum -c -
```

## Stage 0 — Fresh read-only baseline and pre-drill backup verification

Recapture all evidence in this approved window; the 2026-12-26 backup/rollback and 2026-12-27 live restore evidence (`tasks` inode `4757239`, AI usage inode `2951776`, both schemas `1`, task count `1`) is **historical** until rechecked. Capture metadata and owner-UID read-only SQLite facts only; never print env values, credentials, provider data, task contents, raw Pi content, or transcripts. Save the baseline unit inventory and logical digests for exact post-drill comparison.

```bash
set -euo pipefail
CURRENT_NAME="$(basename "$(readlink -f /opt/moto-dev-center/current)")"
printf 'current_release=%s expected=%s\n' "$CURRENT_NAME" "$RELEASE"
[ "$CURRENT_NAME" = "$RELEASE" ] || { echo "STOP: unexpected current release"; exit 2; }
deploy_prod status
deploy_prod validate --release "$CURRENT_NAME"
deploy_prod verify
(cd /opt/moto-dev-center/current && sudo sha256sum -c SHA256SUMS)
# Pre-drill gate: assert ALL FIVE services are enabled/active before any mutation.
for unit in "${FIVE_UNITS[@]}"; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl_state "$unit" is-enabled)" "$(systemctl_state "$unit" is-active)"
  assert_service_active "$unit"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
# Exact systemd unit inventory (baseline for proving ONLY five units are removed).
sudo find /etc/systemd/system -maxdepth 1 -type f -printf '%f\n' | sort > "$BASELINE_UNITS"
# Metadata-only preservation ledger (uses sudo stat; permission errors fail closed, never ABSENT).
for p in /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/lib/moto-dev-center-ai-usage-local /var/backups/moto-dev-center \
  /etc/moto-dev-center /etc/moto-dev-center/api.env /etc/moto-dev-center/collector.env \
  /etc/moto-dev-center/publisher.env /etc/moto-dev-center/docker-publisher.env \
  /etc/moto-dev-center/ai-usage-publisher.env /etc/moto-dev-center/credentials \
  /opt/moto-dev-center /opt/moto-dev-center/current /opt/moto-dev-center/releases \
  /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /run/moto-dev-center-workspace /run/moto-dev-center-docker /run/moto-dev-center-ai-usage \
  /home/moto/projects /srv/pi; do
  stat_checked "$p"
done
for sfx in "" -wal -shm -journal; do
  stat_checked "/var/lib/moto-dev-center-tasks/tasks.sqlite3${sfx}"
done
for acct in moto-dev-center-api moto-dev-center-collector moto-dev-center-docker-publisher moto-dev-center-ai-usage-publisher; do
  getent passwd "$acct"
done
for grp in moto-dev-center-collector moto-dev-center-agent-status moto-dev-center-workspace \
  moto-dev-center-docker moto-dev-center-docker-publisher moto-dev-center-ai-usage \
  moto-dev-center-ai-usage-local moto-dev-center-ai-usage-creds; do
  getent group "$grp"
done
# Owner-UID read-only logical preservation (no root database open, no row contents).
owner_logical_digest /var/lib/moto-dev-center-tasks/tasks.sqlite3 moto-dev-center-api
owner_logical_digest /var/lib/moto-dev-center-ai-usage/usage.sqlite3 moto-dev-center-ai-usage
# Retained release inventory and effective AI usage/Docker opt-in flags (boolean/path metadata only; never env secrets).
sudo find /opt/moto-dev-center/releases -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort
grep -E '^MOTO_AI_USAGE_(OPENCODE|CODEX|LOCAL)_ENABLED=' /etc/moto-dev-center/ai-usage-publisher.env || true
grep -E '^MOTO_DOCKER_(METADATA_DIR|ENABLED)=' /etc/moto-dev-center/collector.env || true
```

Fresh pre-drill backup (mandatory before uninstall), using the reviewed `dr-review-jobs-v1` verifier:

```bash
set -euo pipefail
printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_DEST" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$VERIFIER_DEST" verify \
  --label "$LABEL" \
  --expected-task-schema 1 --expected-ai-schema 1 \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api --expected-ai-owner moto-dev-center-ai-usage \
  --stage-tmp-root /tmp --timeout-secs 60 \
  --json-report "$BACKUP_DIR/dr-evidence-${LABEL}.json"
sudo sha256sum "$BACKUP_DIR/tasks-${LABEL}.sqlite3" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"
```

**Stage 0 stop:** any baseline deviation, verifier exit `2`/`3`/`4`/`5`, missing/incompatible backup, permission/stat error, or unsafe release/env metadata → stop; do not uninstall.

## Stage 1 — Non-mutating preview, exact uninstall, and exact-artifact check (task 4.1)

```bash
set -euo pipefail
# Non-mutating preview: confirm no destructive optional flags and no path/service changes.
deploy_prod uninstall --dry-run
sudo find /etc/systemd/system -maxdepth 1 -type f -printf '%f\n' | sort | diff -u "$BASELINE_UNITS" -

# Exact approved uninstall (no --purge-release-root, no --remove-accounts).
deploy_prod uninstall
```

Expected exact removed artifacts — **only** these five unit files:
`moto-dev-center-api.service`, `moto-dev-center-collector.service`, `moto-dev-center-workspace-publisher.service`, `moto-dev-center-docker-publisher.service`, `moto-dev-center-ai-usage-publisher.service` — plus empty `rmdir` of `/run/moto-dev-center-workspace`, `/run/moto-dev-center-docker`, `/run/moto-dev-center-ai-usage`, and `systemctl daemon-reload`. Verify exact unit diff:

```bash
set -euo pipefail
sudo find /etc/systemd/system -maxdepth 1 -type f -printf '%f\n' | sort > "$CURRENT_UNITS"
diff -u "$BASELINE_UNITS" "$CURRENT_UNITS" || true
# Fail closed if ANY difference outside the five expected removals exists.
comm -23 "$BASELINE_UNITS" "$CURRENT_UNITS" | sort > "$REMOVED_UNITS"
comm -13 "$BASELINE_UNITS" "$CURRENT_UNITS" | sort > "$ADDED_UNITS"
printf '%s\n' \
  moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service | sort > "$EXPECTED_REMOVED"
diff -u "$EXPECTED_REMOVED" "$REMOVED_UNITS"
[ ! -s "$ADDED_UNITS" ] || { echo "STOP: unexpected units added"; exit 2; }
# Removed units report not-found (or ENOENT) for is-enabled and inactive for is-active.
for unit in "${FIVE_UNITS[@]}"; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl_state "$unit" is-enabled)" "$(systemctl_state "$unit" is-active)"
  assert_service_removed "$unit"
done
```

**Stage 1 abort:** any extra unit removed/added, unexpected service state, or preserved-dependency deviation → stop, record the deviation, and follow the Stage 3 recovery/install procedure or `docs/production-deployment.md` manual recovery.

## Stage 2 — State-preservation verification (task 4.2)

Compare every path, mode, owner, group, account, release, and database fact against the Stage 0 ledger, distinguishing **persistent state preservation** from legitimate runtime effects:
- **Tasks database (persistent preservation):** main file `/var/lib/moto-dev-center-tasks/tasks.sqlite3` must keep its inode, `0600` mode, `moto-dev-center-api` ownership, and owner-UID logical digest + `integrity_check=ok`, empty `foreign_key_check`, `user_version=1`, and unchanged task row count. `-wal`/`-shm` inodes and sizes may legitimately change on graceful shutdown/reopen; require only that any present sidecar is a regular owner-only `0600` file and no stale `-journal` from a replaced DB remains.
- **AI Usage database (legitimate publisher writes):** `moto-dev-center-ai-usage-publisher.service` may legitimately append usage events during the window, so do **not** require unchanged inode, byte checksum, or exact row count for `/var/lib/moto-dev-center-ai-usage/usage.sqlite3`. Require `0600` `moto-dev-center-ai-usage` ownership, `integrity_check=ok`, empty `foreign_key_check`, `user_version=1`, and `row_count >=` the Stage 0 baseline (no data loss). No AI usage database replacement is performed.
- **Runtime sockets and bridges (legitimate recreation):** `/run/moto-dev-center/collector.sock` and `/run/moto-dev-center-{workspace,docker,ai-usage}` are removed/recreated by uninstall and collector restart with new inodes; verify directory mode `0750`, socket mode `0660`, and expected owner/group rather than unchanged inodes.

```bash
set -euo pipefail
readlink -f /opt/moto-dev-center/current   # unchanged: $RELEASE
sudo find /opt/moto-dev-center/releases -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort
for p in /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/lib/moto-dev-center-ai-usage-local /var/backups/moto-dev-center \
  /etc/moto-dev-center /etc/moto-dev-center/api.env /etc/moto-dev-center/collector.env \
  /etc/moto-dev-center/publisher.env /etc/moto-dev-center/docker-publisher.env \
  /etc/moto-dev-center/ai-usage-publisher.env /etc/moto-dev-center/credentials \
  /opt/moto-dev-center /opt/moto-dev-center/current /opt/moto-dev-center/releases \
  /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /home/moto/projects /srv/pi; do
  stat_checked "$p"
done
for sfx in "" -wal -shm -journal; do
  stat_checked "/var/lib/moto-dev-center-tasks/tasks.sqlite3${sfx}"
done
for acct in moto-dev-center-api moto-dev-center-collector moto-dev-center-docker-publisher moto-dev-center-ai-usage-publisher; do
  getent passwd "$acct"
done
for grp in moto-dev-center-collector moto-dev-center-agent-status moto-dev-center-workspace \
  moto-dev-center-docker moto-dev-center-docker-publisher moto-dev-center-ai-usage \
  moto-dev-center-ai-usage-local moto-dev-center-ai-usage-creds; do
  getent group "$grp"
done
sudo sha256sum "$BACKUP_DIR/tasks-${LABEL}.sqlite3" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"
owner_logical_digest /var/lib/moto-dev-center-tasks/tasks.sqlite3 moto-dev-center-api
owner_logical_digest /var/lib/moto-dev-center-ai-usage/usage.sqlite3 moto-dev-center-ai-usage
```

Expected preservation: Tasks main DB inode/mode/owner and logical digest/integrity/schema/count unchanged from Stage 0; AI Usage DB ownership/mode/integrity/schema intact with row count not decreased (legitimate publisher writes allowed); `/etc/moto-dev-center/*.env`, `/etc/moto-dev-center/credentials`, service accounts/groups, `/opt/moto-dev-center/current` and all retained releases, `/var/backups/moto-dev-center`, `/var/lib/moto-dev-center-ai-usage-local`, `/home` permissions/ACLs, `/srv/pi`, Pi sessions/DevContainers, Tailscale policy, Docker daemon config, and unrelated services unchanged; **only** the five deployment units (and empty runtime bridge dirs) removed; runtime socket/bridge modes and ownership valid after recreation. Confirm unrelated services remain enabled/active from the Stage 0 ledger.

## Stage 3 — Exact reinstall, transaction-rollback behavior, and recovery (required to close 4.1–4.2)

**Install transaction rollback captures post-uninstall state, not original running state.** `do_install` calls `begin_install_tx` *after* uninstall, so captured unit/service/symlink state is: five unit files absent, five services disabled/inactive, `current` symlink and retained releases/env/accounts/credentials/databases preserved. On failed reinstall, `rollback_failed_install` restores exactly that post-uninstall state (units absent, services disabled/inactive, `current` symlink restored to the retained release) — **not** the original enabled/active five-service state. This is proven by the fixture test cited above. Recovery is a clean re-run of `install` after correcting the failure cause; never manually recreate units or delete state.

```bash
set -euo pipefail
# Exact reinstall of the retained release using preserved env/accounts/releases/state.
deploy_prod install --release "$RELEASE"
```

Post-reinstall verification (compare against Stage 0 ledger):
```bash
set -euo pipefail
readlink -f /opt/moto-dev-center/current   # $RELEASE
sudo find /etc/systemd/system -maxdepth 1 -type f -printf '%f\n' | sort | diff -u "$BASELINE_UNITS" -
deploy_prod status
deploy_prod validate --release "$RELEASE"
deploy_prod verify
for unit in "${FIVE_UNITS[@]}"; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl_state "$unit" is-enabled)" "$(systemctl_state "$unit" is-active)"
done
assert_service_active moto-dev-center-api.service
assert_service_active moto-dev-center-collector.service
assert_service_active moto-dev-center-workspace-publisher.service
if grep -Eq '^MOTO_AI_USAGE_(OPENCODE|CODEX|LOCAL)_ENABLED=true' /etc/moto-dev-center/ai-usage-publisher.env; then
  assert_service_active moto-dev-center-ai-usage-publisher.service
fi
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
owner_logical_digest /var/lib/moto-dev-center-tasks/tasks.sqlite3 moto-dev-center-api
owner_logical_digest /var/lib/moto-dev-center-ai-usage/usage.sqlite3 moto-dev-center-ai-usage
sudo sha256sum "$BACKUP_DIR/tasks-${LABEL}.sqlite3" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"
```

### Restoring all five services with separately approved activation

`install --release` installs all five unit files and enables/starts the three core units; it enables `moto-dev-center-ai-usage-publisher.service` only when `ai_usage_env_enabled` is true in the preserved `ai-usage-publisher.env`. **It never auto-activates Docker monitoring**, even if `collector.env` retained Docker bridge keys. To return all five services to their original active state while preserving security boundaries:

1. **AI Usage publisher (if originally active):** verify `MOTO_AI_USAGE_OPENCODE_ENABLED`/`MOTO_AI_USAGE_CODEX_ENABLED`/`MOTO_AI_USAGE_LOCAL_ENABLED` in `ai-usage-publisher.env` match the Stage 0 ledger and that `moto-dev-center-ai-usage-publisher.service` is enabled/active. If provider opt-in must be re-applied under separate approval, use the documented `deploy_prod configure` flags with their unchanged prerequisites: `--enable-ai-usage-opencode` (restricted `Usage: Read` credential `/etc/moto-dev-center/credentials/opencode-api-key` via `LoadCredential`, never printed), `--enable-ai-usage-chatgpt` (isolated Codex auth and codex binary), or `--enable-ai-usage-local` (manually provisioned `0750` group input dir `/var/lib/moto-dev-center-ai-usage-local`). Do **not** enable AI usage if it was disabled before uninstall.
2. **Docker publisher (only if explicitly active before uninstall, with separate approval for root-equivalent Docker socket risk):**
   ```bash
   set -euo pipefail
   deploy_prod configure --enable-docker-monitoring --accept-docker-socket-risk
   ```
   This requires the retained release's `bin/moto-docker-publisher`, root-owned env files, distinct non-root `moto-dev-center-docker-publisher` account (not root/human/API/collector/workspace publisher), `moto-dev-center-docker` bridge group, `0750` bridge dir, collector supplementary group `moto-dev-center-docker`, fixed `/var/run/docker.sock` with no override, `MOTO_DOCKER_ENABLED=false` in collector env, re-rendered units, `systemctl enable --now moto-dev-center-docker-publisher.service`, and collector restart. API and collector never receive Docker socket or `docker` group access.
3. **Post-reactivation checks:** assert **all five services enabled/active** and verify health/isolation/preservation:
   ```bash
   set -euo pipefail
   for unit in "${FIVE_UNITS[@]}"; do assert_service_active "$unit"; done
   deploy_prod status
   deploy_prod validate --release "$RELEASE"
   deploy_prod verify
   curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
   tailscale serve status
   owner_logical_digest /var/lib/moto-dev-center-tasks/tasks.sqlite3 moto-dev-center-api
   owner_logical_digest /var/lib/moto-dev-center-ai-usage/usage.sqlite3 moto-dev-center-ai-usage
   sudo sha256sum "$BACKUP_DIR/tasks-${LABEL}.sqlite3" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"
   ```
   Run the applicable isolation verifiers (`verify-publisher-isolation.sh`, `verify-docker-publisher-isolation.sh`, `verify-collector-isolation.sh` with the host's actual identities).

**If reinstall fails:** `rollback_failed_install` restores post-uninstall state (services stopped); preserve sanitized failure/transaction output, correct the root cause, and **promptly re-run `deploy_prod install --release "$RELEASE"`** followed by step 1/2 as separately approved so services are active again. Never manually recreate unit files, purge releases, remove accounts, or delete databases.

**Never leave production services stopped because of a harmless assertion failure:** expected ENOENT on optional sidecars, SQLite `-wal`/`-shm` inode recreation after graceful shutdown, legitimate AI Usage publisher writes (`row_count` increase), and runtime socket/bridge inode recreation are **not** preservation failures. If an assertion fails only on such benign drift while Tasks logical digest/integrity, AI Usage integrity, ownership/modes, and installed/active services are healthy, record the benign variance, complete the reinstall/reactivation, and leave `4.1-4.2` unchecked for evidence rather than stopping services or aborting recovery. If a reinstall/transaction failure leaves services stopped, treat service restoration as the priority: re-run `deploy_prod install --release "$RELEASE"` (and approved publisher re-activation) and confirm `deploy_prod verify` plus all five active before investigating evidence diffs; only if reinstall repeatedly fails, follow `docs/production-deployment.md` manual recovery and explicitly record that production services remain stopped with the named manual-recovery owner. Destructive optional flags remain out of scope.

## Stage 4 — Evidence and claiming (tasks 4.1–4.3)

Record sanitized evidence: separate approval, UTC timestamps, fresh post-shutdown baseline, exact unit inventory diff (only five units removed), non-mutating dry-run outcome, preservation ledger diffs (databases/logical digests/config/credentials/accounts/groups/releases/repositories/`/home`/`/srv/pi`/unrelated services), reinstall command and transaction outcome, separately approved AI Usage/Docker re-activation commands and resulting five-service states, post-reinstall health/isolation/negative-probe results, backup checksums, and all failures or untested boundaries; never record env values, credentials, provider data, task contents, raw Pi content, or transcripts. Remove only the operator's `/tmp` comparison files after the drill; retain verified backups and sanitized evidence.

- Mark `4.1` complete only after the approved default uninstall succeeds and exact removed artifacts are recorded.
- Mark `4.2` complete only after every preserved dependency matches the baseline and reinstall/recovery verification passes.
- Leave `4.3` **deferred/unverified** unless separate explicit approval selects `--purge-release-root` or `--remove-accounts` and its exact scope and resulting state are separately evidenced; destructive optional flags remain out of scope here.

# Native host reboot and service recovery drill runbook (tasks 5.1–5.3)

**Scope:** Phase C tasks `5.1-5.3` for `verify-disaster-recovery` on native Arch Linux (`0.1.0-cb0be56`). **Not executed** in preparing this runbook; the reboot command below is for a **separately approved maintenance window only**. No repository automation reboots, repairs, deploys, uses sudo, or mutates production state.

- **Boundaries:** no automatic repair or silent restart beyond the operator's approved manual steps; failures and untested boundaries are recorded honestly; `5.3` remains unchecked unless a failure occurred, was recorded, and followed only approved manual recovery with post-recovery checks passing.
- **Historical context only:** prior reboot evidence for `0.1.0-a4e1c45` (API/collector/health/Serve restored) and `0.1.0-586e48b` (no new reboot test) is historical. This drill must recapture a fresh baseline under `0.1.0-cb0be56` with all five production services active.
- **Identity consistency and fail-closed checks:** every production deployment command uses `MOTO_HUMAN_USER=moto` via `deploy_prod`; every command block uses `set -euo pipefail`. Protected paths use `sudo stat` and `stat_checked` (expected ENOENT informational; permission errors fail closed); protected backup checksums use `sudo sha256sum`.

## Pinned hashes, approval, and variables (operator approval first)

Record separate explicit operator approval naming this specific reboot drill, host, release `0.1.0-cb0be56`, window, responsible operator, affected services, expected recovery criteria, abort/manual-recovery steps, and confirmation that no destructive uninstall or deployment flags are used. Earlier approvals (rollback, live restore, uninstall/reinstall) do **not** authorize a reboot.

Use the reviewed `dr-review-jobs-v1` verifier for the pre-reboot backup gate (earlier reviewed copies remain untouched):

- `scripts/dr-backup-verify.py`: `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`
- `scripts/dr-live-task-restore.py`: `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9` (not invoked by reboot drill)
- `scripts/dr-live-task-restore-acceptance.py`: `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab` (not invoked by reboot drill)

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
FIVE_UNITS=(
  moto-dev-center-api.service moto-dev-center-collector.service
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service
  moto-dev-center-ai-usage-publisher.service
)
deploy_prod() { sudo env MOTO_HUMAN_USER=moto "$REPO/deploy/scripts/deploy-production.sh" "$@"; }
stat_checked() {
  local p="$1" out rc is_enoent=0
  if out="$(sudo stat -c '%n mode=%a owner=%U:%G inode=%i type=%F' -- "$p" 2>&1)"; then
    printf '%s\n' "$out"; return 0
  else
    rc=$?
  fi
  case "$out" in *'No such file or directory'*) is_enoent=1 ;; esac
  if [ "$rc" -eq 1 ] && [ "$is_enoent" -eq 1 ]; then printf '%s ABSENT\n' "$p"; return 0; fi
  printf 'STAT_ERROR: %s rc=%s: %s\n' "$p" "$rc" "$out" >&2
  return "$rc"
}
systemctl_state() {
  local unit="$1" prop="$2" out rc
  if out="$(systemctl "$prop" "$unit" 2>&1)"; then printf '%s\n' "$out"; return 0
  else rc=$?; fi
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
  enabled="$(systemctl_state "$unit" is-enabled)"; active="$(systemctl_state "$unit" is-active)"
  [ "$enabled" = enabled ] && [ "$active" = active ] || {
    printf 'SERVICE_NOT_ACTIVE: %s enabled=%s active=%s\n' "$unit" "$enabled" "$active" >&2; return 2; }
}
```

Verify source and reviewed-copy pins before any root command:
```bash
set -euo pipefail
printf '%s  %s\n' "$VERIFIER_PIN" "$REPO/scripts/$VERIFIER_NAME" | sha256sum -c -
printf '%s  %s\n' "$VERIFIER_PIN" "$VERIFIER_DEST" | sudo sha256sum -c -
```

## Stage 0 — Fresh read-only pre-reboot baseline and verified backup gate

Recapture the complete baseline in this approved window; 2026-12-26/27 evidence is historical until rechecked. Never print env values, credentials, provider data, task contents, raw Pi content, or transcripts; root never opens live databases.

```bash
set -euo pipefail
CURRENT_NAME="$(basename "$(readlink -f /opt/moto-dev-center/current)")"
printf 'current_release=%s expected=%s\n' "$CURRENT_NAME" "$RELEASE"
[ "$CURRENT_NAME" = "$RELEASE" ] || { echo "STOP: unexpected current release"; exit 2; }
deploy_prod status
deploy_prod validate --release "$CURRENT_NAME"
deploy_prod verify
(cd /opt/moto-dev-center/current && sudo sha256sum -c SHA256SUMS)
for unit in "${FIVE_UNITS[@]}"; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl_state "$unit" is-enabled)" "$(systemctl_state "$unit" is-active)"
  assert_service_active "$unit"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
# Metadata-only state/bridge ledger (modes, owners, groups, inodes; no contents).
for p in /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /var/backups/moto-dev-center /etc/moto-dev-center /etc/moto-dev-center/credentials \
  /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /run/moto-dev-center-workspace /run/moto-dev-center-workspace/snapshot.json \
  /run/moto-dev-center-docker /run/moto-dev-center-docker/snapshot.json \
  /run/moto-dev-center-ai-usage /run/moto-dev-center-ai-usage/snapshot.json \
  /home/moto/projects /srv/pi; do
  stat_checked "$p"
done
# Owner-UID read-only SQLite facts (no root database open, no row contents).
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

Fresh pre-reboot verified online backups (mandatory before reboot):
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

**Stage 0 stop:** any release/service/health/Tailscale deviation, verifier exit `2`/`3`/`4`/`5`, or permission/stat error → stop; do not reboot.

## Stage 1 — Operator-owned reboot within the approved window (task 5.1)

Record the exact UTC reboot trigger time, then reboot once:
```bash
set -euo pipefail
date -u +%Y-%m-%dT%H:%M:%SZ
sudo systemctl reboot
```
Wait for the host to return; do not run automated repair scripts or re-issue reboot repeatedly.

## Stage 2 — Post-reboot service, security boundary, and state verification (tasks 5.1–5.2)

Bounded post-reboot recovery check (informational retry loop only — never starts or modifies units):
```bash
set -euo pipefail
for attempt in $(seq 1 15); do
  if curl -fsS --max-time 3 http://127.0.0.1:3000/api/health >/dev/null 2>&1; then
    echo "health_attempt=${attempt}/15"; break
  fi
  [ "$attempt" -lt 15 ] || { echo "STOP: API health not recovered after 15 attempts"; exit 2; }
  sleep 2
done
readlink -f /opt/moto-dev-center/current   # $RELEASE
deploy_prod status
deploy_prod validate --release "$RELEASE"
deploy_prod verify
for unit in "${FIVE_UNITS[@]}"; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl_state "$unit" is-enabled)" "$(systemctl_state "$unit" is-active)"
  assert_service_active "$unit"
done
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
```

Expected: all five enabled production units recovered active without manual start; API bound loopback-only `127.0.0.1:3000` with `{"status":"ok"}`; Tailscale Serve HTTPS tailnet-only with **no Funnel/public/port-forward exposure**; negative Origin `403`, invalid content-type `415`, owner-only state-directory isolation, collector/publisher isolation, manual Workspace Operator CLI available (`test -x /opt/moto-dev-center/current/bin/moto-workspace-operator`), and no unrelated service regression.

Task/AI state persistence and truthful freshness (compare against Stage 0 ledger):
```bash
set -euo pipefail
for p in /var/lib/moto-dev-center-tasks /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage /var/lib/moto-dev-center-ai-usage/usage.sqlite3 \
  /run/moto-dev-center /run/moto-dev-center/collector.sock \
  /run/moto-dev-center-workspace /run/moto-dev-center-workspace/snapshot.json \
  /run/moto-dev-center-docker /run/moto-dev-center-docker/snapshot.json \
  /run/moto-dev-center-ai-usage /run/moto-dev-center-ai-usage/snapshot.json \
  /home/moto/projects /srv/pi; do
  stat_checked "$p"
done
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
print("ai_integrity=", c.execute("PRAGMA integrity_check").fetchone()[0])
c.close()'
sudo sha256sum "$BACKUP_DIR/tasks-${LABEL}.sqlite3" "$BACKUP_DIR/ai-usage-${LABEL}.sqlite3"
```
Expected: task configuration/activation state and task count persisted, both schemas `1`, database ownership/mode preserved, both backup checksums valid. Runtime bridge/socket inodes may be recreated on reboot; verify modes (`0750` dirs, `0640` snapshots, `0660` collector socket) and owner/group rather than identical inodes. Collector and publisher freshness must reconnect **truthfully** via their restricted bridges: report stale/unavailable rather than fabricated zeros if a bridge has not yet published a new snapshot; Docker monitoring remains in its explicitly approved pre-reboot state (never auto-activated). Run the applicable isolation verifiers (`verify-publisher-isolation.sh`, `verify-docker-publisher-isolation.sh`, `verify-collector-isolation.sh` with the host's actual identities).

## Stage 3 — Failure handling and manual recovery (task 5.3)

If any Stage 1/2 check fails (service not enabled/active, health failure, Tailscale/Funnel boundary regression, task/AI state change, or isolation failure):
- **Do not mark `5.1-5.3` complete**; record the exact failure, UTC timestamp, command outcome, and untested boundary honestly.
- Follow **only** the approved manual recovery steps in `docs/production-deployment.md`; no automatic repair, destructive uninstall flags, release purge, account removal, or unapproved deployment action.
- Re-run the full Stage 2 read-only verification after manual recovery; `5.3` can only be marked complete if post-recovery checks pass and the failure/recovery is recorded. If no failure occurs, leave `5.3` unchecked and record that failure handling was not natively exercised in this drill.

## Stage 4 — Evidence and claiming

Record sanitized evidence: separate approval and window, exact UTC reboot time, per-attempt health outcomes, five-service enabled/active states, release/checksums, loopback/tailnet boundary, task/AI state and backup checksums, collector/publisher freshness (stale/fresh/unavailable truthfully), isolation verifier outcomes, and all failures or untested boundaries; never record env values, credentials, provider data, task contents, raw Pi content, or transcripts. Mark `5.1` and `5.2` complete only after all post-reboot checks pass; handle `5.3` as specified in Stage 3.

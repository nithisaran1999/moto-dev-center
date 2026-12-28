# Native retained-release rollback and return runbook (operator-approved window only)

**Scope:** next Phase C native rollback/recovery drill for `verify-disaster-recovery` on the native Arch Linux host.

- Current release: `0.1.0-cb0be56` (retained; return target **without reinstalling**)
- Rollback target: `0.1.0-a3895e3` (retained)
- Return: retained `0.1.0-cb0be56` via `rollback --release 0.1.0-cb0be56` only — no `stage`, `install`, or `upgrade`
- **Production database replacement is explicitly out of this drill:** do not overwrite `tasks.sqlite3` or `usage.sqlite3`, do not stop services manually for restore, do not run `3.1-3.3` or live AI usage replacement, do not use `--purge-release-root` or `--remove-accounts`.

All commands below are **prepared for later separate operator approval and maintenance window**; none was executed in preparing this runbook. Use Python 3 stdlib (no `jq`, no Cargo, no new host packages). Paths and metadata only: never print env values, credentials, provider data, raw Pi content, transcripts, or task/provider row contents.

## Variables and approval gate

Record separate explicit approval naming this drill, target `0.1.0-a3895e3`, return release `0.1.0-cb0be56`, host, maintenance window, responsible operator, affected services, and rollback-of-drill criteria. Approval for any earlier backup/fixture activity does not authorize this drill.

```bash
REPO=/path/to/reviewed/checkout
REVIEWED_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1   # new hash-pinned reviewed copy; earlier v2 preserved
PY=/usr/bin/python3
VERIFIER_PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
CURRENT=0.1.0-cb0be56
TARGET=0.1.0-a3895e3
LABEL="$(date -u +%Y%m%dT%H%M%SZ)"
```

## Stage 0 — Read-only baseline and retained-release compatibility

```bash
readlink -f /opt/moto-dev-center/current
"$REPO/deploy/scripts/deploy-production.sh" status
sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release "$CURRENT"
curl -fsS --max-time 3 http://127.0.0.1:3000/api/health
tailscale serve status
for unit in moto-dev-center-api.service moto-dev-center-collector.service \
  moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service \
  moto-dev-center-ai-usage-publisher.service; do
  printf '%s enabled=%s active=%s\n' "$unit" \
    "$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)" \
    "$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
done

# Retained-release inventory and manifest/schema metadata (Python 3, no jq).
python3 - <<'PY'
import json, pathlib
root = pathlib.Path("/opt/moto-dev-center/releases")
for name in ("0.1.0-cb0be56", "0.1.0-a3895e3"):
    d = root / name
    m = d / "release.json"
    if not d.is_dir() or not m.is_file():
        print(f"{name}: MISSING retained release/manifest")
        continue
    j = json.loads(m.read_text())
    print(f"{name}: version={j.get('version')} commit={j.get('git_commit')} "
          f"task_schema={j.get('task_schema_version')} ai_schema={j.get('ai_usage_schema_version')} "
          f"components={j.get('components')} has_workspace_operator={j.get('has_workspace_operator')}")
print("retained_release_count=", len([p for p in root.iterdir() if p.is_dir() and not p.name.startswith(".")]))
PY
find /opt/moto-dev-center/releases -mindepth 1 -maxdepth 1 -name '.staging.*' -print

for rel in "$CURRENT" "$TARGET"; do
  (cd "/opt/moto-dev-center/releases/$rel" && sha256sum -c SHA256SUMS >/dev/null) && echo "$rel checksums=ok" || echo "$rel checksums=FAILED"
  for bin in moto-dev-center-api moto-collector moto-workspace-publisher \
    moto-docker-publisher moto-ai-usage-publisher moto-workspace-operator; do
    [ -x "/opt/moto-dev-center/releases/$rel/bin/$bin" ] || continue
    "$REPO/deploy/scripts/check-binary-compat.sh" "/opt/moto-dev-center/releases/$rel/bin/$bin"
  done
done

sudo "$REPO/deploy/scripts/deploy-production.sh" validate --release "$TARGET"
"$REPO/deploy/scripts/deploy-production.sh" rollback --dry-run --release "$TARGET"
"$REPO/deploy/scripts/deploy-production.sh" rollback --dry-run --release "$CURRENT"

# Live schema metadata only (integer PRAGMA, no row reads).
sqlite3 -readonly /var/lib/moto-dev-center-tasks/tasks.sqlite3 'PRAGMA user_version;'
sqlite3 -readonly /var/lib/moto-dev-center-ai-usage/usage.sqlite3 'PRAGMA user_version;'
stat -c '%n mode=%a owner=%U:%G' /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3
```

**Stage 0 abort criteria:** missing/incompatible retained target or return release; checksum/binary/manifest failure; `task_schema_version`/`ai_usage_schema_version` missing or incompatible with live `user_version` (the rollback guard refuses before mutation); target lacking any of the five active service components without separate explicit approval; unexpected `.staging.*`; baseline service/health/isolation deviation. **Recovery:** stop before mutation; record failure; no rollback executed.

## Stage 1 — Mandatory fresh backup and isolated restore verification (hard gate)

The 2026-12-26 backups (`tasks-20261226T072454Z.sqlite3`, `ai-usage-20261226T072454Z.sqlite3`) are historical evidence and **do not** substitute for a fresh pre-drill backup. Run the hash-pinned reviewed verifier with a new `LABEL` (reviewed copy provisioning/hash gate per `docs/dr-backup-restore-runbook.md`):

```bash
printf '%s  %s\n' "$VERIFIER_PIN" "$REVIEWED_DIR/dr-backup-verify.py" | sudo sha256sum -c - && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_DIR/dr-backup-verify.py" preflight \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api --expected-ai-owner moto-dev-center-ai-usage \
  --timeout-secs 60 \
  --json-report "/var/backups/moto-dev-center/dr-preflight-${LABEL}.json" && \
sudo env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEWED_DIR/dr-backup-verify.py" verify \
  --label "$LABEL" \
  --expected-task-schema 1 --expected-ai-schema 1 \
  --expected-backup-owner root --expected-backup-group root \
  --expected-task-owner moto-dev-center-api --expected-ai-owner moto-dev-center-ai-usage \
  --stage-tmp-root /tmp --timeout-secs 60 \
  --json-report "/var/backups/moto-dev-center/dr-evidence-${LABEL}.json"
```

**Stage 1 acceptance:** exit `0`; `coordinator_uid=0`; `backup_worker_uid` equals `moto-dev-center-api` and `moto-dev-center-ai-usage` UIDs with `backup_worker_ran_as_db_owner=true`; `source_identity_preserved=true`; both `integrity_check=ok`, `foreign_key_check=empty`, `user_version=1`; `private_staged_snapshot=verified_then_cleaned`; `isolated_restore=verified_then_removed`; prior backups byte-identical.

**Stage 1 abort criteria:** hash mismatch, verifier exit `2`/`3`/`4`/`5`, worker UID mismatch, root-owned live sidecars, failed integrity/FK/schema/isolated restore, or altered prior backups. **Recovery:** stop; do not execute rollback; preserve the failure record and existing backups.

## Stage 2 — Rollback to retained `0.1.0-a3895e3`

```bash
sudo "$REPO/deploy/scripts/deploy-production.sh" rollback --release "$TARGET"
```

**Stage 2 health and preservation checks (immediately after exit 0):**
```bash
readlink -f /opt/moto-dev-center/current   # expected .../releases/0.1.0-a3895e3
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
sqlite3 -readonly /var/lib/moto-dev-center-tasks/tasks.sqlite3 'PRAGMA user_version;'
sqlite3 -readonly /var/lib/moto-dev-center-ai-usage/usage.sqlite3 'PRAGMA user_version;'
stat -c '%n mode=%a owner=%U:%G' /var/lib/moto-dev-center-tasks/tasks.sqlite3 \
  /var/lib/moto-dev-center-ai-usage/usage.sqlite3 /var/backups/moto-dev-center
# Compare Stage 1 backup filenames/SHA-256 against dr-evidence-${LABEL}.json (no live DB byte reads).
```

**Stage 2 abort/recovery criteria:** non-zero rollback exit, bounded health failure, active-release mismatch, any of five services unexpectedly inactive, failed `verify`/isolation check, `user_version` != 1, owner/mode/sidecar change, altered backups, or unexpected release/credential/home/Pi/Tailscale change. **Recovery at this stage:** the deployment transaction restores the prior release symlink, env/unit files, and service states on activation/health failure — verify `current` is back to `0.1.0-cb0be56`, five services active, `/api/health` OK, `verify` passes; if automatic recovery is incomplete, manually run `sudo "$REPO/deploy/scripts/deploy-production.sh" rollback --release "$CURRENT"` (retained release, no reinstall) and follow `docs/production-deployment.md` manual recovery guidance. Do **not** replace live databases; record all failures and untested boundaries.

## Stage 3 — Return to retained `0.1.0-cb0be56` (no reinstall)

```bash
sudo "$REPO/deploy/scripts/deploy-production.sh" rollback --release "$CURRENT"
```

**Stage 3 health and preservation checks:** rerun the full Stage 2 check block with expected `current` = `/opt/moto-dev-center/releases/0.1.0-cb0be56`, plus publisher isolation checks (`verify-publisher-isolation.sh`, `verify-docker-publisher-isolation.sh` per `docs/production-deployment.md`), `tasks_enabled`/origin-presence from `status` (presence only, never value), both schema versions `1`, source `0600` owner identities, retained release count unchanged (17), and Stage 1 backup filenames/SHA-256 intact. No `install`/`upgrade`/`stage` command is used.

**Stage 3 abort/recovery criteria:** any Stage 2 abort condition, or return release not `0.1.0-cb0be56`, or task/AI configuration/state/data-preservation mismatch. **Recovery:** confirm transactional restoration; if needed use documented manual recovery from `docs/production-deployment.md` without live DB replacement; record failure and leave affected tasks unchecked.

## Stage 4 — Evidence and claiming

Record sanitized evidence: approval/window reference, UTC timestamps, exact commands/exit codes, `current` symlink at each stage, `status`/`verify`/health/isolation outcomes, five-service states, fresh backup filenames/SHA-256 and isolated-restore confirmation, schema/ownership/mode checks, preserved dependency checks, failures, and untested boundaries. Never record env values, credentials, provider data, task titles, raw Pi content, or transcripts.

Mark task `2.1` (rollback to `0.1.0-a3895e3`) and `2.2` (return to retained `0.1.0-cb0be56`) complete only after Stage 2/3 checks pass. Mark `2.3` complete only if failure handling was natively exercised within the approved criteria (do not create unapproved destructive failures); otherwise state explicitly that failure behavior was covered only by fixture tests. Mark `6.1-6.3` complete only after the full post-recovery checklist and sanitized evidence review succeed. Live database replacement (`3.1-3.3`), uninstall (`4.1-4.3`), and reboot (`5.1-5.3`) drills remain separate approvals.

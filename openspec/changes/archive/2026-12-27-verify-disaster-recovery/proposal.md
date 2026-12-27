# Proposal

## Why

The `add-task-management` acceptance scope was revised with explicit operator approval to defer disruptive native disaster recovery drills to a dedicated follow-up change. Those drills can interrupt service, replace live task state, remove deployment artifacts, or require a host reboot, so they need separate approval, a maintenance window, verified backups, documented recovery procedures, and post-recovery verification rather than being treated as routine acceptance checks. This change plans that deferred native verification without claiming any of the drills have been performed.

Current production baseline (operator-reported, pending read-only recapture at drill time): release `0.1.0-cb0be56` on the native Arch Linux host, all five production services active, production and isolation verification passed, and the manual Workspace Operator CLI installed. Existing planning artifacts and production documentation predate this baseline, so the phased matrix and recovery dependency inventory below are reconciled against this baseline without touching production.

## What Changes

- Define an explicitly approved, maintenance-window-gated manual native verification program for deferred task-management disaster recovery scenarios.
- Prepare a Phase A fixture coverage audit and Phase B native-host command plan using Python 3 stdlib (no `jq`), existing host tools (no Cargo or new packages), read-only baseline recapture, retained-release/fallback compatibility checks, and verified non-mutating dry-runs.
- Prepare a reviewable Python 3 online backup and isolated restore verifier (root-owned hash-verified execution copy with absolute sanitized interpreter, database-owner-UID worker with read-only connections into private staging, root-only validation and preservation in fail-closed protected storage, concurrent-writer-aware point-in-time snapshots) plus concise operator runbook for both task and AI usage databases, fixture-tested with active WAL writers and failure scenarios plus a prepared hash-pinned native fixture-only acceptance harness (not executed here, no native UID isolation claim); no live database replacement or production database execution is performed by preparing it.
- Cover four deferred drill areas plus proposed AI usage backup/isolated restore acceptance criteria:
  - full retained-release rollback and re-upgrade;
  - live task database restore from a verified backup;
  - production uninstall and state preservation;
  - host reboot and service recovery;
  - AI usage database backup and isolated restore acceptance (live AI usage database replacement explicitly out of scope).
- Require, before any drill execution: separate operator approval for the specific drill/window, a documented maintenance window, verified pre-drill backups (including online SQLite backup and isolated restore verification where applicable), documented recovery procedures and rollback-of-drill criteria, and post-recovery verification criteria.
- Require sanitized evidence recording approvals, backups, timing, commands/outcomes, post-recovery health/isolation/task-data checks, and explicit untested boundaries; no drill SHALL be marked complete or claimed passed until actually executed.
- Define a phased disaster recovery test matrix separating isolated fixtures, native acceptance, and production maintenance-window drills, with an audited inventory of recovery dependencies (task data, AI usage data, env/unit configuration, retained release artifacts, credentials, bridges, repositories/home/Pi) and exact acceptance criteria, rollback-of-drill conditions, data-preservation requirements, and cleanup procedures.
- Keep all unperformed verification tasks unchecked and keep this change active until the deferred native drills are explicitly approved, executed, and evidenced; do not modify the existing task-management implementation, persistence, security, backup, rollback, or uninstall safety requirements.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `deployment-operations`: Add requirements for separately approved, maintenance-window-gated native disaster recovery verification covering retained-release rollback and re-upgrade, live task database restore from verified backup, uninstall/state preservation, host reboot/service recovery, non-mutating Phase B preparation with Python 3/no new host packages, AI usage backup and isolated restore acceptance (no live AI replacement), and mandatory post-recovery evidence and boundaries.

## Impact

- Planning/operator documentation and manual native verification procedure for task-management and deployment-state disaster recovery, including the phased test matrix and recovery dependency inventory.
- Reconciliation of the planning baseline with the operator-reported `0.1.0-cb0be56` production state; existing production documentation still records older release verification evidence and must not be treated as a live baseline without read-only `status`/`verify` recapture.
- No application code, database schema, service unit, packaging behavior, or automatic deployment change is required by this planning change; Phase A results are fixture/quality-gate evidence, operator-confirmed Phase B results are read-only/dry-run evidence only, and the prepared acceptance-only staging artifact/dry-run command has not been executed against production. The backup/isolated-restore verifier is reviewable operator tooling tested only on temporary fixture databases.
- No destructive drill, live database replacement, rollback, re-upgrade, uninstall, reboot, deployment, sudo action, commit, push, or merge is performed by preparing this change.
- Existing task-management safety requirements remain intact: production task access remains disabled by default, explicit single-operator opt-in and canonical-origin protections remain required, and live restore/rollback/uninstall/reboot behavior is not claimed until separately verified.

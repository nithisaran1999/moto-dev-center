# Proposal

## Why

The `add-task-management` acceptance scope was revised with explicit operator approval to defer disruptive native disaster recovery drills to a dedicated follow-up change. Those drills can interrupt service, replace live task state, remove deployment artifacts, or require a host reboot, so they need separate approval, a maintenance window, verified backups, documented recovery procedures, and post-recovery verification rather than being treated as routine acceptance checks. This change plans that deferred native verification without claiming any of the drills have been performed.

## What Changes

- Define an explicitly approved, maintenance-window-gated manual native verification program for deferred task-management disaster recovery scenarios.
- Cover four deferred verification areas:
  - full retained-release rollback and re-upgrade;
  - live task database restore from a verified backup;
  - production uninstall and state preservation;
  - host reboot and service recovery.
- Require, before any drill execution: separate operator approval for the specific drill/window, a documented maintenance window, verified pre-drill backups (including online SQLite backup and isolated restore verification where applicable), documented recovery procedures and rollback-of-drill criteria, and post-recovery verification criteria.
- Require sanitized evidence recording approvals, backups, timing, commands/outcomes, post-recovery health/isolation/task-data checks, and explicit untested boundaries; no drill SHALL be marked complete or claimed passed until actually executed.
- Keep all unperformed verification tasks unchecked and keep this change active until the deferred native drills are explicitly approved, executed, and evidenced; do not modify the existing task-management implementation, persistence, security, backup, rollback, or uninstall safety requirements.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `deployment-operations`: Add requirements for separately approved, maintenance-window-gated native disaster recovery verification covering retained-release rollback and re-upgrade, live database restore from verified backup, uninstall/state preservation, host reboot/service recovery, and mandatory post-recovery evidence and boundaries.

## Impact

- Planning/operator documentation and manual native verification procedure for task-management disaster recovery.
- No application code, database schema, service unit, packaging behavior, or automatic deployment change is required by this planning change.
- No destructive drill, live database replacement, rollback, re-upgrade, uninstall, reboot, deployment, sudo action, commit, push, or merge is performed by preparing this change.
- Existing task-management safety requirements remain intact: production task access remains disabled by default, explicit single-operator opt-in and canonical-origin protections remain required, and live restore/rollback/uninstall/reboot behavior is not claimed until separately verified.

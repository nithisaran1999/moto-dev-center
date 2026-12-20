# Design

## Context

`add-task-management` and its production RC1 (`0.1.0-rc1-dirty-20261220T164154Z-2d185ab`, upgraded from stable `0.1.0-2d185ab`) verified deployment/upgrade, default-disabled task access, loopback plus tailnet-only HTTPS, explicit single-operator trust acceptance, activation/creation/associations, Origin `403` and content-type `415` protections, disable/re-enable persistence, owner-only SQLite permissions, and online backup plus **isolated temporary-directory restore** (`integrity_check` `ok`, schema version `1`, one active task, expected task present, revision `2`). The operator explicitly approved separating disruptive native disaster recovery verification into this active, planning-only follow-up change. No disaster recovery drill has been executed as part of creating this change.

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

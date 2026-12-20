# Tasks

All tasks are intentionally unchecked. None of these disruptive native disaster recovery drills has been executed by repository automation or preparation of this change.

## 1. Separate approval, maintenance window, and pre-drill prerequisites

- [ ] 1.1 Obtain separate explicit operator approval naming the specific drill, target release(s), native host, responsible operator, maintenance window, affected services, and recovery criteria; verify approval does not carry over to other drills/windows and record the approval reference.
- [ ] 1.2 Document the maintenance window, expected service impact, notification/rollback-of-drill criteria, exact recovery procedure, and post-recovery verification checklist before any production path/service changes; verify the record includes how unrelated services, repositories, `/home` permissions/ACLs, `/srv/pi`, credentials, bridges, and task data are preserved.
- [ ] 1.3 Create a fresh owner-only online SQLite task backup including committed WAL transactions using the documented procedure; verify directory `0700`/file `0600` ownership, `PRAGMA integrity_check` is `ok`, `PRAGMA foreign_key_check` is empty, schema version/task records match expected state, and the live database was not modified.
- [ ] 1.4 Verify the pre-drill backup by restoring only into an isolated temporary directory and checking checksum, integrity, schema `user_version`, expected task records/revisions/statuses, owner-only permissions, and cleanup of only the isolated temp directory; verify isolated restore is recorded separately from live restore and that no live task database path was overwritten or deleted.

## 2. Full retained-release rollback and re-upgrade native verification

- [ ] 2.1 Execute the approved native retained-release rollback using the documented deployment procedure; verify release/checksum/binary compatibility validation, active release switch, service health, task configuration/state preservation, loopback/tailnet boundary, and cross-service isolation; record exact retained target release and sanitized outcome.
- [ ] 2.2 Execute the approved native re-upgrade back to the target release within the same maintenance window; verify release/checksum/binary compatibility, task configuration/state preservation, service health, and isolation; record sanitized outcome and confirm all task records/backups remain consistent.
- [ ] 2.3 Verify rollback/re-upgrade failure handling against the documented recovery criteria (without creating unapproved destructive failures) and record any failure/rollback-of-drill outcome or explicitly state if failure behavior was covered only by fixture tests and not natively exercised.

## 3. Live production task database restore with verified backup

- [ ] 3.1 Execute the approved live restore drill using the verified backup; stop only the related `moto-dev-center-api.service` if required by the documented procedure, reconcile stale live `-wal`/`-shm` sidecars, restore `/var/lib/moto-dev-center-tasks/tasks.sqlite3` with `moto-dev-center-api` ownership and `0600` mode, and verify no unrelated production service was stopped or modified.
- [ ] 3.2 Validate the live restored database with `PRAGMA integrity_check`, `PRAGMA foreign_key_check`, schema version, task records/statuses/revisions, and owner-only permissions; record that isolated restore verification and live replacement are separately evidenced.
- [ ] 3.3 Start/confirm the API and run post-recovery read-only verification for health, disabled/enabled task behavior, negative Origin `403`, invalid content-type `415`, owner-only state-directory isolation, collector/publisher isolation, loopback/tailnet HTTPS boundaries, and task associations/context freshness; record sanitized results.

## 4. Uninstall and state-preservation native verification

- [ ] 4.1 Execute the approved documented manual uninstall procedure in the maintenance window; record exact units/artifacts removed and whether any optional destructive flags (for example release-root purge/account removal) were selected or intentionally omitted.
- [ ] 4.2 Verify task state/database `/var/lib/moto-dev-center-tasks`, repositories, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, credentials/bridges, and unrelated services remain preserved; verify only selected deployment-owned artifacts changed and record sanitized evidence.
- [ ] 4.3 If the uninstall drill includes destructive optional flags, verify their exact scope/approval and resulting state separately; do not claim preservation for paths intentionally removed.

## 5. Host reboot and service recovery native verification

- [ ] 5.1 Execute the approved host reboot within the maintenance window; verify enabled production units recover after reboot, loopback-only API binding and tailnet-only HTTPS boundaries remain intact, and no public/Funnel/port-forward exposure appears.
- [ ] 5.2 Verify task configuration/activation state and existing task records persist across reboot, collector/publisher connectivity and freshness recover truthfully without fabricated zeros, and cross-service isolation remains intact; record sanitized outcomes and failures.
- [ ] 5.3 If any service or task-state recovery check fails, record the failure and untested boundary, follow only approved manual recovery steps from the documented procedure, and do not mark reboot recovery complete until post-recovery checks pass.

## 6. Post-recovery verification, evidence, and unfinished boundaries

- [ ] 6.1 Run the documented post-recovery verification checklist after each drill (service health, deployment/unit isolation, task API security behavior, backup/restore integrity, task record preservation, unrelated-service preservation, loopback/tailnet boundary); record sanitized command outcomes and failures.
- [ ] 6.2 Record a sanitized verification record containing explicit approval, maintenance window, pre-drill backup/isolation checks, affected/unchanged artifacts, command outcomes, post-recovery results, and all untested/failed boundaries; verify no secrets, credentials, provider data, raw Pi content, or private transcripts are recorded.
- [ ] 6.3 Review each task against evidence; mark only fully executed and post-recovery-verified tasks complete, leave partial/failed/deferred tasks unchecked, and do not claim full native disaster recovery verification from mocks, isolated restore checks, or unperformed drills.

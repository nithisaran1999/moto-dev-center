# Spec Delta

## ADDED Requirements

### Requirement: Disaster recovery drills require separate approval and maintenance window
Disruptive native task disaster recovery drills SHALL NOT run as routine acceptance checks or repository automation; each drill SHALL require separate explicit operator approval, a documented maintenance window, confirmation of affected services, and recovery criteria before execution. Approval for one drill or window SHALL NOT authorize another drill automatically.

#### Scenario: Repository automation never runs disaster recovery drills
- **WHEN** repository checks, tests, packaging, or deployment fixture scripts run
- **THEN** they do not perform rollback, live database restore, uninstall, reboot, or any destructive native drill

#### Scenario: Missing approval or maintenance window blocks execution
- **WHEN** an operator requests or attempts a drill without separate explicit approval or a documented maintenance window
- **THEN** the drill is not executed and no production service, release, or task data is changed

#### Scenario: Approval is scoped to the requested drill and window
- **WHEN** approval was recorded for one drill or maintenance window
- **THEN** a different drill, release, or window requires its own explicit approval before execution

### Requirement: Verified pre-drill backups and documented recovery procedures
Before any rollback, live-restore, uninstall, or reboot drill, operators SHALL verify an owner-only online SQLite task backup including committed WAL transactions, check integrity/task records, confirm isolated restore capability, document the exact recovery procedure and rollback-of-drill criteria, and preserve unrelated service, repository, home, credential, and bridge boundaries. Missing or unverified backups SHALL block execution.

#### Scenario: Verified backup and isolated restore precede disruptive drills
- **WHEN** an operator prepares for a disruptive task-management drill
- **THEN** an owner-only SQLite backup is created with the online backup procedure, passes integrity and task-record checks, and is verified in an isolated temporary directory before any live path is changed

#### Scenario: Missing or unverified backup blocks the drill
- **WHEN** the backup file is missing, permissions are not owner-only, integrity checks fail, or isolated restore verification has not passed
- **THEN** the disruptive drill is not executed and no live task database or production service is modified

#### Scenario: Recovery procedure and rollback-of-drill criteria are documented
- **WHEN** an operator prepares the maintenance window
- **THEN** the exact recovery procedure, responsible operator, service impact, rollback-of-drill criteria, and post-recovery checks are recorded before execution

### Requirement: Full retained-release rollback and re-upgrade native verification
Native retained-release rollback and re-upgrade verification SHALL use the documented deployment procedure to switch to a retained compatible release and back, confirming release/checksum compatibility, task configuration and state preservation, service health, and isolation. Failed switches SHALL leave the active deployment and task data unchanged or follow the documented recovery procedure.

#### Scenario: Rollback and re-upgrade verified natively
- **WHEN** an operator performs the approved rollback to a retained compatible release and re-upgrade within the maintenance window
- **THEN** release activation, checksum/compatibility checks, task configuration/state preservation, service health, and isolation are recorded as verified

#### Scenario: Failed rollback preserves active deployment or recovers
- **WHEN** a rollback or re-upgrade check fails during the drill
- **THEN** the documented rollback-of-drill or recovery procedure restores the previous state, and the failure and outcome are recorded rather than silently ignored

#### Scenario: Unperformed rollback verification remains unchecked
- **WHEN** retained-release rollback and re-upgrade have not actually been executed on the native host
- **THEN** the verification task remains unchecked and no native rollback claim is made

### Requirement: Live task database restore with verified backup
Live task database restore verification SHALL replace the production task database only after explicit drill approval using a verified backup; it SHALL stop only the related API service if required, reconcile stale live WAL/SHM sidecars, restore API-user ownership and `0600` mode, validate integrity/schema/task records, start the API, and run post-recovery verification. Isolated restore verification MUST NOT be reported as live restore.

#### Scenario: Live restore verified from a verified backup
- **WHEN** an operator performs the approved live restore using the verified backup
- **THEN** the restored live database has API-user ownership and `0600` mode, passes integrity/foreign-key/schema/task-record checks, and post-recovery API/security/isolation verification is recorded

#### Scenario: Isolated restore is not live restore evidence
- **WHEN** only isolated temporary-directory restore verification has been performed
- **THEN** live database replacement/restore remains unchecked and is not claimed as verified

#### Scenario: Live restore failure follows recovery criteria
- **WHEN** live restore validation fails or the API does not recover
- **THEN** the documented recovery procedure and previous verified backup are used, and the failure and final state are recorded without claiming success

### Requirement: Uninstall and state-preservation native verification
Native uninstall verification SHALL use the documented manual uninstall procedure in the approved maintenance window, remove only selected deployment-owned units/artifacts, and verify task state/database, repositories, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, and unrelated services remain preserved. Optional destructive flags SHALL be explicitly selected by the operator and documented.

#### Scenario: Uninstall preserves task state and unrelated host data
- **WHEN** an operator performs approved native uninstall verification
- **THEN** selected deployment-owned artifacts are removed while task state/database, repositories, home permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, and unrelated services are verified preserved

#### Scenario: Optional destructive uninstall flags are explicit
- **WHEN** the drill includes optional release-root or account removal flags
- **THEN** the flags, affected artifacts, operator approval, and resulting state are explicitly recorded before and after execution

#### Scenario: Unperformed uninstall verification remains unchecked
- **WHEN** native uninstall has not actually been executed in the approved window
- **THEN** uninstall/state-preservation verification remains unchecked and is not claimed as verified

### Requirement: Host reboot and service recovery native verification
Native host reboot verification SHALL reboot the host only within an approved maintenance window and verify enabled services recover, loopback binding and tailnet-only HTTPS boundaries remain intact, task activation/configuration and stored task records persist, and collectors/publishers reconnect with truthful freshness. Failures SHALL be recorded with untested boundaries and no automatic repair.

#### Scenario: Approved reboot recovers services and task state
- **WHEN** the approved host reboot drill completes within the maintenance window
- **THEN** enabled production services recover, loopback and tailnet-only HTTPS boundaries are confirmed, task configuration/state persist, and freshness/connectivity behavior is recorded truthfully

#### Scenario: Reboot failure is recorded without automatic repair
- **WHEN** a service or task-state check fails after reboot
- **THEN** operators record the sanitized failure and untested boundary, follow the documented recovery procedure manually if approved, and do not claim successful reboot recovery

#### Scenario: Unperformed reboot verification remains unchecked
- **WHEN** the approved reboot drill has not actually been executed
- **THEN** host reboot/service-recovery verification remains unchecked and no reboot recovery claim is made

### Requirement: Post-recovery verification and sanitized evidence
After every drill, operators SHALL run documented post-recovery checks covering service health, deployment/unit isolation, task API security behavior, backup/restore integrity, and unrelated-service preservation, and SHALL record sanitized approvals, window, backup checks, commands/outcomes, failures, and untested boundaries. Incomplete, failed, or partial drills SHALL remain unchecked and unclaimed.

#### Scenario: Post-recovery checks and evidence are recorded
- **WHEN** a drill completes or is stopped
- **THEN** post-recovery verification results, sanitized command outcomes, affected/unchanged artifacts, failures, and untested boundaries are recorded with release and operator approval metadata

#### Scenario: Incomplete or failed drill is not marked complete
- **WHEN** required post-recovery checks fail, are skipped, or the drill is partially executed
- **THEN** the affected verification tasks remain unchecked and the record explicitly states what was not verified

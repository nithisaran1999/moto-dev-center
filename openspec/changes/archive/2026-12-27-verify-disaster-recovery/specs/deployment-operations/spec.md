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

### Requirement: Phased disaster recovery verification matrix and baseline recapture
Disaster recovery verification SHALL follow ordered phases: isolated fixtures, non-destructive native acceptance, and approved production maintenance-window drills. Earlier-phase results SHALL NOT substitute for later phases, and each approved production drill SHALL begin with a read-only baseline capture of release, services, configuration presence, and isolation.

#### Scenario: Ordered phases prevent evidence substitution
- **WHEN** isolated fixture tests or isolated temporary-directory restore verification pass
- **THEN** no production maintenance-window drill task is marked complete and the phase distinction is recorded

#### Scenario: Current baseline is recaptured before production mutation
- **WHEN** an operator begins an approved production drill against a baseline that postdates recorded verification evidence
- **THEN** read-only status, verification, release/checksum, and service-state checks establish the current baseline before any service or file mutation, and historical records are labeled as historical

### Requirement: Recovery dependency preservation across disaster recovery drills
Disaster recovery drills SHALL preserve persistent recovery dependencies outside the explicitly approved scope, including task and AI usage state and credentials, configuration and identities, retained releases, bridges, repositories, home/Pi/DevContainer state, Tailscale policy, and unrelated services. Preparation and evidence SHALL use path and ownership metadata only and SHALL NOT read secrets or private content.

#### Scenario: Dependencies are preserved and documented without secret access
- **WHEN** a drill completes rollback, live restore, uninstall, or reboot
- **THEN** task SQLite state and backups, AI usage SQLite/local-input/credential paths, env/unit configuration and accounts, retained releases and the current symlink, runtime bridges, `/home` permissions/ACLs, `/srv/pi`, Pi/DevContainer configuration, Tailscale tailnet-only policy, and unrelated services are verified unchanged except for explicitly approved artifacts, and no secret or private content is read or recorded

#### Scenario: Optional destructive uninstall flags are separately approved
- **WHEN** a drill would use `--purge-release-root` or `--remove-accounts`
- **THEN** each flag, its exact affected artifacts, operator approval, and resulting state are explicitly selected and recorded, and preservation is not claimed for paths intentionally removed

### Requirement: Drill abort, rollback-of-drill, and cleanup conditions
Disruptive drills SHALL stop and follow documented recovery on unverified backups, failed isolated restore, release/checksum/binary/schema incompatibility, failed health/service/database validation, unexpected preservation violations, or expired/ambiguous approval. Cleanup SHALL remove only operator-created temporary verification artifacts while retaining verified backups, sanitized evidence, retained releases, persistent state, and unrelated host data.

#### Scenario: Abort conditions stop a drill and restore previous state
- **WHEN** an unverified backup, failed isolated restore, checksum or schema guard refusal, failed bounded health check, failed live database validation, unexpected change to a preserved dependency, or expired/ambiguous approval occurs
- **THEN** the drill stops, the documented rollback-of-drill or recovery procedure restores the prior release/configuration/service/data state, and all failures and untested boundaries are recorded without claiming success

#### Scenario: Cleanup removes only temporary drill artifacts
- **WHEN** a drill or fixture phase finishes
- **THEN** only its isolated temporary restore directories, fixture roots, and drill-created temporary files are removed while verified pre-drill backups, sanitized evidence, retained releases, persistent task/AI state, and unrelated host data remain

### Requirement: Non-mutating Phase B preparation and native tool constraints
Phase B native preparation SHALL use read-only baseline recapture, Python 3 stdlib rather than `jq`, existing host tools without Cargo or new packages, and verified non-mutating `--dry-run` implementations for stage, rollback, and uninstall. Retained fallback releases SHALL be checked for manifest/schema, checksum, and binary compatibility before being treated as a rollback target.

#### Scenario: Dry-run implementations are non-mutating
- **WHEN** an operator previews `stage --dry-run`, `rollback --dry-run`, or `uninstall --dry-run`
- **THEN** no release symlink, service, unit, env file, account, group, bridge, database, or retained release is changed, and planned actions are printed for review

#### Scenario: Fallback compatibility is verified rather than assumed
- **WHEN** a retained fallback release such as `0.1.0-761bcd7-fallback` is considered for rollback
- **THEN** its manifest schema fields, checksums, required components, binary compatibility, and read-only rollback schema compatibility check are verified against the current baseline before selection

### Requirement: AI usage database backup and isolated restore acceptance criteria
AI usage backup and isolated restore verification SHALL use an owner-only online SQLite backup with committed WAL transactions, integrity/foreign-key/schema-version checks, and a temporary-directory restore validated before cleanup. Live AI usage database replacement SHALL remain out of scope for this change; isolated restore evidence SHALL NOT be reported as live restore.

#### Scenario: AI usage backup and isolated restore are verified without live replacement
- **WHEN** an operator verifies AI usage backup and isolated restore
- **THEN** an owner-only backup passes `integrity_check`, `foreign_key_check`, and `user_version` checks, restores and validates only in a temporary directory, removes only that temporary directory, and leaves the live AI usage database, sidecars, isolated auth, local input, and credentials unchanged

#### Scenario: Live AI usage database replacement remains out of scope
- **WHEN** AI usage isolated restore evidence is recorded
- **THEN** no live AI usage database replacement is executed or claimed, and rollback schema guards and data/credential preservation requirements remain authoritative

### Requirement: Online backup and isolated restore verifier safeguards
Backup verification tooling SHALL run each SQLite online backup as the existing database owner with read-only connections into private staging, require a root-owned hash-verified copy with fail-closed protected storage and absolute sanitized interpreter, never let root open live databases or create root-owned WAL/SHM sidecars, treat concurrent commits as expected, preserve prior backups, and validate completed snapshots via guarded isolated restore with bounded aborts and no private output.

#### Scenario: Owner-UID online backup and root validation never mutate live state
- **WHEN** root coordinates from a reviewed root-owned hash-verified copy with an absolute sanitized Python interpreter
- **THEN** each worker runs as the existing database owner with read-only connections and pre-existing WAL/SHM sidecars, writes a private staged snapshot, root validates SHA-256/integrity/foreign-key/schema/metadata and isolated restore before preserving a root-owned backup, source identity and sidecar set remain unchanged, normal concurrent commits are recorded truthfully, and no row contents or credentials are printed

#### Scenario: Unsafe conditions abort without claiming verification
- **WHEN** backup storage ownership or permissions are wrong, root execution uses a user-writable script or unsanitized Python environment, schema or checksum checks fail, a deadline expires, a backup already exists, or an interruption occurs
- **THEN** the verifier fails closed with a distinct exit reason, removes only incomplete current-run artifacts and private staging directories, preserves prior successful backups, leaves live state unchanged, and does not mark any drill complete

#### Scenario: Fixture tests do not claim native UID isolation
- **WHEN** fixture tests mock privilege-drop paths on temporary databases
- **THEN** they verify code paths only and do not claim native UID isolation, which requires separate operator confirmation on the native host

### Requirement: Hash-pinned native fixture-only coordinator/worker acceptance
Before production drills, operators SHALL have a hash-pinned fixture-only native acceptance harness using temporary SQLite databases, an existing non-root account, and the reviewed root-owned verifier. It SHALL verify actual privilege dropping, private staged snapshot access, no root-owned source WAL/SHM sidecars, no-follow protected backup validation, isolated restore, bounded timeout, and guarded cleanup without new accounts/packages or production access.

#### Scenario: Native fixture acceptance verifies coordinator/worker boundaries
- **WHEN** the operator runs the reviewed fixture-only harness from the hash-verified root-owned copy
- **THEN** the worker UID equals the fixture database owner UID, source and sidecar ownership stay non-root, protected backups are no-follow `0600 root:root` copies matching validated isolated restore, bounded timeout aborts without altering prior backups, and only temporary fixture artifacts are removed

#### Scenario: Unexecuted native fixture acceptance is not claimed
- **WHEN** the harness has been prepared but not run on the native host
- **THEN** no native UID isolation or backup drill acceptance is claimed and all related tracked tasks remain unchecked

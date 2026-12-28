# Spec Delta

## MODIFIED Requirements

### Requirement: Fail-closed Jobs schema compatibility guards
Before a release transition, deployment SHALL read existing Jobs `user_version` read-only as its owner regardless of Jobs enablement. It SHALL validate target and recovery support, distinguish existing schema support from startup migration, and fail closed on unknown compatibility. A non-migrating release SHALL NOT advance an existing schema at startup. Forward migration SHALL require explicit offline authorization and verified independently built recovery.

#### Scenario: Incompatible live Jobs schema blocks upgrade or rollback
- **WHEN** a live `jobs.sqlite3` reports a schema version newer than the target release declares in `job_schema_version`
- **THEN** deployment exits non-zero before mutation, reports only sanitized schema versions, and leaves the release link, units, services, credentials, database bytes, ownership, and sidecars unchanged

#### Scenario: Missing or unknown Jobs schema declaration fails closed when database exists
- **WHEN** a live Jobs database exists and the target or selected recovery release lacks a well-formed `job_schema_version`, or the target would migrate beyond selected recovery support
- **THEN** deployment refuses upgrade or rollback before mutation even if Jobs is disabled and directs the operator to prepare a compatible fallback release rather than editing retained manifests

#### Scenario: Target forward migration beyond previous recovery support is refused
- **WHEN** legacy metadata implies startup migration beyond the prior release's recovery support, or explicit offline migration is requested without verified compatible recovery
- **THEN** deployment refuses before mutation so automatic recovery cannot be stranded on a migrated database

#### Scenario: Validated forward-migration recovery release permits transition
- **WHEN** an operator explicitly authorizes the later release's offline migration and supplies the independently built, retained compatibility baseline with verified checksums, compatible binaries, distinct source and binary identity, and existing-schema support for the target
- **THEN** migration preflight validates recovery before any write, and failure recovery never selects a schema-incompatible release or downgrades the database

#### Scenario: Non-migrating baseline can upgrade from schema-1-only release
- **WHEN** the live database is schema 1 and the target supports schemas 1 and 2 and declares no startup migration
- **THEN** the transition requires no forward migration exception, and the live schema remains 1 after activation and restart even with execution configuration present

#### Scenario: Unexpected schema advancement fails closed
- **WHEN** a non-migrating transition unexpectedly advances the live schema or schema compatibility cannot be verified at recovery
- **THEN** the operation fails without downgrading or restoring the database, and deployment refuses to activate incompatible recovery, retains artifacts and state, and reports unconfirmed recovery explicitly

#### Scenario: Legacy release remains compatible with no Jobs database
- **WHEN** no `jobs.sqlite3` exists and an older retained release without `job_schema_version` is installed, upgraded to, or rolled back to
- **THEN** the operation proceeds under existing Tasks and AI Usage guards, creates no Jobs database, and never implicitly enables Jobs

### Requirement: Jobs disabled by default with explicit operator activation and disablement
Install, upgrade, status, verification, and default configuration SHALL keep Jobs and owner-mediated execution independently disabled with blank managed origin/state/credential/execution settings and no API state-directory directive. Existing Jobs activation requirements SHALL remain unchanged, and owner-mediated grant/claim activation SHALL require a separate explicit operator command after Jobs is enabled. Disablement SHALL preserve all job and execution state.

#### Scenario: Default deployment leaves Jobs disabled
- **WHEN** an operator installs or upgrades a deployment where Jobs has never been explicitly enabled
- **THEN** `MOTO_JOBS_ENABLED=false`, owner execution is disabled, no managed execution key enables grants, no Jobs state-directory directive is added, and no Jobs database or execution attempt is created; an already enabled Jobs deployment retains its existing authentication and manual handoff configuration

#### Scenario: Activation refuses missing or unsafe operator input
- **WHEN** an operator requests owner-execution activation while Jobs is disabled or its origin/state/credential configuration is invalid
- **THEN** deployment refuses before changing files or services and existing Jobs/manual-handoff configuration remains unchanged

#### Scenario: Activation provisions isolated access transactionally
- **WHEN** an operator explicitly enables or disables owner-mediated execution on a valid Jobs deployment
- **THEN** only the managed execution flag and API service state change transactionally, no runner service or privilege is created, new grants/claims follow the flag, and prior jobs/attempts/recovery evidence remain preserved

#### Scenario: Failed activation restores prior API state and disablement preserves data
- **WHEN** Jobs or owner-execution activation fails, or an operator disables either feature
- **THEN** prior API environment, unit, and service states are restored or disabled defaults applied while Jobs data, execution evidence, credentials, and unrelated services remain preserved

### Requirement: Jobs state and credential preservation across release transitions
Install, upgrade, rollback, disablement, and default uninstall SHALL preserve `jobs.sqlite3`, its WAL/SHM sidecars, the API-owned `0700` Jobs state directory with `0600` files, and operator-managed credential configuration without deletion, pruning, ownership change, permission widening, or content reads. Only a guarded target application release MAY apply an additive transactional Jobs migration preserving existing rows; no non-API service SHALL receive Jobs state or credentials.

#### Scenario: Upgrade, rollback, and default uninstall preserve Jobs state and credentials
- **WHEN** an operator installs, upgrades, rolls back, disables Jobs, or performs default uninstall with existing Jobs state
- **THEN** existing job, approval, idempotency, manual-handoff, execution, and audit rows and credential keys remain preserved, ownership/modes stay unchanged, and only an explicitly guarded additive application migration may change Jobs schema bytes

#### Scenario: Migration failure does not expose partial state
- **WHEN** an additive Jobs migration fails or post-migration activation requires recovery
- **THEN** the transaction rolls back or the designated schema-compatible recovery release is selected without deleting new or old evidence, and Tasks, AI Usage, unrelated services, and credentials remain untouched

#### Scenario: Unsafe Jobs state fails closed before mutation
- **WHEN** the Jobs state directory or database is a symlink, wrongly owned, group/world accessible, or a regular-file invariant is violated
- **THEN** deployment refuses the transition before modifying release or service state and prints no database contents or secret values

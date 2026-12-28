# Spec Delta

## ADDED Requirements

### Requirement: Fail-closed Jobs schema compatibility guards
Before upgrade or rollback mutation, deployment SHALL read `PRAGMA user_version` of `jobs.sqlite3` read-only as the database owner whenever that database exists, irrespective of `MOTO_JOBS_ENABLED`, and validate target and previous-release `job_schema_version` support. Missing, malformed, unknown, or incompatible versions SHALL fail closed before mutation; with no Jobs database, legacy releases without metadata SHALL remain usable.

#### Scenario: Incompatible live Jobs schema blocks upgrade or rollback
- **WHEN** a live `jobs.sqlite3` reports a schema version newer than the target release declares in `job_schema_version`
- **THEN** deployment exits non-zero before mutation, reports only sanitized schema versions, and leaves the release link, units, services, credentials, database bytes, ownership, and sidecars unchanged

#### Scenario: Missing or unknown Jobs schema declaration fails closed when database exists
- **WHEN** a live Jobs database exists and the target or previous recovery release lacks a well-formed `job_schema_version`, or the target would migrate beyond previous recovery support
- **THEN** deployment refuses upgrade or rollback before mutation even if Jobs is disabled and directs the operator to prepare a compatible fallback release rather than editing retained manifests

#### Scenario: Target forward migration beyond previous recovery support is refused
- **WHEN** the target release declares a `job_schema_version` higher than the live database and the currently active release declares lower support or lacks metadata
- **THEN** deployment refuses before mutation so automatic recovery cannot be stranded on a migrated database

#### Scenario: Legacy release remains compatible with no Jobs database
- **WHEN** no `jobs.sqlite3` exists and an older retained release without `job_schema_version` is installed, upgraded to, or rolled back to
- **THEN** the operation proceeds under existing Tasks and AI Usage guards, creates no Jobs database, and never implicitly enables Jobs

### Requirement: Jobs state and credential preservation across release transitions
Install, upgrade, rollback, disablement, and default uninstall SHALL preserve `jobs.sqlite3`, its WAL/SHM sidecars, the API-owned `0700` Jobs state directory with `0600` files, and operator-managed `MOTO_JOBS_*` credential configuration without migration, deletion, pruning, ownership change, permission widening, or reading database contents. No non-API service SHALL receive a new grant to Jobs state or credentials.

#### Scenario: Upgrade, rollback, and default uninstall preserve Jobs state and credentials
- **WHEN** an operator installs, upgrades, rolls back, disables Jobs, or performs default uninstall with an existing Jobs database and credential configuration
- **THEN** database bytes, sidecars, directory ownership and modes, and managed credential keys remain intact and unchanged, with no implicit enablement or new service privilege

#### Scenario: Unsafe Jobs state fails closed before mutation
- **WHEN** the Jobs state directory or database is a symlink, wrongly owned, group/world accessible, or a regular-file invariant is violated
- **THEN** deployment refuses the transition before modifying release or service state and prints no database contents or secret values

### Requirement: Owner-safe Jobs database backup and isolated restore
Production documentation and disaster-recovery tooling SHALL provide an owner-UID SQLite online backup of `jobs.sqlite3` with committed WAL transactions into private owner-only staging, root-owned protected snapshot verification (SHA-256, integrity, foreign-key, `user_version`), and guarded isolated temporary-directory restore validation. Root MUST NOT open a live production database as a SQLite connection, and credentials, session secrets, and job instructions MUST NOT be read or printed.

#### Scenario: Owner-UID online backup and root validation preserve live state
- **WHEN** an operator runs the documented backup and verification procedure with normal concurrent commits
- **THEN** the worker runs as the existing database owner with read-only connections, root validates the completed snapshot and isolated restore, source ownership/mode/sidecars remain unchanged, and prior backups are preserved

#### Scenario: Isolated restore is verified without live replacement
- **WHEN** backup verification restores the snapshot in a private temporary directory
- **THEN** integrity, foreign-key, schema version, and checksum checks pass only in that isolated directory, only that directory is removed, and the live Jobs database is untouched

#### Scenario: Unsafe backup conditions abort without secret output
- **WHEN** storage ownership or permissions are wrong, checksum or integrity checks fail, source identity changes, or a bounded deadline expires
- **THEN** the procedure fails closed, removes only its incomplete current-run artifacts, preserves prior backups and live state, and prints no row contents or credential values

### Requirement: Jobs disabled by default with explicit operator activation and disablement
Install, upgrade, status, verification, and default configuration SHALL keep Jobs disabled with blank managed origin, state, and credential settings and no API state-directory directive. Only explicit operator activation with one canonical HTTPS origin, canonical worktree root, root-owned Argon2id PHC file, and Tailnet/single-operator trust acceptance MAY enable Jobs transactionally with `0700` owner-only state; disablement SHALL restore disabled defaults while preserving state.

#### Scenario: Default deployment leaves Jobs disabled
- **WHEN** an operator installs or upgrades without explicit Jobs activation
- **THEN** `MOTO_JOBS_ENABLED=false`, no managed origin, worktree root, credential material, or Jobs state-directory directive is added, and no Jobs database is created

#### Scenario: Activation refuses missing or unsafe operator input
- **WHEN** activation omits the canonical HTTPS origin, worktree root, credential file, or trust acceptance, or supplies a wildcard, non-HTTPS, multi-value, plaintext, or over-budget PHC credential
- **THEN** deployment exits non-zero before changing environment files, units, directories, services, or Jobs data

#### Scenario: Activation provisions isolated access transactionally
- **WHEN** all operator inputs and rendered units pass validation
- **THEN** deployment provisions or validates the API-owned `0700` directory, writes only managed keys and the exact conditional unit directive, restarts only the API service, runs bounded verification, and preserves unrelated services

#### Scenario: Failed activation restores prior API state and disablement preserves data
- **WHEN** activation fails during provisioning or verification, or an operator explicitly disables Jobs
- **THEN** prior API environment, unit, and service enablement/activity states are restored or disabled defaults are applied while `jobs.sqlite3`, credentials, and unrelated services remain preserved

### Requirement: Jobs credential rotation and sanitized verification
Credential rotation SHALL replace Argon2id PHC material only from an operator-provided root-owned `0600` file without leaving superseded hash material and restart only the API to revoke sessions bound to the prior credential digest. Status and verification SHALL report Jobs disabled/enabled state, canonical-origin presence, state directory ownership/mode/symlink safety, unit isolation, and cross-service denial without secrets or database reads, failing closed on unsafe state.

#### Scenario: Rotation replaces credential material and revokes prior sessions
- **WHEN** an operator supplies a new validated PHC file and invokes rotation
- **THEN** the prior hash is replaced without plaintext or old hash appearing in arguments, logs, or output, only the API restarts, and sessions bound to the old credential digest are invalidated

#### Scenario: Verification reports Jobs state without secrets or database reads
- **WHEN** an operator runs status or read-only verification with Jobs disabled or enabled
- **THEN** output reports sanitized enablement, origin presence, directory ownership/mode/symlink status, and isolation checks without printing credential values, session secrets, or job instructions, and fails on unsafe state

### Requirement: No additional Jobs privileges or execution surface
Jobs deployment activation SHALL NOT create accounts, groups, ACLs, sockets, listeners, executor units, or wildcard `safe.directory` entries, enable Docker/tmux/SSH-agent access, add CORS or public exposure, create worktrees, execute shells, or launch agents. The manual `moto-workspace-operator` CLI SHALL remain creation-only, non-root, and invoked by explicit release path.

#### Scenario: Jobs activation preserves existing boundaries
- **WHEN** Jobs is explicitly activated or verified on the host
- **THEN** loopback-only binding, tailnet-only Serve HTTPS, strict API sandboxing, read-only manual handoff, disabled-by-default bridges, and unchanged `/home`/Pi/DevContainer boundaries are confirmed

### Requirement: Jobs deployment regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases, fixture accounts/origins, synthetic SQLite databases, and fake service tooling without real systemd, sudo, network, credentials, or production paths. Coverage SHALL include metadata, schema-guard, legacy, failed-transaction, state/credential preservation, owner-safe backup/isolated-restore, and default-disabled cases, with no secret or job-instruction output and no native verification claim.

#### Scenario: Fixture suite verifies the Jobs deployment matrix
- **WHEN** `just deploy-check` and the Python backup fixture suites run
- **THEN** all metadata, schema-guard, legacy, refusal, failed-transaction, preservation, backup/restore, and default-disabled cases pass using isolated fixtures and assert no secret or job-instruction output

#### Scenario: Fixture tests do not claim native verification
- **WHEN** repository quality gates pass for Jobs deployment safety
- **THEN** no native deployment, production database access, live restore, sudo action, or Jobs activation is performed or claimed

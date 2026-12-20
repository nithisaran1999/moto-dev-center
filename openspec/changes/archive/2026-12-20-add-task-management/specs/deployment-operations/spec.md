# Spec Delta

## ADDED Requirements

### Requirement: Task management disabled by default in production deployment
Install and upgrade SHALL keep production tasks disabled by default with `MOTO_TASKS_ENABLED=false`, blank trusted origin/state path, and no API task state-directory write directive; only a previously explicit valid activation may be preserved. Status/read-only verification SHALL report disabled/enabled state, origin presence without secrets, directory safety, unit isolation, and cross-service denial without changing host state or reading task contents; unsafe state SHALL fail.

#### Scenario: Fresh install leaves tasks disabled and isolated
- **WHEN** an operator installs the production release without explicit task activation
- **THEN** API environment reports task disabled with blank origin/path, the API unit has no task state-directory write directive, and collector/publisher isolation is unchanged

#### Scenario: Upgrade does not implicitly enable tasks
- **WHEN** an operator upgrades a disabled deployment or a deployment with an already explicit valid task activation
- **THEN** the disabled deployment remains disabled, the explicitly activated valid deployment preserves its configuration and data, and no implicit enablement or permission change occurs

#### Scenario: Status and verification report task state truthfully
- **WHEN** status or read-only verification runs
- **THEN** it reports disabled/enabled state, canonical-origin presence without secrets, directory ownership/mode/symlink safety, unit/env isolation, and cross-service denial without modifying host state, reading task contents, or printing sensitive values, and fails on unsafe or inconsistent state

### Requirement: Explicit production task activation and disablement
Only `configure --enable-tasks --tasks-trusted-origin <https-origin> --accept-single-operator-tailnet-trust` may enable production tasks. It SHALL refuse missing/invalid/wildcard/non-HTTPS origins or missing trust acceptance, provision the API-owned `0700` directory, render the conditional unit directive, change only managed API/unit state, verify live security, and roll back API changes on failure preserving data/unrelated services; `--disable-tasks` restores disabled access.

#### Scenario: Activation refuses missing origin or trust confirmation
- **WHEN** an operator invokes task activation without a single valid HTTPS canonical origin or without explicit Tailnet/single-operator trust acceptance
- **THEN** deployment exits non-zero before changing units, environment files, directories, services, or task data

#### Scenario: Activation provisions isolated task access transactionally
- **WHEN** an operator provides a valid single HTTPS canonical origin and explicit trust acceptance
- **THEN** deployment provisions/validates the API-owned `0700` task directory, renders the exact conditional state-directory directive, updates only managed API environment/unit state, restarts only affected API service state, verifies effective runtime security, and preserves unrelated services and data

#### Scenario: Failed activation rolls back only API changes
- **WHEN** activation fails verification after partially modifying API environment, unit, or service state
- **THEN** deployment restores the exact prior API artifacts/service state, preserves any task data and unrelated services, and reports the failure without enabling task access

#### Scenario: Disablement restores disabled defaults and preserves data
- **WHEN** an operator invokes `configure --disable-tasks`
- **THEN** enablement, trusted-origin, and state-path settings are cleared, the task state-directory write directive is removed, only affected API service state restarts when needed, task endpoints report disabled, and the task database/state directory and unrelated services remain unchanged

### Requirement: Task backup, restore, and rollback procedures documented
Production documentation SHALL provide explicit manual SQLite task backup, restore, upgrade, rollback, disable, and uninstall procedures. Upgrade, rollback, disable, and uninstall MUST preserve task data and the state directory without automatic migration, deletion, or pruning; legacy rollback preserves data while reporting tasks unavailable, and schema-incompatible rollback uses the documented stopped-service backup restore with original ownership/mode.

#### Scenario: Pre-upgrade backup and restore are reproducible
- **WHEN** an operator follows the documented procedure to back up before an upgrade and later restore after a failed or schema-incompatible rollback
- **THEN** the backup is taken consistently, the restored database retains tasks and has API-user ownership and `0600` mode, and the procedure modifies no repositories, home permissions, or unrelated service state

#### Scenario: Rollback, disable, and uninstall preserve task state
- **WHEN** an operator rolls back to a legacy release, disables tasks, or uninstalls deployment artifacts
- **THEN** the task database and state directory remain intact unless the operator explicitly performs the documented manual removal outside deployment automation

### Requirement: Separate manual native task verification
Native-host task verification SHALL be separately approved manual work; repository automation MUST NOT deploy, use sudo, create host paths, probe production data, or claim verification. Operators SHALL confirm Tailnet policy and single-operator trust, record performed evidence, and explicitly list unperformed or deferred verification without claiming it passed. Explicit operator approval MAY defer disruptive rollback, live-restore, uninstall, and reboot drills to a follow-up change.

#### Scenario: Repository workflow performs no native verification
- **WHEN** quality gates, tests, packaging, or deployment fixture tests run
- **THEN** they use temporary fixture directories, explicit fixture origins, and fixture releases only and do not modify production services, host permissions, or task data

#### Scenario: Manual verification records performed evidence and untested gaps
- **WHEN** an operator explicitly approves and performs native-host task verification
- **THEN** evidence records confirmation of the restrictive Tailnet policy and localized single-operator trust, disabled/enabled state behavior, API-only state-directory isolation, missing/null/malformed/mismatched Origin and Host/X-Forwarded spoof rejection, non-JSON rejection, no state-changing GET, no CORS, CSRF-is-not-authentication with no multi-user identity claims, restart/upgrade persistence, performed backup/restore results, and explicitly lists anything unperformed or deferred without claiming it passed

#### Scenario: Disruptive disaster recovery drills are deferred by explicit approval
- **WHEN** an operator explicitly approves separating disruptive native retained-release rollback/live database restore/uninstall/reboot drills into a follow-up OpenSpec change
- **THEN** the task change records the revised acceptance scope and operator approval, claims only verified upgrade/security/persistence/isolated-restore results, keeps unperformed verification tasks unchecked in the follow-up change, and preserves all implementation, persistence, security, backup, rollback, and uninstall safety requirements

### Requirement: Task deployment regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases/users/groups, explicit fixture origins, and synthetic task files without real systemd, sudo, network, or production paths. They SHALL cover the full task activation matrix: default-disabled install/upgrade, activation refusal/validation, explicit enable/disable and rollback-on-failure, isolation/permission rejection, legacy/task rollback, uninstall preservation, and read-only verify negative security checks.

#### Scenario: Deployment fixture suite verifies task lifecycle and negative security cases
- **WHEN** deployment tests run
- **THEN** they verify the task default-disabled, activation refusal, activation, disable, upgrade, validation failure, rollback, uninstall, read-only verify, negative origin/security, and isolation matrix using temporary fixtures and assert no host state or real task data is modified

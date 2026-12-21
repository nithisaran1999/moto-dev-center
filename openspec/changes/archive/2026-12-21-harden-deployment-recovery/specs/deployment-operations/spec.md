# Spec Delta

## ADDED Requirements

### Requirement: Transactional retained-release rollback
Retained-release rollback SHALL run as a deployment transaction using the same backup/restore mechanism as upgrade and configuration changes. On any activation, unit-reload, or service-restart failure, rollback SHALL restore the exact previous release reference, environment and unit configuration, and service enablement/activity states.

#### Scenario: Activation failure restores previous deployment
- **WHEN** rollback switches the release or rewrites applicable configuration/units and a later activation, daemon-reload, or restart step fails
- **THEN** the previous release reference, environment files, unit files, and each affected service's prior enabled/active state are restored

#### Scenario: Legacy rollback failure restores previously active publishers
- **WHEN** rollback disables legacy-incompatible publisher services and subsequent activation or restart fails
- **THEN** those services return to their prior enabled/active state and the previous release and configuration remain active

#### Scenario: Pre-mutation validation failure changes nothing
- **WHEN** rollback rejects a missing, incompatible, or unsafe target before transaction mutation begins
- **THEN** the active release, configuration, service states, and persistent state remain unchanged


### Requirement: Rollback database schema compatibility guard
Before rollback mutation, deployment SHALL read only task and applicable AI usage SQLite schema versions and validate target release schema support plus, when the target may migrate forward, the previous release support required for automatic recovery. Unsupported, unreadable, or undeclared compatibility SHALL fail closed before mutation.

#### Scenario: Incompatible task or AI usage schema blocks rollback
- **WHEN** a live task or applicable AI usage database has a schema version newer than the target release declares it supports
- **THEN** rollback exits non-zero before mutation, leaves release/configuration/services/databases unchanged, and reports the incompatible schema versions without reading database contents or secrets

#### Scenario: Missing target schema declaration fails closed
- **WHEN** a relevant live database exists and the target release manifest lacks the required schema support declaration
- **THEN** rollback refuses activation before changing host state and directs operators to prepare a fallback release instead of assuming compatibility or editing retained manifests

#### Scenario: Target migration beyond previous recovery support is blocked
- **WHEN** the target release may migrate a database to a schema newer than the previous release manifest declares it can open, or the previous declaration is missing
- **THEN** rollback refuses before mutation so automatic recovery to the previous release cannot be stranded on an incompatible database

#### Scenario: Compatible schema proceeds without database mutation
- **WHEN** both target and previous recovery schema support are declared and compatible with the live database schema
- **THEN** rollback proceeds while preserving database bytes, ownership/mode, sidecars, and data, and reports the schema check as read-only

### Requirement: Compatible fallback release preparation
Packaging SHALL derive schema metadata from the source checkout's schema version constants, allow an explicitly named new release without replacing retained releases, and support packaging from an original source checkout so an older release lacking metadata can be safely rebuilt without modifying its retained manifest. Fallback releases with older schema support SHALL still be refused for newer databases.

#### Scenario: Fallback release preserves retained release and declares source schema support
- **WHEN** an operator packages binaries built from a retained release's original source checkout under a new release name using the updated packaging tool
- **THEN** schema metadata is derived from that source checkout, the new release directory is created separately, and the existing retained release manifest and checksums remain unchanged

#### Scenario: Fallback from older source does not bypass schema guard
- **WHEN** the original source checkout supports an older database schema than the live database
- **THEN** rollback to the fallback release is still refused by the compatibility guard rather than fabricating support

### Requirement: Rollback preserves persistent state, credentials, and unrelated services
Normal rollback, failed rollback, and recovery SHALL preserve task and AI usage persistent state, provider credentials, local input, and unrelated host services. They MUST NOT migrate, delete, replace, or grant new access to those artifacts and MUST NOT start, stop, restart, enable, or disable unrelated service units.

#### Scenario: Persistent state and credentials remain untouched
- **WHEN** rollback fails and restores the previous deployment
- **THEN** task databases, AI usage state, provider credentials, and local input remain unchanged with original ownership, modes, and contents

#### Scenario: Unrelated services are not modified
- **WHEN** rollback activates, fails, or recovers
- **THEN** only deployment services affected by the transaction are targeted by service state changes, and unrelated units remain as they were

### Requirement: Bounded post-activation rollback verification
After switching a release and restarting affected services, rollback SHALL verify deployment health within bounded, configurable timeout and retry limits. Verification SHALL confirm affected services are active as configured, the loopback API health endpoint reports healthy status, and applicable enabled integrations are healthy. Verification failure SHALL fail the command and trigger transactional restoration.

#### Scenario: Healthy activation passes bounded verification
- **WHEN** rollback activates a compatible release and all required service and health checks pass within the configured bounds
- **THEN** rollback reports success and retains the newly active release, configuration, and service states

#### Scenario: Verification timeout or unhealthy service triggers restoration
- **WHEN** post-activation service activity, loopback API health, or applicable integration verification does not pass within the configured bounds
- **THEN** rollback exits non-zero and restores the previous release, configuration, and service states

#### Scenario: No-start rollback skips service health checks
- **WHEN** rollback runs with service start disabled
- **THEN** it performs configuration/release transaction checks without changing service states or claiming live service health verification

### Requirement: Explicit rollback and recovery failure reporting
Rollback SHALL report activation, verification, and recovery outcomes explicitly, including the failing phase, failed checks, what was restored, and safe manual recovery instructions. It MUST exit non-zero on failure and MUST NOT report success when verification or restoration is incomplete.

#### Scenario: Activation or verification failure reports phase and restoration
- **WHEN** rollback fails during activation, service restart, or post-activation verification
- **THEN** output identifies the failure phase, failed checks or service operations, and whether previous release, configuration, and service states were restored

#### Scenario: Recovery failure reports incomplete restoration and recovery guidance
- **WHEN** restoring any previous release, configuration, unit, or service state fails during rollback recovery
- **THEN** rollback reports every recovery failure, identifies artifacts or service states not confirmed restored, provides safe manual recovery guidance, and exits non-zero without claiming recovery succeeded

### Requirement: Rollback recovery failure isolation
If rollback recovery fails for one artifact or service, recovery SHALL continue attempting other independent restoration steps, report all failures, and preserve persistent state, credentials, and unrelated services.

#### Scenario: One recovery failure does not stop independent restoration
- **WHEN** restoring one environment file, unit file, release reference, or service state fails
- **THEN** recovery still attempts the remaining independent restoration steps and reports each success or failure explicitly

#### Scenario: Recovery failure does not cause destructive cleanup
- **WHEN** rollback recovery encounters a restoration failure
- **THEN** it does not remove retained releases, persistent state, credentials, local input, or unrelated service configuration

### Requirement: Rollback failure regression fixtures
Automated deployment tests SHALL use temporary roots, fixture releases, fixture accounts, and fake service tooling to cover rollback activation failures, post-activation verification failures, recovery failures, exact previous-state restoration, and persistent-state/credential/unrelated-service preservation. Tests SHALL NOT invoke real systemd, use sudo, access credentials, or modify production, and SHALL NOT substitute for native drills tracked in `verify-disaster-recovery`.

#### Scenario: Fixture suite covers activation and verification failure rollback
- **WHEN** deployment fixture tests simulate post-activation service or health-check failures during rollback
- **THEN** they assert restoration of the previous release, configuration, units, and exact service enablement/activity states with explicit failure output

#### Scenario: Fixture suite covers recovery failure reporting and isolation
- **WHEN** deployment fixture tests simulate a failure while restoring a previous artifact or service state
- **THEN** they assert explicit non-zero reporting of every recovery failure, continued independent restoration attempts, and preservation of state, credentials, and unrelated services

#### Scenario: Native maintenance-window drills remain separate
- **WHEN** repository fixture tests run for this change
- **THEN** they perform no native rollback, restore, uninstall, reboot, deployment, or credential access and leave `verify-disaster-recovery` native drill tasks unclaimed

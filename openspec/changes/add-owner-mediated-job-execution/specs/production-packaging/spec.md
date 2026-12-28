# Spec Delta

## ADDED Requirements

### Requirement: Distinct non-migrating Jobs recovery baseline
Versioned Release A packages SHALL declare supported existing Jobs schemas separately from startup migration behavior and SHALL NOT package any runner or enable owner execution. Artifact preparation SHALL NOT constitute independent rollback evidence.

#### Scenario: Compatibility baseline packaging
- **WHEN** Release A is built and packaged
- **THEN** checksummed metadata declares existing-schema range 1–2 and no startup migration, and the baseline contains no runner or forward migration entry point

### Requirement: Release packages the owner Jobs runner as a manual tool
Execution-capable releases SHALL package `bin/moto-job-runner`, its checksum, and explicit component metadata alongside `moto-workspace-operator`. Validation SHALL require a regular root-owned native-compatible executable and SHALL NOT add a runner service unit, PATH symlink, account, group, socket, or automatic activation.

#### Scenario: Owner runner is packaged and verified
- **WHEN** an execution-capable production release is packaged and validated
- **THEN** `bin/moto-job-runner` is executable, root-owned and service-user non-writable, covered by `SHA256SUMS`, declared as `job_runner` with `has_job_runner: true`, and passes native binary compatibility checks

#### Scenario: Missing or unsafe runner fails packaging without activation
- **WHEN** the runner is missing, a symlink, checksum-invalid, incompatible, or accompanied by an implicit service/PATH/activation asset
- **THEN** packaging or validation fails before release activation and no service, account, permission, or repository mutation occurs

#### Scenario: Rollback treats the runner as an optional manual component
- **WHEN** a compatible retained release without the owner runner is selected
- **THEN** deployment preserves Jobs data and existing services, makes owner-mediated execution unavailable, and does not create a replacement runner service or change the manual workspace operator

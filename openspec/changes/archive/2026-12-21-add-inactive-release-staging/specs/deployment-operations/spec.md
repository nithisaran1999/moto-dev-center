# Spec Delta

## ADDED Requirements

### Requirement: Explicit inactive release staging command
Deployment SHALL provide `deploy-production.sh stage --source-root DIR --release NAME` to validate a packaged source release and publish an inactive copy under the deployment releases directory. Actual staging SHALL require root; `--dry-run` SHALL be non-mutating. Staging MUST NOT activate the release or modify current release link, services, accounts, configuration, credentials, or databases.

#### Scenario: Valid packaged release stages without activation
- **WHEN** an operator runs staging as root with a valid packaged source release and unused release name
- **THEN** a root-owned validated copy is published in the deployment releases directory, the current release symlink and service/account/configuration/credential/database state remain unchanged, and activation is not performed

#### Scenario: Dry run validates without mutation
- **WHEN** staging runs with `--dry-run`
- **THEN** it performs validation and reports planned staging actions without creating directories, copying files, changing permissions, or modifying any active or persistent state

#### Scenario: Non-root actual staging is refused
- **WHEN** actual staging is invoked without root privileges outside the explicit non-root test-root mode
- **THEN** it exits non-zero before creating or changing release or production state

### Requirement: Staged release validation and atomic publication
Staging SHALL validate source and copied releases for safe names/paths, no symlink traversal or escapes, checksums, manifest metadata, permissions, required artifacts, and binary compatibility. It SHALL validate the staged copy before publishing it atomically without overwriting an existing release, and SHALL report success only after final validation.

#### Scenario: Validation failure leaves no published release
- **WHEN** checksum, manifest, permission, artifact, compatibility, symlink, path-escape, or staged-copy validation fails
- **THEN** staging exits non-zero, does not publish or overwrite a release directory, and removes only staging artifacts owned by the failed transaction

#### Scenario: Existing destination or concurrent staging cannot overwrite
- **WHEN** the destination release already exists or two staging operations target the same release name concurrently
- **THEN** at most one operation publishes the release and every other attempt fails without overwriting or modifying the published or pre-existing release

#### Scenario: Inactive publication preserves production state
- **WHEN** staging succeeds
- **THEN** the current release reference, service enablement/activity, accounts, environment/unit configuration, credentials, databases, and unrelated state remain unchanged

### Requirement: Inactive release staging regression fixtures
Automated deployment tests SHALL use temporary roots and packaged fixture releases without real systemd, sudo, network, credentials, or production paths. They SHALL cover successful staging, checksum failure, existing destination refusal, unsafe paths/symlinks, concurrent attempts, cleanup of transaction-owned staging artifacts, dry-run behavior, and unchanged production state.

#### Scenario: Fixture suite verifies staging safety
- **WHEN** deployment fixture tests exercise inactive staging
- **THEN** they verify all validation, collision, concurrency, cleanup, dry-run, and preservation cases using isolated temporary fixtures

#### Scenario: Fixture tests do not claim native deployment verification
- **WHEN** repository quality gates run inactive staging tests
- **THEN** they perform no host deployment, sudo action, credential access, production modification, or native maintenance-window drill

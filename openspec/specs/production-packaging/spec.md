# production-packaging Specification

## Purpose

Defines versioned, root-owned production releases of the existing Rust binaries and static SvelteKit SPA, same-origin SPA/API serving, host binary-compatibility verification, and rollback for the native Arch host.

## Requirements

### Requirement: Versioned root-owned releases
Production releases SHALL be installed as versioned directories containing the release binaries, static SPA assets, and a machine-readable release manifest under a root-owned deployment location. Release files SHALL be owned by root and not writable by service users, and an atomically switchable current-release reference SHALL select the active version.

#### Scenario: Release installs with protected ownership
- **WHEN** an operator installs a production release
- **THEN** binaries, assets, manifest, and release directories are root-owned, service users cannot modify them, and the active release is selected through the current-release reference

#### Scenario: Existing release remains until explicitly pruned
- **WHEN** a new release is installed
- **THEN** the previous release remains present for rollback unless an operator explicitly prunes it

### Requirement: Same-origin static SPA and API serving
The production API process SHALL serve both `/api` endpoints and the built static SPA from one origin, returning SPA `index.html` for client-side routes while preserving API routing and unknown `/api` errors. Production serving SHALL require no Node.js runtime and SHALL NOT serve repository files or files outside the configured static release directory.

#### Scenario: SPA and API share an origin
- **WHEN** a client requests a dashboard route and an `/api/health` request from the production service origin
- **THEN** the dashboard route returns the static SPA and the API request returns the backend JSON response on the same origin

#### Scenario: Client-side route falls back to SPA shell
- **WHEN** a client requests a client-side route that has no corresponding static file
- **THEN** the service returns the SPA `index.html` without exposing files outside the release asset directory

#### Scenario: Unknown API route is not masked by SPA fallback
- **WHEN** a client requests an unknown `/api` path
- **THEN** the service returns an API error rather than the SPA `index.html`

### Requirement: Host binary compatibility verification
A production release SHALL verify that the packaged API, collector, and workspace publisher executables match the native Arch host architecture and required runtime libraries before installation. Incompatible releases SHALL be rejected before service files or the active release reference change.

#### Scenario: DevContainer-built binary is compatible
- **WHEN** release verification confirms architecture and required runtime libraries are satisfied on the Arch host for API, collector, and workspace publisher
- **THEN** the release records the verification result and is eligible for installation

#### Scenario: Incompatible binary is rejected
- **WHEN** any packaged binary requires an unavailable architecture, library, or symbol version on the host
- **THEN** installation fails with a clear compatibility diagnostic before changing the active release or running services

### Requirement: Release rollback
The deployment tooling SHALL support switching back to a previously installed compatible release and restarting the services without deleting newer or older releases or touching repositories and DevContainers.

#### Scenario: Rollback to previous release
- **WHEN** an operator rolls back to a retained release
- **THEN** the current-release reference is atomically switched and the services restart using the retained binaries and assets

#### Scenario: Rollback with missing release fails safely
- **WHEN** an operator requests rollback to a version that is not installed or is incompatible
- **THEN** the command fails clearly and leaves the currently active release and running services unchanged

### Requirement: Release packages workspace publisher
Versioned production releases SHALL package `bin/moto-workspace-publisher` alongside the API and collector binaries, include it in release checksums and machine-readable release metadata, keep it root-owned and non-writable by service users, and reject packaging when the publisher binary is missing, a symlink, or incompatible with the native host.

#### Scenario: Publisher binary is packaged and checksummed
- **WHEN** an operator packages a new production release
- **THEN** the release contains a root-owned executable `bin/moto-workspace-publisher`, its checksum is included in `SHA256SUMS`, and release validation verifies its compatibility

#### Scenario: Missing or incompatible publisher rejects packaging
- **WHEN** the publisher binary is missing, is a symlink, or fails host compatibility verification
- **THEN** packaging or validation fails clearly before activating or replacing the release

### Requirement: Safe rollback across publisher and legacy releases
Rollback SHALL support both retained releases containing the publisher binary and retained legacy system-monitoring-only releases without the publisher. Rollback to a release containing the publisher SHALL switch and restart the API, collector, and publisher services; rollback to a legacy release SHALL safely stop/disable the publisher service and preserve isolated system monitoring without claiming live workspace metadata.

#### Scenario: Rollback to release with publisher
- **WHEN** an operator rolls back to a retained compatible release that contains the publisher binary
- **THEN** the active release switches atomically and all three service units restart using that release's binaries and assets

#### Scenario: Rollback to legacy release without publisher
- **WHEN** an operator rolls back to a retained compatible legacy release that lacks the publisher binary
- **THEN** the publisher service is safely stopped and disabled, the API and collector run from the legacy release with direct workspace sources unconfigured, and status reports workspace metadata unavailable/disabled rather than failing services

#### Scenario: Rollback validation failure leaves active release unchanged
- **WHEN** the requested rollback release is missing, incompatible, or cannot support the configured service mode safely
- **THEN** rollback fails clearly and leaves the active release and running services unchanged

### Requirement: Release packages Docker metadata publisher
Versioned production releases SHALL package `bin/moto-docker-publisher` alongside the API, collector, and workspace publisher binaries, include it in release checksums and machine-readable release metadata, keep it root-owned and non-writable by service users, and reject packaging when the binary is missing, a symlink, or incompatible with the native host.

#### Scenario: Docker publisher binary is packaged and checksummed
- **WHEN** an operator packages a new production release
- **THEN** the release contains a root-owned executable `bin/moto-docker-publisher`, its checksum is included in `SHA256SUMS`, and release validation verifies its native host compatibility

#### Scenario: Missing or incompatible Docker publisher rejects packaging
- **WHEN** the Docker publisher binary is missing, is a symlink, or fails host compatibility verification
- **THEN** packaging or validation fails clearly before activating or replacing the release

### Requirement: Safe rollback across Docker publisher releases
Rollback SHALL support retained releases containing the Docker metadata publisher and retained legacy releases without it. Rollback to a release with the Docker publisher SHALL validate and switch it together with the other packaged binaries and restart applicable services; rollback to a release without it SHALL safely stop/disable the Docker publisher and preserve isolated system and workspace monitoring while Docker reports disabled/unavailable.

#### Scenario: Rollback to release with Docker publisher
- **WHEN** an operator rolls back to a retained compatible release that contains the Docker metadata publisher
- **THEN** the active release switches atomically, the Docker publisher binary is validated, and impacted services restart according to the release capability without changing host Docker configuration

#### Scenario: Rollback to release without Docker publisher
- **WHEN** an operator rolls back to a retained compatible release that lacks the Docker metadata publisher binary
- **THEN** the Docker publisher service is stopped and disabled, API/collector/workspace publisher remain safe, and collector Docker monitoring reports disabled or unavailable without socket access

#### Scenario: Docker rollback validation failure leaves active release unchanged
- **WHEN** the requested rollback release is missing, incompatible, or cannot support the configured Docker monitoring mode safely
- **THEN** rollback fails clearly and leaves the active release, running services, and Docker isolation state unchanged

### Requirement: Release packages AI usage publisher
Versioned production releases SHALL package `bin/moto-ai-usage-publisher` alongside the API, collector, workspace publisher, and Docker publisher binaries, include it in `SHA256SUMS` and machine-readable release metadata/manifest component metadata, keep it root-owned and non-writable by service users, and reject packaging or validation when the binary is missing, a symlink, checksum-invalid, or incompatible with the native host.

#### Scenario: AI usage publisher binary is packaged and verified
- **WHEN** an operator packages a production release
- **THEN** the release contains a root-owned executable `bin/moto-ai-usage-publisher` with checksum and compatibility metadata and validation verifies its native host compatibility

#### Scenario: Missing or incompatible AI usage publisher rejects packaging
- **WHEN** the AI usage publisher binary is missing, a symlink, fails checksum, or requires unavailable host architecture/libraries
- **THEN** packaging or validation fails clearly before activating or replacing a release

### Requirement: Safe rollback across AI usage publisher capability levels
Rollback SHALL support retained releases containing the AI usage publisher and retained releases without it. Rollback to a release containing the publisher SHALL validate and switch it with the other binaries and restart applicable services; rollback to a release without it SHALL stop/disable the AI usage publisher while preserving existing API/collector/workspace/Docker services, stored AI usage state, and credentials.

#### Scenario: Rollback to release with AI usage publisher
- **WHEN** an operator rolls back to a retained compatible release containing `moto-ai-usage-publisher`
- **THEN** the active release switches atomically and the AI usage publisher and other impacted services restart with compatible binaries

#### Scenario: Rollback to release without AI usage publisher
- **WHEN** an operator rolls back to a retained compatible release lacking `moto-ai-usage-publisher`
- **THEN** the AI usage service is safely stopped/disabled, existing monitoring services remain functional, and usage reports unavailable/disabled without deleting state or credentials

#### Scenario: Rollback validation failure leaves active deployment unchanged
- **WHEN** the requested rollback release is missing, incompatible, checksum-invalid, or cannot reconcile configured AI usage safely
- **THEN** rollback fails clearly and leaves the active release, running services, and AI usage isolation state unchanged

### Requirement: Task data preservation across release switches and rollback
Releases SHALL NOT contain task databases or writable task state; persistence SHALL live outside releases. Switching or rolling back releases MUST NOT modify, replace, or delete task data. Legacy rollback SHALL preserve the database while task functionality is absent/unavailable; task-capable rollback SHALL use preserved data; validation failure SHALL leave active release, services, and database unchanged.

#### Scenario: Legacy rollback preserves task data
- **WHEN** an operator rolls back from a task-capable release to a retained release without task support
- **THEN** the task database remains byte-for-byte present in its state directory, no migration or deletion occurs, and the legacy deployment does not claim task data was reset

#### Scenario: Rollback between task-capable releases keeps tasks available
- **WHEN** an operator rolls back to a retained compatible task-capable release
- **THEN** the release switches atomically and the preserved task database remains available with its existing tasks and schema state

#### Scenario: Incompatible rollback fails safely
- **WHEN** rollback validation rejects a target release because of compatibility, checksum, or deployment configuration
- **THEN** the active release, running services, and task database remain unchanged and task data is not migrated or deleted

### Requirement: Releases never enable task access implicitly
Versioned release content SHALL NOT include task enablement configuration, trusted origins, task database files, or task state directories. Installing or switching releases MUST NOT turn task access on; task access remains disabled unless an operator has explicitly activated the current deployment, and rollback to a release without task support leaves task access unavailable while preserving data.

#### Scenario: Install and legacy rollback do not enable tasks
- **WHEN** a release is installed or rolled back to a legacy release without an explicit prior task activation
- **THEN** task access remains disabled, no task state-directory write grant is added by the release content, and existing task data remains untouched

#### Scenario: Explicit activation is deployment-owned
- **WHEN** a task-capable release is installed while production defaults remain disabled
- **THEN** task enablement, canonical origin configuration, and state-directory write access come only from reviewed deployment-owned environment/unit configuration rather than release assets or upgrade defaults

### Requirement: Job schema version in release manifests
Packaging SHALL derive `job_schema_version` in `release.json` as a positive integer from the supported Jobs database schema version constant in the packaged source checkout, include `release.json` in `SHA256SUMS`, and fail closed when the source constant is missing, non-integer, non-positive, or ambiguous. Existing retained release manifests lacking `job_schema_version` MUST NOT be modified or invalidated by packaging newer releases.

#### Scenario: Packaged release declares jobs schema support
- **WHEN** `deploy/scripts/package-release.sh` packages a release from a source checkout with a valid Jobs `SCHEMA_VERSION` constant
- **THEN** `release.json` contains `job_schema_version` matching that constant as a positive integer, `SHA256SUMS` covers `release.json`, and retained releases remain unchanged

#### Scenario: Missing or malformed schema source fails packaging
- **WHEN** the source checkout lacks a decidable Jobs schema version constant or yields a non-positive/non-integer value
- **THEN** packaging exits non-zero before publishing a release and no release manifest or checksum file is written

### Requirement: Job schema manifest metadata validation
Release validation during packaging, staging, install, upgrade, and rollback SHALL require `job_schema_version` to be a single well-formed positive integer in newly packaged or staged job-capable releases and SHALL reject missing, duplicated, string-encoded, non-positive, or malformed declarations. Legacy retained releases without the field remain valid only when deployment schema guards confirm no incompatible live Jobs database exists.

#### Scenario: Malformed job schema metadata is rejected before activation
- **WHEN** a packaged or staged release manifest has a missing, duplicate, string, zero, negative, or non-numeric `job_schema_version` value
- **THEN** release validation fails closed before publication, release switch, or service change and reports only sanitized metadata details

#### Scenario: Legacy release without job schema metadata remains readable
- **WHEN** validation inspects a retained release created before `job_schema_version` existed and no live Jobs database requires a compatibility decision
- **THEN** the release remains valid for staging, install, upgrade, and rollback without editing its retained manifest or checksums

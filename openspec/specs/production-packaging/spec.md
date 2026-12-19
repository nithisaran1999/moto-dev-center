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
A production release SHALL verify that the packaged API and collector executables match the native Arch host architecture and required runtime libraries before installation. An incompatible release SHALL be rejected before service files or the active release reference change.

#### Scenario: DevContainer-built binary is compatible
- **WHEN** release verification confirms architecture and required runtime libraries are satisfied on the Arch host
- **THEN** the release records the verification result and is eligible for installation

#### Scenario: Incompatible binary is rejected
- **WHEN** a binary requires an unavailable architecture, library, or symbol version on the host
- **THEN** installation fails with a clear compatibility diagnostic before changing the active release or running services

### Requirement: Release rollback
The deployment tooling SHALL support switching back to a previously installed compatible release and restarting the services without deleting newer or older releases or touching repositories and DevContainers.

#### Scenario: Rollback to previous release
- **WHEN** an operator rolls back to a retained release
- **THEN** the current-release reference is atomically switched and the services restart using the retained binaries and assets

#### Scenario: Rollback with missing release fails safely
- **WHEN** an operator requests rollback to a version that is not installed or is incompatible
- **THEN** the command fails clearly and leaves the currently active release and running services unchanged

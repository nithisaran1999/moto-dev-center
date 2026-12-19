# Spec Delta

## MODIFIED Requirements

### Requirement: Host binary compatibility verification
A production release SHALL verify that the packaged API, collector, and workspace publisher executables match the native Arch host architecture and required runtime libraries before installation. Incompatible releases SHALL be rejected before service files or the active release reference change.

#### Scenario: DevContainer-built binary is compatible
- **WHEN** release verification confirms architecture and required runtime libraries are satisfied on the Arch host for API, collector, and workspace publisher
- **THEN** the release records the verification result and is eligible for installation

#### Scenario: Incompatible binary is rejected
- **WHEN** any packaged binary requires an unavailable architecture, library, or symbol version on the host
- **THEN** installation fails with a clear compatibility diagnostic before changing the active release or running services

## ADDED Requirements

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

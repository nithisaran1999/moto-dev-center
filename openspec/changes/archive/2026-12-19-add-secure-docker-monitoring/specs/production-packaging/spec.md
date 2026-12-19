# Spec Delta

## ADDED Requirements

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

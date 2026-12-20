# Spec Delta

## ADDED Requirements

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

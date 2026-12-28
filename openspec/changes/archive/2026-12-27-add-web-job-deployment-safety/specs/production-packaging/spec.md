# Spec Delta

## ADDED Requirements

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

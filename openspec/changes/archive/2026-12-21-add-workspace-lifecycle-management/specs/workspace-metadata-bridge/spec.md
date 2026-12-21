# Spec Delta

## ADDED Requirements

### Requirement: Strict additive lifecycle validation in bridge snapshots
The bridge reader SHALL accept schema-v1 snapshots with or without optional worktree lifecycle metadata, validate any present lifecycle fields for schema-bounded enums, counts, branch/ref names, timestamps, and sanitized reason length/control characters, and reject malformed, unknown-field, or oversized lifecycle structures as unavailable rather than empty. Validation MUST NOT relax existing file/directory/ownership/mode/hard-link/size/schema checks or publisher/collector isolation.

#### Scenario: Valid lifecycle metadata crosses bridge unchanged
- **WHEN** a schema-v1 publisher snapshot contains valid optional lifecycle metadata
- **THEN** the collector accepts the snapshot and preserves lifecycle fields, provenance, and domain status without altering them

#### Scenario: Legacy snapshot without lifecycle fields is accepted
- **WHEN** a schema-v1 publisher snapshot lacks optional lifecycle fields
- **THEN** the bridge accepts it and downstream lifecycle assessment reports unknown lifecycle state with an explicit missing-metadata reason

#### Scenario: Malformed lifecycle metadata fails closed
- **WHEN** lifecycle metadata contains an invalid enum, out-of-range count, control characters, overlong branch/reason text, unexpected fields, or exceeds bridge/snapshot bounds
- **THEN** the bridge rejects the snapshot as unavailable with a sanitized error and never exposes partial or fabricated lifecycle states

#### Scenario: Bridge isolation remains unchanged
- **WHEN** lifecycle-capable bridge validation runs
- **THEN** no new path, permission, network, shell, repository, or task-storage access is added and existing rejected-path and unsafe-file behavior remains unchanged

### Requirement: Bridge lifecycle compatibility tests
Bridge and collector tests SHALL cover legacy snapshots without lifecycle fields, valid extended schema-v1 snapshots, malformed/unknown-field lifecycle rejection, oversized/truncated snapshots, and isolation fixtures using temporary bridge directories and mock collector protocol responses.

#### Scenario: Bridge lifecycle fixture matrix passes
- **WHEN** bridge/collector lifecycle tests run
- **THEN** they verify backward compatibility, strict fail-closed rejection, provenance/domain preservation, and unchanged isolation without reading production bridge files

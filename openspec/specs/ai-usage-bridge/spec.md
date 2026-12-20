# ai-usage-bridge Specification

## Purpose

Defines the dedicated restricted AI usage metadata bridge `/run/moto-dev-center-ai-usage/`, its strict snapshot validation and sanitized metadata-only boundary, and collector read-only consumption without credentials or raw provider/Pi data.

## Requirements

### Requirement: Dedicated AI usage bridge directory and group
Production SHALL use a dedicated bridge directory `/run/moto-dev-center-ai-usage/` outside `/home`, owned by the AI usage publisher user and dedicated group `moto-dev-center-ai-usage` with mode `0750`; snapshot files SHALL be regular non-symlink `0640` files in that group. The publisher SHALL be the only writer, the collector SHALL have read-only group access only when configured, and the directory/group SHALL be distinct from workspace, Docker, agent-status, and collector socket bridges.

#### Scenario: Production permissions are restrictive
- **WHEN** the AI usage publisher and collector run in production
- **THEN** the bridge directory is a non-symlink `0750` directory, snapshots are `0640`, and the collector can read but not create, modify, delete, chmod, or replace bridge files

#### Scenario: Development owner-only mode remains restricted
- **WHEN** no production group is configured
- **THEN** the bridge accepts only a real owner-only `0700` directory and owner-only `0600` snapshot files

#### Scenario: Bridge groups stay separate
- **WHEN** deployment validates service groups and collector paths
- **THEN** `moto-dev-center-ai-usage` differs from workspace, Docker, agent, and socket groups and grants the collector access only to `/run/moto-dev-center-ai-usage/`

### Requirement: Strict sanitized bridge snapshot validation
The bridge snapshot SHALL use strict schema versioning with unknown-field rejection, bounded values/timestamps, and independent per-scope/provider status/freshness/error/truncation metadata. It MUST contain only sanitized subscription limits, account aggregates, local usage aggregates, and integration status, with no credentials, raw responses, transcripts, or member PII.

#### Scenario: Valid snapshot is accepted
- **WHEN** the publisher atomically publishes a schema-valid snapshot with allowlisted scope/provider metadata
- **THEN** the collector validates and returns the sanitized snapshot with preserved host/container provenance and independent freshness states

#### Scenario: Malformed or unsafe snapshot is rejected
- **WHEN** the snapshot file is missing, a symlink, hard-linked, wrong mode/owner/group, oversized, malformed JSON, unsupported schema version, missing required fields, contains unknown fields, or has invalid timestamps/bounds
- **THEN** the collector reports AI usage unavailable with a sanitized reason and no fabricated empty or zero data

#### Scenario: Private content and credentials are excluded
- **WHEN** synthetic provider credentials, member emails, prompts, or auth files exist in the publisher environment
- **THEN** no such fields appear in the bridge snapshot or collector responses

#### Scenario: Concurrent replacement is safe
- **WHEN** the publisher atomically replaces the snapshot while the collector reads it
- **THEN** the collector obtains either a complete valid old/new snapshot or a sanitized unavailable result without partial reads or panics

### Requirement: Collector consumes only sanitized bridge metadata
The collector SHALL read AI usage only from the explicitly configured dedicated AI usage bridge directory and its fixed snapshot file. It MUST NOT read provider credential files, isolated Codex home/auth files, raw provider API responses, raw Pi usage/session directories, home directories, or transcripts; deployment MUST NOT grant those paths to the collector.

#### Scenario: Collector has no raw input or credential access
- **WHEN** the production collector serves `get_ai_usage`
- **THEN** it accesses only the validated bridge snapshot and has no mount, group, or filesystem path to provider credentials, isolated Codex auth, raw provider/Pi directories, or home directories

#### Scenario: Missing or disabled integration is truthful
- **WHEN** the publisher reports a provider disabled, unsupported, unavailable, or stale
- **THEN** the collector preserves that explicit provider/scope state and does not convert it into zero usage or limits

#### Scenario: Collector failure isolation
- **WHEN** the AI usage bridge snapshot is missing, malformed, or unavailable
- **THEN** host system, workspace metadata, Docker metadata, project, agent, and OpenSpec requests continue serving independently

### Requirement: Bridge compatibility and rollback behavior
The dedicated bridge SHALL remain independent from workspace metadata schema-v1 `snapshot.json` and Docker metadata snapshots. Older collectors that ignore the dedicated directory/file SHALL remain compatible; new collectors SHALL report AI usage unavailable when an older release lacks the new publisher/bridge; rollback to releases without the AI usage publisher SHALL preserve existing services and stored publisher state.

#### Scenario: Existing bridge snapshots remain unchanged
- **WHEN** the AI usage publisher publishes its dedicated snapshot
- **THEN** workspace `snapshot.json` schema v1 and Docker bridge snapshot contracts and consumers remain unchanged

#### Scenario: New collector with old publisher reports unavailable
- **WHEN** a new collector is configured for the AI usage bridge but the snapshot is absent because only older services run
- **THEN** AI usage reports unavailable rather than disabled-with-zero or fabricated data

#### Scenario: Rollback preserves state and existing integrations
- **WHEN** deployment rolls back to a release without the AI usage publisher binary/unit
- **THEN** the AI usage service is safely stopped/disabled, existing workspace/Docker/system/Pi integrations remain functional, and persistent AI usage state is preserved

#### Scenario: Disabled marker is distinguishable
- **WHEN** the publisher runs with all provider/local inputs disabled
- **THEN** it publishes an explicit disabled state that the collector reports as disabled rather than unavailable or zero

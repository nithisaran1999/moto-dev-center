# ai-usage-publisher Specification

## Purpose

Defines the dedicated unprivileged AI Usage Publisher executable and service that runs independent opt-in provider adapters, owns provider credentials and persistent SQLite history, and atomically publishes sanitized scope-separated metadata for the collection bridge.

## Requirements

### Requirement: Dedicated AI Usage Publisher service
The system SHALL provide a dedicated `moto-ai-usage-publisher` executable running as an unprivileged service identity separate from root, the API, collector, workspace publisher, and Docker publisher. It SHALL own provider adapters, credential access, persistent SQLite state, and publication of the dedicated AI usage bridge snapshot without proxying arbitrary provider/network operations or altering existing workspace, Docker, Pi status, or collector services.

#### Scenario: Publisher runs independently
- **WHEN** the dedicated AI usage publisher is enabled in production
- **THEN** it runs under its dedicated non-root service identity and exposes no generic HTTP/RPC provider proxy or socket

#### Scenario: Existing services are preserved
- **WHEN** the AI usage publisher runs or is stopped
- **THEN** workspace metadata publisher/bridge, Docker publisher/bridge, Pi lifecycle status, collector, and API contracts continue operating independently

#### Scenario: Disabled by default
- **WHEN** no provider adapters or local usage input are explicitly configured
- **THEN** the publisher performs no provider network requests, reads no credentials, publishes an explicit disabled/unavailable state, and remains safe on a default installation

### Requirement: Explicit per-provider configuration and validation
The publisher SHALL require explicit per-provider enablement (`opencode_go`, `chatgpt_codex`) and explicit local Pi input configuration. Configuration SHALL validate absolute paths, owner-only state/input directories, bounded polling intervals, backoff/timeout/response-size limits, retention days, and credential references before any provider request or store mutation; invalid configuration SHALL fail closed with sanitized diagnostics.

#### Scenario: Provider opt-in is independent
- **WHEN** OpenCode is enabled and ChatGPT/Codex is disabled
- **THEN** only the OpenCode adapter polls; the ChatGPT/Codex integration reports disabled and makes no Codex/app-server or credential access

#### Scenario: Invalid configuration fails closed
- **WHEN** a configured input/state/credential path is unsafe, missing, relative, symlinked, or has invalid ownership/permissions or bounds
- **THEN** the publisher reports validation failure without reading credentials, making provider requests, or publishing fabricated data

#### Scenario: Retention and intervals are bounded
- **WHEN** retention days, polling intervals, timeouts, retry counts, or response-size bounds are outside documented ranges
- **THEN** startup/config validation rejects the values clearly before changing persistent state or bridge snapshots

### Requirement: Bounded polling, backoff, and rate-limit handling
Each provider adapter SHALL poll on its own configured bounded interval without overlapping cycles, enforce bounded request timeouts/response sizes/retry counts, use bounded exponential backoff with jitter on transient errors and HTTP 429 (honoring Retry-After when present), and record independent last-attempt/last-success timestamps, freshness, and sanitized error/unavailable states.

#### Scenario: One provider failure does not block another
- **WHEN** the OpenCode API is rate-limited or unavailable while the ChatGPT/Codex adapter succeeds
- **THEN** OpenCode reports its own backoff/error/freshness state and ChatGPT/Codex retains fresh data and publication

#### Scenario: Slow cycle does not overlap
- **WHEN** a provider poll exceeds its interval
- **THEN** the adapter does not start a concurrent overlapping polling cycle for that provider

#### Scenario: Rate limit backs off safely
- **WHEN** a provider returns HTTP 429 with or without Retry-After
- **THEN** the adapter waits for Retry-After when valid or bounded exponential backoff with jitter and records a sanitized rate-limit state

### Requirement: Durable owner-only SQLite storage
The publisher SHALL persist scope-separated usage metadata in an owner-only SQLite database (directory `0700`, database/auxiliary files `0600`) with explicit schema versioning/migrations, deduplication, retention pruning, and durability across publisher restarts and host reboots. The store MUST NOT contain prompts, responses, summaries, tool arguments, transcripts, member emails/names, raw provider payloads, or provider credentials.

#### Scenario: State survives restart and reboot
- **WHEN** the publisher restarts or the host reboots with its persistent state directory intact
- **THEN** stored scope metadata, idempotency keys, import coverage, and retention configuration resume without duplicate accounting

#### Scenario: Unsupported schema fails closed
- **WHEN** the SQLite store has a newer/unsupported schema version or cannot be opened safely
- **THEN** the publisher reports usage unavailable without deleting or downgrading the store or publishing empty zeros

#### Scenario: Private content and credentials are excluded
- **WHEN** provider responses or Pi usage events are ingested
- **THEN** persisted rows contain only allowlisted usage/limit metadata and no provider tokens, auth files, prompts, responses, transcripts, tool data, or member PII

### Requirement: Idempotent historical imports and updated aggregates
The publisher SHALL support bounded historical imports for documented provider ranges and SHALL upsert daily aggregates by provider/scope/day dimensions so updated daily totals replace prior values for that key. Repeated imports, overlapping ranges, retries, and restarts MUST NOT double count tokens, requests, limits, or costs.

#### Scenario: Overlapping imports replace daily totals
- **WHEN** a 30d import overlaps a previously stored 7d import and updates a day's totals
- **THEN** the affected day/dimension aggregates reflect the latest provider totals rather than the sum of both imports

#### Scenario: Re-import is idempotent
- **WHEN** the same export range is fetched again after a retry or restart
- **THEN** stored aggregates and API/UI totals remain unchanged except for genuinely updated provider values

#### Scenario: Historical range limits are enforced
- **WHEN** a provider supports only specific historical ranges or returns no rows for a day
- **THEN** only supported ranges are requested and missing days remain absent/unavailable rather than fabricated zero usage

### Requirement: Credential isolation and secret redaction
The publisher SHALL own provider credentials in dedicated restricted storage or systemd-provided credentials and SHALL NOT expose them to collector, API, frontend, workspace/Docker publishers, bridge snapshots, logs, or persisted usage records. Logs and errors SHALL contain only bounded counts, provider names, states, truncation, and sanitized error categories without raw payloads, headers, tokens, cookies, auth files, or member PII.

#### Scenario: Credentials never cross the bridge
- **WHEN** any snapshot, API response, error, or log is produced
- **THEN** it contains no provider API keys, bearer tokens, cookies, ChatGPT tokens, Codex auth files, or credential file paths

#### Scenario: Dedicated credential source is used
- **WHEN** the publisher reads OpenCode or ChatGPT/Codex credentials
- **THEN** it uses only the explicitly configured dedicated credential/isolated Codex home/systemd credential and does not reuse or copy shared Pi/Codex configuration directories

#### Scenario: Sanitized provider errors are reported
- **WHEN** a provider request or Codex app-server call fails
- **THEN** stored/logged/API errors are stable sanitized categories or bounded messages without secrets or raw response payloads

### Requirement: Systemd runtime credential delivery
Production OpenCode credentials SHALL load via systemd `LoadCredential` from a root-owned `0700` source directory. The publisher SHALL read only credential ID `opencode-api-key` from `$CREDENTIALS_DIRECTORY`, validate runtime layout/content, fail closed without fallback, and allow absolute paths only as explicit dev fixtures when no runtime credential directory is present.

#### Scenario: Runtime credential layout is validated
- **WHEN** systemd starts the publisher with `CREDENTIALS_DIRECTORY` containing `opencode-api-key`
- **THEN** the publisher accepts only service-readable non-symlink credentials with safe owner/mode/size and reports a sanitized error when missing or invalid

#### Scenario: No source-path fallback
- **WHEN** a credential ID is configured but the runtime credential is missing, unsafe, or the runtime directory is unavailable
- **THEN** the publisher fails closed and never reads the root-only source path or an absolute fixture path

### Requirement: Atomic bounded sanitized bridge publication
The publisher SHALL atomically publish a strict schema-versioned snapshot to the dedicated `/run/moto-dev-center-ai-usage/` bridge directory using same-directory temp file, restrictive permissions, fsync, and rename. It SHALL enforce a configured maximum size with deterministic oldest-history trimming/partial flags, publish explicit disabled/unavailable provider states without fabricating zeros, and preserve the previous valid snapshot on failed replacement.

#### Scenario: Atomic snapshot replacement
- **WHEN** the publisher replaces its bridge snapshot while collector reads concurrently
- **THEN** readers observe a complete valid old/new snapshot or a sanitized unavailable result, never a partial file

#### Scenario: Oversized snapshot is bounded truthfully
- **WHEN** encoded provider/scope history exceeds the configured snapshot bound
- **THEN** oldest non-limit history is trimmed deterministically and marked truncated/partial rather than publishing invalid or oversized JSON

#### Scenario: Failed provider keeps independent state
- **WHEN** one provider fails while another succeeds during a cycle
- **THEN** the snapshot preserves successful provider data and explicit sanitized freshness/error state for the failed provider without zero-filling or failing the whole publication

### Requirement: AI Usage Publisher fixture and contract tests
Automated tests SHALL use synthetic mock HTTP servers, mock Codex app-server stdio JSON-RPC fixtures, temporary owner-only state/input/bridge directories, and synthetic CSV/JRPC payloads to verify provider contracts, auth/redaction, rate limits/backoff, idempotent imports/updated aggregates, SQLite persistence/retention/migrations, scope separation, bridge publication/trimming, isolation, and failure/recovery without real credentials, live accounts, or host services.

#### Scenario: Synthetic provider adapter suite runs
- **WHEN** the publisher test suite runs
- **THEN** it verifies OpenCode and ChatGPT/Codex parsing/errors/limits/idempotency/redaction and persistence/publication using only local fixtures and temporary directories

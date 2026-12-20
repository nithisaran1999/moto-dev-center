# ai-usage-monitoring Specification

## Purpose

Defines the opt-in Pi local usage metadata scope with project/worktree/session attribution, canonical token/cost/request accounting, deterministic deduplication, privacy boundaries, and truthful historical local usage semantics separate from provider account usage.

## Requirements

### Requirement: Opt-in Pi local usage metadata capture
The tracked project-scoped Pi extension SHALL capture local usage events only when `MOTO_AI_USAGE_DIR` explicitly names a valid restricted directory. Unset or blank configuration SHALL leave local usage capture inert without affecting Pi or lifecycle status reporting, and capture MUST NOT backfill prior sessions or read existing session entries.

#### Scenario: Local usage disabled by default
- **WHEN** Pi starts in a project without `MOTO_AI_USAGE_DIR` configured
- **THEN** no local usage files are written and Pi behavior and lifecycle status reporting are unaffected

#### Scenario: Local usage enabled independently
- **WHEN** Pi starts in a trusted project with a valid local usage directory and without a lifecycle status directory
- **THEN** new local usage events are written only for that workspace and lifecycle behavior remains independent

#### Scenario: No historical backfill
- **WHEN** Pi resumes an existing session after local usage monitoring is enabled
- **THEN** only usage emitted by new events after opt-in is captured and prior session entries are not scanned

### Requirement: Verified Pi usage metadata sources
Local usage capture SHALL use only documented Pi 1.10.0 extension event payloads verified to carry finalized usage metadata: `turn_end` for assistant responses and paired tool-result usage, `session_compact` for compaction summary usage, and `session_tree` for branch summary usage. The extension MUST NOT read session JSONL files, session entry lists, provider stream payloads, or infer usage from conversation content.

#### Scenario: Assistant and tool-result usage captured from turn events
- **WHEN** Pi emits `turn_end` with a finalized assistant message and paired tool results carrying usage
- **THEN** one deduplicated local usage record is emitted for the assistant response and one for each paired tool result with usage

#### Scenario: Summary usage captured from compact or tree events
- **WHEN** Pi emits `session_compact` or `session_tree` with a summary entry containing usage
- **THEN** one deduplicated local usage record is emitted for that summary entry

#### Scenario: Unavailable event surface is not bypassed
- **WHEN** Pi performs cache warming or records extension-only usage not exposed by verified extension events
- **THEN** the system does not read session files or transcripts to recover it and reports local usage as limited to monitored captured sources

### Requirement: Minimal metadata and privacy exclusion
Each local usage event SHALL contain only a versioned schema with opaque event identifier, timestamps, canonical workspace path, source kind, provider/model when attributable, token counters, model request count, and cost amount/basis. The extension MUST NOT read, collect, log, forward, or publish prompts, responses, summaries, content blocks, tool arguments/results, transcripts, API keys, credentials, environment secrets, or session JSONL data.

#### Scenario: Record contains only allowlisted usage fields
- **WHEN** the extension writes a local usage event
- **THEN** the JSON object contains only allowlisted schema fields and no prompt, response, summary, tool, transcript, credential, or session-file content

#### Scenario: Event payload content is ignored
- **WHEN** Pi emits usage-bearing events whose messages also contain prompts, responses, thinking blocks, and tool calls
- **THEN** the extension extracts only allowlisted usage, identity, workspace, and timing fields and never persists or forwards content fields

#### Scenario: Credentials and auth files are not inspected
- **WHEN** the extension processes usage events for any provider or model
- **THEN** it does not read credential files, API keys, environment secrets, auth files, or provider billing data

### Requirement: Restricted local usage input directory
The extension SHALL write only into an explicitly configured existing real directory owned by the current user, outside `/srv/pi`, repository, and configured project roots. Default mode MUST be owner-only `0700`/`0600`; explicit production group mode MAY allow restricted publisher access, while refusing symlinks, wrong ownership/group, directory creation, or subdirectories.

#### Scenario: Valid owner-only directory is accepted
- **WHEN** `MOTO_AI_USAGE_DIR` is an existing non-symlink directory owned by the Pi user with mode `0700`
- **THEN** local usage events are written as atomic `0600` regular files using safe hashed filenames derived from event identifiers

#### Scenario: Restricted production input group is accepted
- **WHEN** an explicit restricted production input group is configured and the manually provisioned directory has the expected owner/group/mode
- **THEN** atomic `0640` group-restricted event files are written without creating or repairing directories

#### Scenario: Unsafe directory is refused
- **WHEN** the configured directory is missing, relative, a symlink, inside the repository or `/srv/pi`, group/world accessible without explicit group mode, or owned by another user
- **THEN** no usage files are written and no directory or permission changes are made

#### Scenario: Bounded spool behavior
- **WHEN** the local usage directory exceeds its configured spool bounds or cannot be written safely
- **THEN** the extension skips new writes without crashing Pi or deleting unacknowledged events

### Requirement: Canonical token and cache accounting
Accounting SHALL use Pi's mutually exclusive `input`, `output`, `cacheRead`, and `cacheWrite` token counters as stored in each local record. Total tokens SHALL be their sum; `reasoning`/image subsets MUST NOT be added to output again, and `cacheWrite1h` MUST NOT be added to `cacheWrite`. Aggregated cache hit ratio SHALL be `cache_read / (input + cache_read + cache_write)` or null when the denominator is zero.

#### Scenario: Tokens are summed without double counting
- **WHEN** a local usage record reports input, output, cache-read, and cache-write tokens
- **THEN** totals use the sum of those four counters without adding reasoning or one-hour cache-write subsets again

#### Scenario: Cache hit ratio is derived from totals
- **WHEN** a bucket has input, cache-read, and cache-write totals with a positive prompt-side denominator
- **THEN** cache hit ratio is computed from the summed tokens rather than averaged per-record ratios

#### Scenario: Cache hit ratio unavailable for zero denominator
- **WHEN** a bucket has zero input, cache-read, and cache-write tokens
- **THEN** cache hit ratio is reported as null/unavailable rather than zero or fabricated

### Requirement: Estimated cost and local request-count semantics
Local costs SHALL be recorded from Pi's reported usage cost when finite and non-negative using integer nano-USD and basis `catalog_estimate` or `provider_reported`; missing/invalid cost SHALL be unavailable, never zero. Local costs are estimated or provider-reported API-equivalent costs, not actual subscription charges. Model request count SHALL be one per finalized assistant response and summary usage record and zero for aggregated tool-result usage.

#### Scenario: Cost basis is preserved
- **WHEN** a local usage record carries a valid cost with `totalFromProvider` true or absent
- **THEN** the record stores the converted amount with basis `provider_reported` or `catalog_estimate` respectively

#### Scenario: Missing cost is unavailable
- **WHEN** a local usage record has missing, non-finite, negative, or malformed cost
- **THEN** token usage is still recorded while cost is marked unavailable rather than zero

#### Scenario: Tool-result usage does not guess request counts
- **WHEN** a tool result carries aggregated nested model usage without a reliable request count
- **THEN** its tokens and cost are recorded with request count zero rather than inventing a count

### Requirement: Deterministic deduplication
Each local usage record SHALL have a deterministic opaque event identifier derived from session identity, source kind, and the persisted Pi entry identifier. Re-ingestion of the same identifier across spool scans, publisher restarts, and terminal/group input copies MUST NOT double count tokens, cost, or requests; conflicting payloads for an existing identifier SHALL keep the first valid record and ignore the conflict without failing publication.

#### Scenario: Duplicate local event is counted once
- **WHEN** the same local usage event is written twice or ingested again after a publisher restart
- **THEN** its tokens, cost, and request count are counted exactly once

#### Scenario: Conflicting duplicate does not overwrite state
- **WHEN** a second event uses an existing identifier with different usage values
- **THEN** the existing record remains unchanged and the conflicting record is skipped without double counting

### Requirement: Separate local and account accounting scopes
Locally observed Pi usage SHALL remain a project/session-attributed scope with a `local_pi`/local provenance marker, separate from provider-reported account/subscription scopes. API, bridge, and UI responses MUST NOT sum overlapping account-wide provider usage with local Pi usage and MUST label local project usage as locally observed and limited to opted-in participating projects.

#### Scenario: Local usage is labeled as locally observed
- **WHEN** Pi local usage rows are returned by the API/UI
- **THEN** they are identified as locally observed project/session usage with opt-in participation wording, never as provider account totals

#### Scenario: Account and local usage are not combined
- **WHEN** both provider account usage and local Pi usage exist
- **THEN** the system keeps them in separate sections/scopes and does not compute a combined total across them

#### Scenario: Participation scope is explicit
- **WHEN** only some projects run the opted-in Pi extension
- **THEN** reports describe local coverage as limited to participating projects and do not claim uninstrumented projects have zero usage

### Requirement: UTC histories and truthful local availability
Local usage histories SHALL be bucketed by UTC calendar day, with Monday-based ISO weeks and UTC calendar months. Local snapshots SHALL include monitoring start time and participating-project scope so an available local snapshot with no usage is distinguishable from disabled, unavailable, truncated, or non-participating data.

#### Scenario: UTC buckets aggregate deterministically
- **WHEN** local events occur across UTC day boundaries
- **THEN** daily buckets use UTC dates and weekly/monthly summaries aggregate those daily buckets deterministically

#### Scenario: Enabled local monitoring with no usage is genuine zero
- **WHEN** local usage monitoring is enabled and storage is valid but no events were recorded in the selected range
- **THEN** project usage reports available zero usage for participating projects rather than unavailable data

#### Scenario: Disabled or unavailable local monitoring is not zero
- **WHEN** local usage monitoring is not opted in or its input/store/snapshot is unavailable or rejected
- **THEN** local usage counts are unavailable and never displayed as zero usage

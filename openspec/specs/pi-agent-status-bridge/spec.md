# pi-agent-status-bridge Specification

## Purpose

Defines an opt-in, project-scoped Pi Agent lifecycle status bridge that records minimal metadata into a dedicated restricted runtime directory without modifying global configuration, executing shell commands, or reading conversation content.

## Requirements

### Requirement: Opt-in project-scoped Pi extension
The repository SHALL provide a project-local Pi extension in `.pi/extensions/` that is tracked in Git, loads only through Pi project trust, and is inert unless `MOTO_AGENT_STATUS_DIR` explicitly names an existing dedicated status directory. Repository automation MUST NOT modify global Pi configuration, `/srv/pi`, or global Workmux configuration.

#### Scenario: Extension is disabled by default
- **WHEN** Pi starts in the project without `MOTO_AGENT_STATUS_DIR` configured
- **THEN** the extension writes no status files and Pi behavior is unaffected

#### Scenario: Extension is opt-in for the project
- **WHEN** Pi starts in a trusted project workspace with `MOTO_AGENT_STATUS_DIR` pointing to an existing bridge directory
- **THEN** the extension records lifecycle status for that session only in the configured directory

#### Scenario: Shared and global configuration remain untouched
- **WHEN** the extension initializes, updates status, or shuts down
- **THEN** no files under `/srv/pi`, global Workmux configuration, or global Pi configuration are created or modified

### Requirement: Restricted bridge directory boundary
The extension SHALL write only into the explicitly configured dedicated runtime directory, MUST NOT create the directory when it is missing, MUST refuse paths resolving inside `/srv/pi` or the tracked repository, and MUST write records atomically with restricted permissions. A host-to-container bridge directory MUST be a manually provisioned restricted location rather than a shared world-accessible directory.

#### Scenario: Missing or forbidden bridge directory is refused
- **WHEN** the configured status directory is missing, not a directory, or resolves inside `/srv/pi` or the repository
- **THEN** the extension makes no status writes and does not create directories

#### Scenario: Restricted metadata writes
- **WHEN** the extension writes or replaces a status record in the default mode
- **THEN** it uses an atomic temporary-file replace with `0600` permissions and a filename derived from a safe hash rather than raw session input

### Requirement: Minimal lifecycle metadata only
Each status record SHALL use a versioned JSON schema containing only schema version, agent type, session identifier, canonical workspace path, reported lifecycle state, status timestamp, and heartbeat timestamp. The extension MUST NOT read or write conversation transcripts, prompts, message content, tool arguments or results, model output, credentials, environment secrets, or session JSONL files.

#### Scenario: Metadata record contains only allowed fields
- **WHEN** the extension writes a status record
- **THEN** the record contains only `schema_version`, `agent_type`, `session_id`, `workspace_path`, `state`, `status_updated_at_unix_ms`, and `heartbeat_unix_ms`

#### Scenario: Conversation data is never accessed
- **WHEN** Pi emits lifecycle or message events during a session
- **THEN** the extension uses only session identity and working directory plus lifecycle event kinds and never reads or forwards message text, prompts, transcripts, tool payloads, or credentials

### Requirement: Lifecycle state reporting
The extension SHALL map verified Pi lifecycle events to the states `working`, `idle`, `waiting`, `completed`, `error`, and `unknown`, using `agent_settled` for the final settled idle state rather than treating `agent_end` as idle. The extension MUST NOT infer status from conversation content.

#### Scenario: Working transition
- **WHEN** Pi starts an agent run
- **THEN** the extension reports `working`

#### Scenario: Waiting transition
- **WHEN** a blocking extension UI prompt opens and later closes
- **THEN** the extension reports `waiting` while it is open and returns to the prior active or idle state when it closes

#### Scenario: Genuinely idle session
- **WHEN** Pi emits `session_start` or `agent_settled` after all retries, compaction, and queued work finish
- **THEN** the extension reports `idle` with a fresh status timestamp and heartbeat

#### Scenario: Normal shutdown is completed
- **WHEN** a session shuts down normally
- **THEN** the extension reports `completed`

#### Scenario: Explicit failure is error
- **WHEN** Pi reports an explicit lifecycle failure to the extension
- **THEN** the extension may report `error` without inspecting conversation content

#### Scenario: Unmapped lifecycle is unknown
- **WHEN** the extension cannot map an event to a verified state
- **THEN** it reports `unknown` instead of guessing

### Requirement: Heartbeat and session lifecycle cleanup
The extension SHALL refresh the heartbeat while a session is active, stop timers on `session_shutdown`, and mark the session terminal on shutdown so abrupt process termination is distinguishable from a clean completion by subsequent heartbeat expiry.

#### Scenario: Active session heartbeat advances
- **WHEN** a Pi session remains active across heartbeat intervals
- **THEN** the heartbeat timestamp advances while the reported state remains the latest verified lifecycle state

#### Scenario: Clean shutdown records terminal state
- **WHEN** Pi exits through `session_shutdown`
- **THEN** the extension records a terminal `completed` state and clears timers

#### Scenario: Abrupt termination leaves stale heartbeat
- **WHEN** the Pi process is killed without emitting `session_shutdown`
- **THEN** the last heartbeat stops advancing and the collector later reports the agent as stale

### Requirement: No shell or network execution
The extension MUST use only local filesystem metadata writes and local timers and MUST NOT execute shell commands or external programs, spawn child processes, make network requests, or access Docker or tmux sockets.

#### Scenario: Extension performs no external actions
- **WHEN** the extension handles lifecycle events and heartbeats
- **THEN** it performs only local file reads required for path validation and local metadata writes without spawning processes or using the network

### Requirement: Bridge compatibility and documentation
Documentation SHALL record the verified Workmux 0.1.286 and Pi 1.10.0 compatibility findings, state that native Workmux agent status tracking is unsupported in the containerized architecture, describe the opt-in project-scoped Pi bridge, and document the manual restricted host-directory prerequisite and environment configuration without claiming unverified live status.

#### Scenario: Compatibility findings are explicit
- **WHEN** a contributor reads the documentation
- **THEN** it explains why host Workmux native status cannot work without host Workmux/tmux access and how the opt-in Pi bridge reports metadata instead

#### Scenario: Opt-in host prerequisite is documented
- **WHEN** a developer enables agent monitoring
- **THEN** the documentation describes manually creating and restricting a dedicated metadata directory outside `/srv/pi` and the repository, configuring `MOTO_AGENT_STATUS_DIR` for the Pi extension and either the collector in direct development mode or the workspace publisher in production bridge mode, and never changing global Pi or Workmux configuration

### Requirement: Group-restricted production bridge mode
The extension SHALL support an explicit opt-in production group bridge mode for a separate collector service user. In that mode it SHALL require a manually provisioned directory owned by the current user with the configured restricted group and `0750` mode, write records atomically as `0640` files in that group, and refuse mismatched-group or world-accessible targets. Without explicit group configuration, owner-only behavior SHALL remain.

#### Scenario: Valid production group bridge writes restricted records
- **WHEN** the bridge directory is owned by the current user with the configured restricted group and `0750` mode
- **THEN** the extension writes atomic record replacements with mode `0640` and that group without creating or changing the directory

#### Scenario: Unsafe production bridge is refused
- **WHEN** the configured directory has wrong ownership, a different group, world permissions, or a symlink
- **THEN** the extension writes no status records and does not modify permissions or directories

#### Scenario: Default behavior stays owner-only
- **WHEN** no production bridge group is configured
- **THEN** the extension continues to require and write only owner-only `0700` directory and `0600` records and refuses group-accessible targets

### Requirement: Production publication through workspace publisher
In production bridge mode, Pi lifecycle metadata SHALL flow from the opt-in project-scoped extension into a manually provisioned restricted metadata directory readable by the workspace publisher, then be validated and included in the publisher snapshot consumed by the collector. The production collector MUST NOT read the raw Pi metadata directory or any Pi configuration/session path.

#### Scenario: Publisher collects opted-in Pi metadata
- **WHEN** a trusted project runs Pi with the extension and a manually provisioned `MOTO_AGENT_STATUS_DIR`, and the publisher is configured to read that directory
- **THEN** the publisher validates records with the existing schema and publishes minimal agent lifecycle metadata in its snapshot for collector consumption

#### Scenario: Collector never reads raw Pi metadata
- **WHEN** production bridge mode is active
- **THEN** the collector receives agent metadata only from the validated publisher snapshot and has no access to the raw agent status directory, Pi configuration, Pi sessions, or transcripts

### Requirement: Multiple participating projects and explicit opt-in visibility
The bridge SHALL support agent records from multiple participating projects whose Pi sessions use the status bridge, associating each record by exact canonical workspace path with discovered projects or linked worktrees. Projects that do not include the extension or do not configure the status directory SHALL remain invisible, and the system MUST NOT claim there are no agents in non-participating projects.

#### Scenario: Multiple projects participate
- **WHEN** Pi sessions in multiple opted-in projects write valid status records to the configured directory
- **THEN** the publisher publishes metadata for all participating sessions and associates each agent with its exact project or linked worktree

#### Scenario: Non-participating project is not claimed empty
- **WHEN** only some discovered projects opt into the status bridge
- **THEN** documentation and UI describe visibility as limited to participating projects and do not assert absence of agents in other projects

#### Scenario: Unmatched opted-in agent remains truthful
- **WHEN** an opted-in agent workspace does not match any discovered project or worktree
- **THEN** the published record preserves the workspace path and unmatched association without inventing a project or branch

### Requirement: Preserve private Pi configuration and sessions
The extension, publisher, collector, API, and UI SHALL access only the minimal lifecycle metadata fields and SHALL NOT read, copy, publish, log, or expose Pi configuration files, credentials, prompts, transcripts, session JSONL files, tool payloads, or model output. Repository automation SHALL NOT create host directories or modify global Pi/Workmux configuration for production publication.

#### Scenario: Private Pi data is excluded end to end
- **WHEN** Pi sessions contain prompts, transcript files, credentials, and model output alongside status metadata
- **THEN** published snapshots and API responses contain only allowed lifecycle metadata fields and no private Pi content

#### Scenario: Host prerequisites stay manual
- **WHEN** production Pi metadata publication is planned or installed
- **THEN** repository automation documents the manual directory/extension prerequisites and does not create host directories or edit global Pi/Workmux configuration

### Requirement: Pi metadata production tests
Automated tests SHALL use temporary status directories and fixture metadata to verify multiple participating projects, exact project/worktree association, opt-in invisibility semantics, schema validation/staleness reuse, publisher inclusion, collector bridge consumption, and exclusion of private Pi files without reading real sessions or configuring global Pi.

#### Scenario: Pi publication fixture suite runs
- **WHEN** the workspace bridge test workflow runs
- **THEN** it verifies multi-project Pi metadata publication, association, privacy exclusions, and collector isolation using temporary fixtures

### Requirement: Independent opt-in local usage output in tracked extension
The existing tracked project-scoped Pi extension SHALL support an independent opt-in `MOTO_AI_USAGE_DIR` for emitting minimal local usage metadata events in addition to its lifecycle status bridge. Enabling usage capture MUST NOT require or alter `MOTO_AGENT_STATUS_DIR`, status record schema version 1, lifecycle state mapping, heartbeat behavior, or global Pi/Workmux configuration.

#### Scenario: Lifecycle bridge remains unchanged when usage is enabled
- **WHEN** both `MOTO_AGENT_STATUS_DIR` and `MOTO_AI_USAGE_DIR` are validly configured
- **THEN** lifecycle status records retain exactly schema version 1 fields and behavior while local usage events are written separately only to the usage directory

#### Scenario: Usage opt-in does not enable lifecycle writes
- **WHEN** only `MOTO_AI_USAGE_DIR` is configured and `MOTO_AGENT_STATUS_DIR` is unset
- **THEN** the extension writes local usage events only and performs no lifecycle status writes

#### Scenario: Lifecycle opt-in does not enable usage writes
- **WHEN** only `MOTO_AGENT_STATUS_DIR` is configured and `MOTO_AI_USAGE_DIR` is unset
- **THEN** no usage event files are written and existing lifecycle behavior is preserved

### Requirement: Separate status and local usage directory boundaries
Local usage output SHALL validate its configured directory independently from the lifecycle status directory. Both configured directories MUST be existing real directories outside `/srv/pi` and the repository with their expected owner/group/mode policy; the extension MUST NOT create either directory, follow symlinks, or relax status directory permission rules for usage output.

#### Scenario: One valid and one unsafe directory remains isolated
- **WHEN** the status directory is valid but the configured usage directory is missing, a symlink, group-accessible in default mode, or forbidden
- **THEN** lifecycle status writes continue as before while usage writes are refused with no directory changes

#### Scenario: Restricted production input group is supported explicitly
- **WHEN** an explicit restricted production usage group is configured with a manually provisioned directory and expected owner/group/mode
- **THEN** local usage event files are written atomically as group-restricted `0640` records for the dedicated AI usage publisher without modifying directory permissions

#### Scenario: Usage files stay separate from status records
- **WHEN** usage events and lifecycle records are written
- **THEN** usage event filenames and schemas are distinct from status record filenames and `MOTO_AGENT_STATUS_DIR` is never used as an implicit usage destination

### Requirement: Verified event-only local usage capture in the extension
The extension SHALL register usage capture handlers only for verified documented Pi 1.10.0 events carrying finalized usage (`turn_end`, `session_compact`, `session_tree`) and SHALL extract only allowlisted fields from those events. It MUST NOT read `ctx.sessionManager` entries, session files, prompt text, assistant content, summaries, tool arguments, tool outputs, credentials, or environment secrets for usage reporting.

#### Scenario: Usage capture filters event payloads
- **WHEN** a usage-bearing Pi event arrives with messages containing prompts, responses, and tool calls
- **THEN** only allowlisted usage counters, provider/model, timestamps, workspace path, source kind, and event identity are written and all content fields are ignored

#### Scenario: No session entry scanning on resume
- **WHEN** a session resumes or reloads with existing entries and local usage monitoring enabled
- **THEN** the extension does not iterate session entries or session files to backfill usage

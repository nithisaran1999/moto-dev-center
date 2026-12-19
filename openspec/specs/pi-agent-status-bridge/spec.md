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
- **THEN** the documentation describes manually creating and restricting the dedicated runtime directory, configuring `MOTO_AGENT_STATUS_DIR` for Pi and the collector, and binding it into the container without automatic host or global configuration changes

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

# Spec Delta

## ADDED Requirements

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

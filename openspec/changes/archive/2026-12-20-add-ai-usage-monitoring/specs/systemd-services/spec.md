# Spec Delta

## ADDED Requirements

### Requirement: Dedicated AI usage publisher service
Production SHALL run `moto-ai-usage-publisher` as a separate hardened systemd service under a dedicated non-root account distinct from root, API, collector, workspace/Docker publishers, and the human identity unless explicitly risk-accepted. It SHALL be disabled by default, start only for opted-in config, restart boundedly, stop cleanly, and sanitize logs.

#### Scenario: Service identity and default state
- **WHEN** production deployment installs or upgrades without AI usage opt-in
- **THEN** the dedicated AI usage publisher unit exists, is not enabled or active, and no provider requests or credential reads occur

#### Scenario: Service lifecycle and restart
- **WHEN** an operator explicitly enables AI usage and the publisher crashes or receives a stop signal
- **THEN** systemd restarts it according to the bounded policy or stops it cleanly within timeout without leaving temp snapshot files

#### Scenario: Existing services remain independent
- **WHEN** the AI usage publisher starts, fails, or stops
- **THEN** API, collector, workspace publisher, Docker publisher, and Pi status services remain unaffected

### Requirement: Portable deployment identity names and safe rollback cleanup
All deployment-created AI usage service account and group names (including `moto-dev-center-ai-usage`, `moto-dev-center-ai-usage-local`, and `moto-dev-center-ai-usage-creds`) SHALL be validated for portable Linux account/group syntax and a maximum of 32 characters before any deployment mutation. Failed install/upgrade rollback SHALL remove only accounts, groups, units, env files, and empty directories created by the transaction, preserving pre-existing resources.

#### Scenario: Overlong or invalid identity name fails before mutation
- **WHEN** a configured AI usage service user or group name exceeds 32 characters or contains invalid characters
- **THEN** deployment fails with a clear validation error before creating accounts/groups, writing units/env, creating runtime/state directories, or switching releases

#### Scenario: Failed deployment rollback preserves pre-existing identities
- **WHEN** installation or upgrade fails after partially creating new deployment accounts/groups
- **THEN** rollback removes only the newly created accounts/groups and restores or removes deployment-owned AI usage env/unit/runtime artifacts without deleting pre-existing accounts or groups

### Requirement: systemd LoadCredential delivery for OpenCode
Production OpenCode credentials SHALL use systemd `LoadCredential=opencode-api-key:<source>` from a root-owned `0700` directory. Publisher env SHALL reference credential ID `opencode-api-key`, not the source path; runtime resolution SHALL use only `$CREDENTIALS_DIRECTORY/opencode-api-key` and fail closed without fallback. Other units and env files SHALL NOT reference `LoadCredential` or source paths.

#### Scenario: Restricted credential source and runtime credential are isolated
- **WHEN** OpenCode usage is enabled in production
- **THEN** PID 1 loads the root-owned restricted source into `$CREDENTIALS_DIRECTORY/opencode-api-key`, the publisher validates and uses the runtime ID, missing or unsafe credentials fail closed, and API, collector, workspace/Docker publishers, and frontend cannot read credential source or private AI state

#### Scenario: Disabled or legacy rollback omits LoadCredential
- **WHEN** OpenCode is disabled or deployment rolls back to a release without the AI publisher
- **THEN** the rendered publisher unit has no `LoadCredential` directive, collector AI access is removed, and private state/credentials remain preserved

### Requirement: AI usage publisher state, credential, and bridge isolation
The publisher SHALL have owner-only persistent state (`0700`/`0600` SQLite), read access only to configured inputs/workspace target, write access only to state and `/run/moto-dev-center-ai-usage`, restricted official provider egress, and dedicated credentials/isolated Codex home. It MUST NOT access Docker/tmux/SSH/collector/workspace sockets or shared `~/.pi`/`~/.codex` configs.

#### Scenario: Publisher sandbox limits filesystem and credential access
- **WHEN** the hardened publisher unit runs with provider adapters enabled
- **THEN** it runs without capabilities or privilege escalation, has no Docker/tmux/SSH/collector socket access, cannot read shared Pi/Codex configuration directories, and accesses only explicit provider/local inputs, dedicated credentials, state, and its bridge runtime directory

#### Scenario: Collector has read-only dedicated bridge access only
- **WHEN** collector is configured for AI usage
- **THEN** it receives only the dedicated `moto-dev-center-ai-usage` group and read-only `/run/moto-dev-center-ai-usage` path, with no write permission, credentials, raw provider/Pi inputs, home access, or Docker privileges

#### Scenario: Network egress is bounded and documented
- **WHEN** provider adapters access official OpenCode or Codex services
- **THEN** network access is limited to the documented fixed official host/paths and bounded timeouts/response sizes, without a generic proxy or arbitrary destination override

#### Scenario: Logs remain sanitized
- **WHEN** the publisher syncs, imports, encounters provider errors, rate limits, or validation failures
- **THEN** journald logs contain only counts, provider names, states, bounds, and sanitized error categories without credentials, cookies, auth files, raw responses, member PII, prompts, or usage payloads

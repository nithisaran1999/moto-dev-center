# Spec Delta

## ADDED Requirements

### Requirement: Opt-in DevContainer local Pi integration
Development container integration SHALL stay disabled by default and SHALL require an explicit opt-in configuration that preserves existing workspace, worktree, SSH agent, UID mapping, and Pi status integrations while isolating and verifying local usage input.

#### Scenario: Non-opted-in development remains disabled
- **WHEN** the default DevContainer configuration is used or a project has no local usage opt-in
- **THEN** no local AI usage input directory, supplementary local-input GID, or `MOTO_AI_USAGE_*` environment is configured and local usage capture remains inert

#### Scenario: Explicit opt-in uses a restricted identical-path mount and configurable group
- **WHEN** an operator selects the opt-in DevContainer configuration with a valid host-provided numeric GID and manually provisioned host directory
- **THEN** it bind-mounts only `/var/lib/moto-dev-center-ai-usage-local` read-write at the identical absolute container path, supplies the configurable numeric GID as a supplementary group with no hardcoded host-specific GID, sets `MOTO_AI_USAGE_DIR` and `MOTO_AI_USAGE_GROUP` for participating Pi sessions, preserves existing workspace/worktree/SSH/Pi-status mounts and UID mapping, and never mounts provider credentials, publisher SQLite state, or isolated Codex authentication

#### Scenario: Host and Pi verification fail closed on unsafe configuration
- **WHEN** the opt-in host directory, GID, mount, effective process UID/groups, or sanitized `0640` event files do not match the configured restrictions
- **THEN** host preflight, container preflight, Pi launch verification, and workspace verification fail closed with actionable diagnostics and refuse to start Pi with partial local usage configuration

### Requirement: Explicit per-provider AI usage opt-in and manual prerequisites
Deployment templates and procedures SHALL leave AI usage providers and local input disabled by default and MUST NOT create credential/provider/state directories automatically or modify global Pi/Workmux/Codex configuration. Explicit operator configuration SHALL enable OpenCode Go/Go Plus and ChatGPT/Codex independently, validate dedicated credential references, isolated state/input paths, ownership/permissions, polling/backoff/retention bounds, and bridge/group policies before changing services.

#### Scenario: Default deployment leaves all AI usage disabled
- **WHEN** install, upgrade, package, status, or verify runs without explicit AI usage opt-in
- **THEN** all provider adapters and local input remain disabled, no credential files/directories are created, and no provider network requests occur

#### Scenario: Per-provider opt-in is validated independently
- **WHEN** an operator explicitly enables OpenCode and/or ChatGPT/Codex usage
- **THEN** deployment validates only the selected provider credentials/paths/bounds and updates only the dedicated publisher environment/credential references

#### Scenario: Effective runtime configuration is applied automatically
- **WHEN** an operator enables or disables a provider or local Pi input while another integration is active
- **THEN** deployment writes the saved env/units, restarts the active publisher when effective configuration changed, starts it when newly active, skips unnecessary daemon-reload/restart for unchanged configuration, disables/stops it when the final integration is disabled, and preserves other integrations/credentials/state

#### Scenario: Runtime verification fails closed with sanitized diagnostics
- **WHEN** deployment verifies effective publisher configuration after activation
- **THEN** it re-resolves the live MainPID using bounded retries for startup races, verifies the PID remains the active service process, parses NUL-delimited `/proc/<PID>/environ`, compares saved `MOTO_AI_USAGE_*` values using systemd EnvironmentFile assignment semantics, distinguishes unreadable/empty environment data from actual key/value mismatches, never prints environment values or credentials, and fails closed if runtime state cannot be confirmed

#### Scenario: Failed configuration rolls back only modified services
- **WHEN** an AI usage configuration change fails or runtime verification fails
- **THEN** rollback restores only env/unit/service artifacts actually modified by the transaction to their exact previous enabled/active states, preserves provider enablement, credentials, SQLite state, releases, and unrelated API/collector/workspace/Docker service enablement/activity without disabling, stopping, or restarting them, and reports any rollback failure explicitly

#### Scenario: Local Pi production input avoids home traversal
- **WHEN** local Pi production input is provisioned or enabled
- **THEN** deployment requires a dedicated path outside `/home` (default `/var/lib/moto-dev-center-ai-usage-local`) with parent directories traversable by the publisher through normal permissions, validates owner/group/mode `0750` and no symlink components, and documents exact container UID/supplementary-GID bind-mount steps without modifying `/home` permissions/ACLs or granting broad access

#### Scenario: Unsafe configuration aborts cleanly
- **WHEN** a credential path, isolated Codex home, state/input directory, bridge path, group, or polling/retention bound is missing, relative, symlinked, group/world accessible, wrongly owned, or inside forbidden paths
- **THEN** the operation fails with actionable sanitized diagnostics and leaves active units, env, credentials, and stored history unchanged

#### Scenario: Identity names are portable and validated before mutation
- **WHEN** any deployment-owned AI usage account or group name is over 32 characters or syntactically invalid
- **THEN** validation fails before creating/modifying hosts accounts, groups, directories, units, env files, or releases, and rollback cleanup never deletes pre-existing accounts or groups

#### Scenario: Manual credentials and isolated auth are documented
- **WHEN** an operator configures OpenCode Usage Read or ChatGPT/Codex auth
- **THEN** documentation specifies dedicated restricted credentials, isolated Codex home/auth boundary, no sharing of shared Pi/Codex configuration, and no automatic credential creation/copying

### Requirement: AI usage publisher deployment, status, and verification
Status and read-only verification SHALL report publisher unit/account/group state, provider enablement, credential/source-path validation without reading secrets, state/bridge permissions and ownership, snapshot freshness/disabled/unavailable/unsupported provider states, collector bridge-only isolation, and API/dashboard availability without modifying host state.

#### Scenario: Disabled status is truthful
- **WHEN** status or verification runs with AI usage disabled
- **THEN** it reports the disabled state, no active credential reads/provider requests, and no false failures for absent optional credential/provider config

#### Scenario: Enabled status checks isolation and permissions
- **WHEN** status or verification runs with one or more providers enabled
- **THEN** it verifies the publisher identity/sandbox, owner-only state, restricted bridge `0750`/`0640` permissions, collector read-only group isolation, no credential leakage in env/unit exposure, and sanitized snapshot freshness/provider states

#### Scenario: Verification never reads or prints secrets
- **WHEN** verification inspects credentials/auth paths
- **THEN** it checks existence/ownership/mode/reference only and never reads or outputs tokens, cookies, auth JSON content, raw provider responses, or member identities

### Requirement: Exact collector bridge and credential denial verification
Read-only verification SHALL compare collector unit `SupplementaryGroups` and `ReadOnlyPaths` against the exact expected set for independently enabled workspace, Docker, and AI usage bridges. It SHALL reject unexpected or credential/private groups and paths, validate production `LoadCredential` layout for enabled OpenCode, and verify unauthorized service users cannot read credential or private state.

#### Scenario: Exact bridge combination is enforced
- **WHEN** any combination of workspace, Docker, and AI usage bridges is enabled or disabled
- **THEN** verification requires the exact expected collector group/path set, rejects extra or missing entries, and covers collector user supplementary group membership

#### Scenario: Unauthorized credential access is denied
- **WHEN** verification checks API, collector, workspace publisher, or Docker publisher access to credential source or private AI state
- **THEN** only the dedicated publisher unit may use `LoadCredential`, other units/envs contain no credential source path, and access probes confirm denial

### Requirement: AI usage packaging and safe rollback/uninstall
Releases SHALL package the AI usage publisher binary with root-owned assets, checksums, and compatibility metadata. Rollback SHALL stop/disable it safely when reverting to releases without it while preserving existing monitoring, state, and credentials; validation failures leave deployment unchanged; uninstall preserves manual credentials/state unless explicitly removed.

#### Scenario: Rollback to release without AI usage publisher
- **WHEN** an operator rolls back to a retained release lacking the AI usage publisher binary/unit
- **THEN** deployment disables/stops the AI usage service safely, preserves existing integrations/state/credentials, and API/UI report AI usage unavailable/disabled rather than failing

#### Scenario: Rollback validation failure leaves deployment unchanged
- **WHEN** a requested rollback cannot safely reconcile AI usage configuration with the target release
- **THEN** rollback fails clearly and leaves active release, services, credentials, state, and bridge behavior unchanged

#### Scenario: Uninstall preserves user/platform state
- **WHEN** an operator uninstalls deployment artifacts
- **THEN** deployment-owned unit/env/runtime artifacts are handled as selected while provider credentials, isolated Codex auth, persistent usage state, Pi input data, repositories, `/home` permissions/ACLs, DevContainers, and unrelated services remain intact unless explicitly documented manual removal is performed

### Requirement: Separate manual authenticated provider and native-host verification
Authenticated provider verification and native-host deployment verification SHALL remain explicit operator-approved manual procedures separate from repository checks. Automation MUST NOT access real credentials, run live probes, deploy, or claim verification; manual evidence SHALL record provider/account capabilities, scope separation, isolation, freshness/errors, and rollback.

#### Scenario: Repository workflow performs no authenticated probes
- **WHEN** quality gates, tests, packaging, or automated deployment validation run
- **THEN** they use only synthetic fixtures/mock transports, never read real credentials, never call live provider APIs, and never claim live provider/native verification

#### Scenario: Manual provider verification confirms official contracts
- **WHEN** an operator explicitly approves and performs documented provider verification
- **THEN** evidence records authenticated OpenCode Go/Go Plus meter/export behavior and permissions, ChatGPT/Codex detected version/schema/auth mode/returned rate-limit and account-usage fields, unsupported capabilities, and sanitized error handling

#### Scenario: Manual native-host verification confirms isolation and rollback
- **WHEN** an operator explicitly approves and performs native-host verification
- **THEN** evidence records dedicated service isolation, credential/state/bridge permissions, collector read-only bridge-only access with `ProtectHome=yes`, no Docker changes, independent provider freshness/failure/rate-limit recovery, scope separation, rollback preservation, and unchanged `/home`/Pi/Codex/global configuration

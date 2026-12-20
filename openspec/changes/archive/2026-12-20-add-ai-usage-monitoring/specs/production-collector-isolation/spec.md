# Spec Delta

## ADDED Requirements

### Requirement: Dedicated AI usage data is bridge-only for the collector
In production the collector SHALL source AI usage exclusively from a validated snapshot in the dedicated `/run/moto-dev-center-ai-usage/` bridge directory. It MUST NOT read provider credentials/auth files, isolated Codex home, raw provider responses, raw Pi usage/session directories, home directories, or transcripts, and deployment MUST NOT grant new home mounts, ACLs, or raw input/credential groups to the collector.

#### Scenario: Collector bridge access matches exact enabled scopes at runtime
- **WHEN** workspace, Docker, and/or AI usage bridges are independently enabled or disabled
- **THEN** verification resolves the live collector MainPID, compares actual `/proc/<PID>/status` UID/GID/supplementary GIDs against the exact expected runtime group set while allowing the legitimate primary GID and systemd-only groups without permanent account assignment, separately rejects forbidden account-level credential/local-input/docker groups, validates exact unit `SupplementaryGroups`/`ReadOnlyPaths`, and runs structured access probes inside the collector mount namespace using actual runtime credentials, failing closed on missing/malformed procfs, namespace errors, unexpected/missing groups, or probe failures

#### Scenario: Collector serves usage from validated dedicated bridge only
- **WHEN** the production collector receives a `get_ai_usage` request with a valid fresh dedicated usage bridge snapshot
- **THEN** it returns that sanitized snapshot with preserved provenance while `ProtectHome=yes` remains and no credential/raw provider/Pi/home path is readable

#### Scenario: Raw provider and Pi inputs are withheld from collector
- **WHEN** production deployment configures provider adapters or local Pi usage input
- **THEN** the collector environment/sandbox does not receive provider credential paths, isolated Codex home, raw Pi usage or session paths, repository paths, or home permission changes

#### Scenario: Usage bridge failure does not fall back to raw data
- **WHEN** the dedicated usage bridge snapshot is missing, stale, malformed, or rejected
- **THEN** the collector reports usage unavailable/stale truthfully and never scans provider files, credentials, repositories, home, or Pi session files

#### Scenario: Existing isolation and Docker policy preserved
- **WHEN** AI usage monitoring is enabled alongside existing workspace, Pi, system, and optional Docker configurations
- **THEN** collector `ProtectHome=yes`, socket/group isolation, workspace bridge isolation, and Docker disabled/approved-publisher boundaries remain unchanged

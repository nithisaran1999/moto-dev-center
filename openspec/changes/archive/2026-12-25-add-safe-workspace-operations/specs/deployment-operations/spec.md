# Spec Delta

## ADDED Requirements

### Requirement: Deployment assets contain no workspace executor activation paths
Production deployment scripts, systemd templates, and repository assets SHALL NOT install, enable, provision, or configure a dedicated workspace executor, workspace-ops socket/unit, dedicated accounts/groups, grant manifest/CLI, ACL/default grants, chown, or generated wildcard `safe.directory` config. Deployment defaults and existing unrelated service behavior SHALL remain unchanged.

#### Scenario: Fresh/upgrade deployment has no executor activation surface
- **WHEN** deployment scripts/assets/status are inspected
- **THEN** no workspace-executor flags, systemd templates, env keys, account/group setup, ACL/safe.directory provisioning, or runtime/state directories exist and existing deployment behavior is unchanged

#### Scenario: Removed assets do not linger in unsupported paths
- **WHEN** repository deployment tree and documentation are audited
- **THEN** old workspace-ops unit/env templates, isolation/native verification harnesses, grant scripts, and old executor implementation are absent with regression tests asserting removal

### Requirement: Manual CLI requires no deployment provisioning or native claim
The manual workspace-owner CLI SHALL require no production deployment changes, service accounts, permissions/ACLs, or daemon. Production documentation SHALL state it is an explicit manual owner action and that dedicated executor automation/native acceptance is deferred and not claimed passed.

#### Scenario: Deployment documentation distinguishes manual CLI from deferred executor
- **WHEN** production documentation describes workspace creation
- **THEN** it identifies the manual owner CLI and read-only Dashboard boundary, states no production executor/ACL/account/activation exists, and defers dedicated executor/native verification without claiming passage

#### Scenario: Isolated fixture verification touches no host/production state
- **WHEN** repository checks, fixture tests, or isolated preview run
- **THEN** they use only temporary repositories/directories and do not modify production services, accounts, ACLs, permissions, real workspaces, Docker, tmux, or agents

### Requirement: Deferred dedicated executor and cleanup execution remain explicitly scoped
Dedicated executor identity/grants/safe.directory/systemd/native verification and cleanup execution SHALL remain deferred future work. No production account, ACL, safe.directory, unit, deployment change, or native drill is authorized or claimed by this change.

#### Scenario: Deferred work requires separate approval
- **WHEN** future dedicated executor or cleanup execution work is considered
- **THEN** it is planned and approved separately with explicit blockers resolved and native acceptance tasks remain unchecked until actual execution

#### Scenario: Deployment checks prove no unsupported activation
- **WHEN** `just deploy-check`, repository audit tests, and documentation review run
- **THEN** they pass with no workspace executor activation path present and no native/production acceptance overclaim

### Requirement: Release packaging and explicit invocation of the manual operator CLI
Versioned releases SHALL include reviewed `bin/moto-workspace-operator` covered by `SHA256SUMS` and `release.json` (`workspace_operator` component, `has_workspace_operator: true`) with compatibility checks. Validation SHALL check it when declared while retaining legacy release compatibility. Packaging MUST NOT install a service/unit/account/socket or add it to `PATH`; docs/UI SHALL use explicit absolute release paths.

#### Scenario: Packaged release includes the operator binary without service activation
- **WHEN** `deploy/scripts/package-release.sh` packages a release with a valid operator binary
- **THEN** `bin/moto-workspace-operator` is executable, listed in `SHA256SUMS`, declared in `release.json` as `workspace_operator`/`has_workspace_operator: true`, compatibility-checked, and no workspace-operator/executor service unit or account is created

#### Scenario: Unsafe or missing operator binary is rejected
- **WHEN** packaging receives a missing/symlinked/incompatible operator binary or a manifest claims `has_workspace_operator` without the executable
- **THEN** packaging or release validation fails closed before activation and no release is switched

#### Scenario: Operator obtains and invokes the binary by explicit release path
- **WHEN** documentation or UI explains invocation
- **THEN** it points to `/opt/moto-dev-center/current/bin/moto-workspace-operator` or a retained release path and does not assume `moto-workspace-operator` is already on `PATH`

### Requirement: Native-host fixture acceptance script uses only release binary, Git, and Python 3
Assets SHALL provide a native-host acceptance script taking an explicit release directory/operator binary (never PATH), verifying release manifest/checksum, refusing root/sudo, using private temporary Git fixtures with Python 3 stdlib and Git only, running preview/confirm/create/duplicate/stale/protected/unsafe/owner-workflow checks, and removing only its fixture. Local validation MUST NOT be claimed as native acceptance passed.

#### Scenario: Script verifies release binary and temporary fixture checks
- **WHEN** the non-root owner runs `python3 scripts/workspace-operator-native-acceptance.py --release-dir <release>`
- **THEN** it checks `release.json`/`SHA256SUMS`, invokes `<release>/bin/moto-workspace-operator` explicitly, runs fixture-only checks with Python 3/Git only, removes its temporary fixture, and exits non-zero on failure

#### Scenario: Script fails closed without PATH/Cargo/jq/sudo
- **WHEN** the operator binary is not explicitly provided/resolvable via release directory, the process is root/setgid, release metadata/checksum is invalid, or a required check fails
- **THEN** the script refuses or fails closed without modifying real repositories, permissions, services, or deployments and without using jq, Cargo, or PATH lookup for the operator

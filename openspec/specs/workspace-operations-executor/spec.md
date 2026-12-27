# workspace-operations-executor Specification

## Purpose

Defines the explicit deferral of dedicated executor automation in this change: no production executor runtime, identity/account, ACL/safe.directory grant machinery, systemd activation, or native harness is present or activated; future work blockers are documented for separate approval.

## Requirements

### Requirement: Dedicated executor automation is deferred and absent
This change SHALL NOT implement or activate a dedicated workspace executor binary/service, Unix socket/protocol, state database, systemd unit/template, grant manifest/script, dedicated account/group, ACL/default ACL provisioning, chown, wildcard or generated `safe.directory` config, or native verification harness. Workspace creation mutation SHALL be performed only by the manual non-root owner CLI.

#### Scenario: Deployment and code audit finds no executor runtime or activation path
- **WHEN** repository code and `deploy/` assets are inspected
- **THEN** no workspace-executor binary/service/socket/config/account/ACL/grant/native-harness assets or activation flags exist, and production deployment defaults remain unchanged

#### Scenario: Manual CLI is not represented as executor isolation
- **WHEN** documentation, tests, or UI describe the manual CLI
- **THEN** it is clearly identified as a workspace-owner action, not a dedicated-identity or isolated executor service, and no executor native acceptance is claimed

### Requirement: Future executor blockers are documented before reconsideration
Documentation SHALL record the unresolved feasibility blockers for any future dedicated executor: exact per-worktree Git `safe.directory` registration for dynamic paths without wildcard trust/chown, and native proof of distinct-UID/ACL/default/sticky-bit enforcement plus owner Workmux/DevContainer usability. Any future implementation SHALL require a separately approved change and native verification.

#### Scenario: Future proposal cannot assume wildcard trust or automatic chown
- **WHEN** a future dedicated executor design is proposed
- **THEN** it explicitly resolves exact per-worktree registration/ownership-preserving usability and native distinct-UID/ACL/sticky isolation before adoption

#### Scenario: No executor credentials or privileges are implied by this change
- **WHEN** the manual CLI or Dashboard runs
- **THEN** no service accounts, restricted socket groups, ACL grants, Docker/tmux/SSH access, aggressive systemd sandboxes, or executor-only credentials are provisioned or claimed

### Requirement: No native acceptance claim for deferred executor work
Repository documentation and tests SHALL NOT claim dedicated executor installation, identity isolation, ACL/safe.directory compatibility, account provisioning, or native acceptance passed. All related native/deferred tasks SHALL remain unchecked.

#### Scenario: Deferred tasks remain unchecked
- **WHEN** this change's tasks are reviewed before native approval/execution
- **THEN** all native acceptance and deferred future-work tasks remain unchecked with explicit approval prerequisites

#### Scenario: Fixture-only verification is labeled truthfully
- **WHEN** fixture tests or isolated preview succeed
- **THEN** results are reported as fixture/local checks only and never as native executor-identity or production acceptance

### Requirement: Feasibility evidence gates any future executor proposal
Any future proposal to implement or activate a dedicated workspace executor SHALL first record a completed feasibility decision that resolves exact per-worktree Git `safe.directory` trust and native distinct-UID/ACL/sticky isolation with explicit operator approval; a feasibility-only change SHALL NOT introduce executor assets.

#### Scenario: Implementation cannot proceed without native proof
- **WHEN** a future change proposes an executor identity, account, ACL grant, safe.directory provisioning, or systemd activation
- **THEN** it MUST cite the recorded feasibility outcome, measurable native proof for exact-path trust and distinct-UID isolation, and separate operator approval before activation

#### Scenario: Feasibility-only change remains free of executor artifacts
- **WHEN** `add-dedicated-workspace-executor-feasibility` is reviewed
- **THEN** no executor binary, service, socket, state directory, account/group, ACL grant, or native activation claim is added and all previously deferred disaster recovery tasks remain unchecked

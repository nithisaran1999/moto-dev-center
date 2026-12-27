# Spec Delta

## ADDED Requirements

### Requirement: Feasibility evidence gates any future executor proposal
Any future proposal to implement or activate a dedicated workspace executor SHALL first record a completed feasibility decision that resolves exact per-worktree Git `safe.directory` trust and native distinct-UID/ACL/sticky isolation with explicit operator approval; a feasibility-only change SHALL NOT introduce executor assets.

#### Scenario: Implementation cannot proceed without native proof
- **WHEN** a future change proposes an executor identity, account, ACL grant, safe.directory provisioning, or systemd activation
- **THEN** it MUST cite the recorded feasibility outcome, measurable native proof for exact-path trust and distinct-UID isolation, and separate operator approval before activation

#### Scenario: Feasibility-only change remains free of executor artifacts
- **WHEN** `add-dedicated-workspace-executor-feasibility` is reviewed
- **THEN** no executor binary, service, socket, state directory, account/group, ACL grant, or native activation claim is added and all previously deferred disaster recovery tasks remain unchecked

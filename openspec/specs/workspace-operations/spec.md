# workspace-operations Specification

## Purpose

Defines the creation-only manual operator CLI MVP: non-root workspace-owner identity, strict validation, read-only preview and fingerprint-bound confirmation, immediate revalidation, fixed non-force Git execution, postconditions, structured outcomes/manual recovery, and strictly read-only cleanup.

## Requirements

### Requirement: Typed creation-only operation scope
The system SHALL provide only manual operator workspace creation and strictly read-only cleanup/lifecycle evidence. It MUST NOT expose cleanup execution, worktree removal, branch deletion, force, arbitrary shell commands, generic Git argv, agent control, Workmux/tmux/container launch, merge, commit, push, or task/OpenSpec mutation in this change.

#### Scenario: Only creation preview/confirmation is accepted
- **WHEN** an operator invokes the CLI with a preview/create command and validated fields
- **THEN** only typed creation preview or confirmed creation is considered; unknown commands/options/positional arguments are rejected before mutation

#### Scenario: Cleanup execution does not exist
- **WHEN** CLI, API, UI, or deployment assets are inspected for cleanup actions
- **THEN** no cleanup execution command, route, method, or control exists and cleanup remains read-only lifecycle/preview evidence

### Requirement: Non-root workspace-owner identity and no privilege changes
The CLI SHALL run directly as the existing non-root workspace owner (effective UID non-zero and equal to real UID), and only operate on project/worktree-root directories owned by that UID. It MUST NOT use sudo, service accounts/groups, ACL/default ACL changes, chown, wildcard `safe.directory`, or global/system Git configuration changes.

#### Scenario: Root or mismatched identity is refused
- **WHEN** the CLI runs as root, under a privilege transition, or against paths not owned by the current owner
- **THEN** it returns a structured `unsupported_identity`/path blocker with no mutation or permission change

#### Scenario: No privileged provisioning is required
- **WHEN** preview or confirmed creation succeeds
- **THEN** no account/group, ACL, ownership, chown, or global Git configuration was created or modified

### Requirement: Strict canonical project, root, branch, commit, and destination validation
Preview and create SHALL validate canonical canonical project/worktree-root paths, main-repository `.git`, local pinned base commit, strict/protected/new branch rules, and a deterministic unused canonical non-symlink destination path. Broad, symlinked, unowned, overlapping, colliding, protected, or remote-tracking inputs MUST be rejected.

#### Scenario: Valid inputs produce explicit plan
- **WHEN** an operator provides valid project/root/base/new-branch arguments
- **THEN** preview returns an exact plan with canonical project/root/path, local base branch and pinned commit, new/protected branches, and deterministic fingerprint without creating anything

#### Scenario: Invalid, colliding, protected, or escaping inputs are rejected
- **WHEN** inputs are non-canonical, symlinked, unowned, world-writable, broad, overlapping, missing/non-local base, protected/invalid/existing/remote-tracking branch, or colliding destination path
- **THEN** structured blockers are returned, no plan/artifact is created, and no mutation occurs

### Requirement: Repository Git configuration and hooks are inspected fail-closed
Before running Git inspection or mutation, the CLI SHALL inspect bounded repository `.git/config` and hooks, refusing unsafe includes, filters, submodule/credential/alias/safe/network/helper-related sections/keys, config.worktree, oversized/symlink/non-regular config, and active/non-sample/symlink hooks.

#### Scenario: Unsafe config or hook blocks before Git execution
- **WHEN** repository config requests includes, filters, hooksPath, fsmonitor, credential/network helpers, or hooks contain non-sample/active entries
- **THEN** preview/create returns `git_config_unsafe`/`hooks_unsafe` blockers before mutation

#### Scenario: Standard owner repository with sample hooks remains usable
- **WHEN** a normal owner repository has standard local config and only non-active `.sample` hooks
- **THEN** validation proceeds and safe Git inspection/preview can complete

### Requirement: Read-only preview and fingerprint-bound confirmation with immediate revalidation
Preview SHALL perform no mutation or state persistence and SHALL return a canonical SHA-256 fingerprint over all plan fields. Create SHALL require explicit `--confirm` and the exact `--expected-fingerprint`, SHALL compute a fresh plan, and SHALL revalidate all preconditions immediately before mutation, rejecting any changed, missing, or mismatched state as `rejected` (exit 2) with no mutation.

#### Scenario: Missing confirmation or wrong fingerprint rejects
- **WHEN** create omits `--confirm`, omits/malforms `--expected-fingerprint`, or supplies a mismatched fingerprint
- **THEN** creation is rejected with `confirmation_required`/`invalid_input`/`plan_mismatch` and no artifact is created

#### Scenario: State changes after preview invalidate creation
- **WHEN** the base branch commit, refs, path, branch, or repository safety state changes after preview or before final revalidation
- **THEN** create rejects with current blockers/`plan_mismatch`, leaves repositories unchanged, and requires a new preview

### Requirement: Fixed non-force Git execution and sanitized environment
Creation SHALL use only a fixed root-owned Git binary and exact reviewed argv `worktree add --no-track -b <new-branch> <target-path> <pinned-commit>` (plus fixed safe `-c` overrides) with cleared/sanitized environment, disabled system/global config/prompts/pager/editor, no shell, bounded output, bounded timeout, and process-group kill on timeout. It MUST NOT fetch, use network, force, delete branches, or modify existing worktrees/global config.

#### Scenario: Confirmed creation creates only the requested linked worktree and branch
- **WHEN** create is confirmed with valid exact fingerprint and passes immediate revalidation
- **THEN** the linked worktree exists on the requested branch at the pinned base commit, existing refs/primary worktree remain unchanged, and no shell/fetch/force/branch deletion/agent/Workmux/tmux/container/Pi launch occurs

#### Scenario: Shell/option injection and timeout are bounded safely
- **WHEN** inputs contain shell metacharacters/option-like values or Git exceeds its timeout
- **THEN** validation rejects unsafe values before execution or the fixed process group is killed with structured failure, never shell interpretation or automatic retry

### Requirement: Verified postconditions and structured manual recovery outcomes
Creation SHALL report structured outcomes `succeeded` (0), `rejected` (2), `failed` (1), or `partial_failure` (3) with blockers/message/recovery guidance. Success SHALL verify owner canonical worktree directory, Git top-level/branch/HEAD/refs, pinned base ref, and unchanged primary HEAD/branch. Failure/partial failure MUST NOT retry, delete, force-remove, or modify branches/worktrees automatically and SHALL provide manual inspection guidance.

#### Scenario: Successful creation verifies postconditions
- **WHEN** fixed Git creation completes
- **THEN** `succeeded` is reported only after worktree directory/ownership, branch/HEAD, base/new refs, and primary preservation checks pass

#### Scenario: Failure or partial failure gives manual guidance without cleanup
- **WHEN** Git fails/times out or postcondition verification fails
- **THEN** the outcome is `failed` or `partial_failure` with bounded blockers and manual `git worktree list`/`git branch --list` recovery guidance, no automatic retry/delete/force, and no claim of success

### Requirement: Owner Git, Workmux, and DevContainer usability is preserved manually
Created worktrees SHALL remain owned by the current workspace owner with normal owner Git usability; normal host Workmux, DevContainer, Pi, and agent launch remain explicit manual actions outside the CLI. The CLI and Dashboard MUST NOT launch any of them.

#### Scenario: Owner can use created worktree normally
- **WHEN** creation succeeds as the owner
- **THEN** the owner can edit, stage, commit, and run normal Git/Workmux/DevContainer workflows without ACLs or wildcard safe.directory, while no such process was launched automatically

#### Scenario: Read-only discovery remains separate
- **WHEN** creation succeeds
- **THEN** the Dashboard shows it only after read-only collector/publisher refresh and exposes no creation execution or launch control

### Requirement: Isolated fixture verification for manual operations
Repository tests SHALL use only temporary fixture repositories/directories and fixed Git behavior. They SHALL cover preview read-only behavior, confirmation/fingerprint/revalidation, validation/path/config/hook/branch blockers, creation/usability, failure/partial recovery, and arbitrary CLI argument rejection without real repositories, accounts, ACLs, production services, or host state.

#### Scenario: Fixture suite exercises safety matrix
- **WHEN** workspace-operator tests run
- **THEN** they exercise valid/invalid inputs, collisions, injections, config/hooks, revalidation, owner usability, failure/partial guidance, and no privileged mechanisms using isolated temporary fixtures only

#### Scenario: Native acceptance is not claimed from fixtures
- **WHEN** fixture tests and local preview pass
- **THEN** native acceptance tasks remain unchecked and no native host/production verification is claimed

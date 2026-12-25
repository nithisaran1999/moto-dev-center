# Spec Delta

## ADDED Requirements

### Requirement: Manual CLI creation preserves owner Workmux and DevContainer workflow
Workspace creation SHALL be performed only by the explicit manual non-root owner CLI using canonical project/worktree-root paths and the Workmux branch-directory convention (`/` in branch replaced by `-`) under the explicitly selected worktree root. It SHALL NOT launch Workmux, tmux, Pi, containers, dependency installation, or agents, and SHALL NOT modify global Workmux/Pi/Git configuration or `.workmux.yaml`.

#### Scenario: Manual creation does not launch Workmux or Pi
- **WHEN** an operator confirms manual CLI creation
- **THEN** only the linked worktree and new branch are created and no Workmux pane, tmux session, Pi process, container, dependency install, or agent starts

#### Scenario: Created worktree remains usable by existing manual workflows
- **WHEN** the operator later chooses to use normal Git/Workmux/DevContainer/Pi workflows in the created worktree
- **THEN** it is a normal owner-owned Git-registered linked worktree at the expected path and existing project workflow remains compatible with no wildcard `safe.directory` or ACL grant

### Requirement: No automatic Workmux execution or dedicated executor assumptions
The system SHALL NOT invoke Workmux for creation or cleanup, SHALL NOT infer automatic agent launches, and SHALL NOT assume or claim dedicated-executor per-project grants/exact safe.directory provisioning in this change. Unsafe/missing explicit CLI paths are rejected rather than guessed from untrusted global state.

#### Scenario: Workmux is never executed by repository automation
- **WHEN** preview, creation, Dashboard, API, tests, or isolated preview run
- **THEN** no Workmux command is executed and global Workmux configuration remains unchanged

#### Scenario: Explicit canonical CLI paths are required
- **WHEN** project/worktree-root inputs are missing, relative, non-canonical, symlinked, overlapping, broad, unowned, or unsafe
- **THEN** the CLI rejects them without guessing alternative roots or modifying Workmux/Git configuration

### Requirement: Deferred dedicated identity does not alter manual workflow
Documentation and UI SHALL describe manual operator creation as outside any dedicated executor boundary and SHALL record that dedicated executor identity/grant/safe.directory automation and native compatibility proof are deferred future work.

#### Scenario: Manual workflow is not misrepresented as executor isolation
- **WHEN** documentation/UI describe the manual CLI
- **THEN** they state it runs as the workspace owner without service accounts/ACLs/chown/wildcard safe.directory and do not claim dedicated identity isolation or native verification passed

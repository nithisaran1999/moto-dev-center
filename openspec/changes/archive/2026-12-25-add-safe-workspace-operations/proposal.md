# Proposal

## Why

Moto Dev Center currently monitors projects, linked worktrees, lifecycle evidence, tasks, agents, and cleanup readiness but is deliberately read-only. Operators still leave the dashboard and run ad hoc Workmux, Git, and shell commands to create or remove workspaces, losing a consistent, reviewed safety gate.

A reduced MVP delivers a reviewed **manual operator CLI** for creation-only workspace operations while keeping the Dashboard and API read-only. The CLI runs directly as the existing non-root workspace owner, requires explicit read-only preview and fingerprint-bound confirmation, revalidates immediately before mutation, and uses fixed non-force Git arguments without sudo, service accounts, ACL changes, chown, wildcard `safe.directory`, global Git config changes, shell, or automatic Workmux/tmux/container/agent launch.

A fixture-only feasibility spike showed that automatic Dashboard/API creation through a dedicated executor cannot yet be made safe: Git requires exact per-worktree `safe.directory` entries for dynamic paths (parent-prefix trust is rejected and wildcard/chown are forbidden), and distinct-UID/ACL/sticky enforcement plus Workmux/DevContainer owner usability require separate native verification. Dedicated executor automation is therefore deferred future work and removed from production activation paths and assets in this change. Cleanup remains strictly read-only lifecycle/preview evidence with no cleanup execution.

## What Changes

- Add shared `crates/core` manual-operator contracts: strict branch/canonical-path/commit/fingerprint validators, canonical plan fingerprinting, blocker codes, and structured preview/create outcomes with manual recovery guidance.
- Add `crates/workspace-ops` (`moto-workspace-operator` CLI) running only as the existing non-root workspace owner:
  - `preview`: strictly read-only validation of canonical project and worktree root, canonical owner-owned paths, non-overlap/broad-root exclusions, local base branch and pinned commit, valid unused non-protected/non-remote-tracking new branch, deterministic destination path, repository config/hooks safety, and worktree metadata state.
  - `create`: requires `--expected-fingerprint` from preview and explicit `--confirm`, performs immediate final revalidation, then executes only fixed non-force `git worktree add --no-track -b <branch> <path> <pinned-commit>` with sanitized environment/config and bounded timeout/process-group cleanup.
  - Verify postconditions (owner-owned canonical worktree, branch/HEAD at pinned commit, new/base refs, unchanged primary HEAD/branch) and report `succeeded`, `rejected`, `failed`, or `partial_failure` with no automatic retry/delete/force.
  - No sudo, service accounts, ACL/default grants, chown, wildcard `safe.directory`, global Git config changes, shell, fetch/network, force, branch deletion, Workmux/tmux/container/dependency/Pi/agent launch.
- Keep Dashboard/API read-only: add compact, collapsed-by-default static manual-operator guidance on Projects and Worktrees placed after primary discovery/worktree tables, with a short visible manual CLI description and full preview/confirmation commands inside the expandable guide; preserve existing read-only project/worktree metadata, lifecycle monitoring/filters, cleanup readiness/blockers, tasks/agents/OpenSpec views, and provenance/freshness; no `/api/workspace-operations/*` endpoints, executable creation/cleanup routes, arbitrary shell, or browser-to-host execution.
- Package the reviewed `moto-workspace-operator` binary in versioned releases with checksum/manifest metadata (`has_workspace_operator`, component `workspace_operator`) and conditional deployment validation, without any service/account/unit or `PATH` installation; document explicit absolute-path invocation under `/opt/moto-dev-center/current/bin/moto-workspace-operator`.
- Audit and remove unsupported production executor activation paths and unused privileged deployment assets: no workspace-executor systemd units/env templates, account/group grants, ACL/safe.directory grant scripts, native verification harnesses, deploy-production flags, or docs claiming native executor acceptance.
- Add isolated fixture CLI tests and frontend/deployment audit tests; add temporary-fixture preview (`just workspace-preview` / `just workspace-preview-verify`) covering read-only CLI preview, confirmed fixture creation, collector/lifecycle discovery, and read-only API/UI behavior.
- Add a small native-host fixture acceptance script (`scripts/workspace-operator-native-acceptance.py`) using the reviewed release binary, temporary Git repositories, and Python 3 stdlib only (no jq/Cargo/sudo/PATH lookup), verifying release manifest/checksum and CLI safety/creation/usability checks with automatic fixture cleanup.
- Document manual CLI usage/safety/recovery, release packaging and explicit invocation, isolated preview/tests, native acceptance script, and deferred dedicated executor blockers; do not claim unexecuted native production verification.

## Capabilities

### New Capabilities

- `workspace-operations`: manual non-root creation-only CLI contracts, strict validation/preview, fingerprint/confirmation/revalidation, fixed non-force Git execution, postconditions, structured outcomes/manual recovery, no automatic launch/privileged changes, strictly read-only cleanup.
- `workspace-operations-api`: read-only API boundary with no workspace-operation mutation/preview/cleanup endpoints, no executor socket/state/privileges, and preserved existing read-only contracts.
- `workspace-operations-ui`: static manual operator guidance on Projects/Worktrees, no executable/browser-to-host controls, preserved read-only lifecycle/metadata presentation, accessibility/themes, regression coverage.
- `workspace-operations-executor`: dedicated executor automation explicitly deferred and absent from code/deployment/activation; blockers documented for future separately approved work.

### Modified Capabilities

- `workspace-lifecycle`: lifecycle and cleanup readiness remain strictly read-only; cleanup execution stays deferred/unavailable.
- `workspace-metadata-ui`: read-only project/worktree provenance and lifecycle presentation preserved; manual operator guidance added without automatic operation controls.
- `workmux-agent-workspaces`: manual CLI creation preserves owner Git/Workmux/DevContainer usability and requires explicit manual launch; no Workmux invocation or global configuration change.
- `deployment-operations`: production deployment unchanged and free of dedicated workspace executor activation/account/ACL/safe.directory/native-harness assets; deferred automation clearly documented. Isolated preview/tests use temporary fixtures only.

## Impact

- New `crates/workspace-ops` crate/binary and `crates/core/src/operations.rs` contracts; no changes to API routes/privileges, systemd production units, deployment accounts/groups, ACLs, Git global config, or existing lifecycle/metadata behavior beyond static UI guidance.
- Removes old production executor activation paths/assets from the deployment/API/UI surface; dedicated executor automation is deferred future work without native acceptance claims.
- No deployment, real repository mutation, permission/account/ACL change, commit, push, merge, or archive is performed by repository automation.

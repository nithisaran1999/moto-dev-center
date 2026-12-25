# Tasks

This change implements the reduced creation-only manual operator CLI MVP and read-only Dashboard/API/lifecycle boundary. Operator-confirmed native/UI acceptance (2026-12-25) is recorded below; only verified in-scope tasks are checked. Superseded dedicated-executor work and unverified boundaries remain unchecked/deferred and are not claimed as completed tests. No deployment, real repository/permission/account change, or production service change is performed by repository automation.

## 0. Decision, audit, and scope

- [x] 0.1 Record feasibility spike outcome and adopt manual operator CLI architecture for creation mutation; document exact per-worktree `safe.directory` and native distinct-UID/ACL/sticky blockers in proposal/design/docs.
- [x] 0.2 Audit and remove unsupported production executor activation paths/assets: systemd workspace-ops unit/env templates, isolation/native verification scripts/harnesses, grant/account/ACL/safe.directory deployment flags, old API/UI/executor runtime code and tests.
- [x] 0.3 Keep cleanup strictly read-only and defer dedicated executor automation without claiming native acceptance passed.

## 1. Shared contracts and validators

- [x] 1.1 Add `crates/core/src/operations.rs` manual-operator contracts: blocker codes/messages, plan/preview/outcome models, action/outcome enums, limits/constants, canonical fingerprint helpers.
- [x] 1.2 Implement/reuse strict branch, canonical path, commit id, fingerprint, and bounded message validators rejecting injection/traversal/control/overlong inputs.
- [x] 1.3 Retain deterministic fingerprint tests and SHA-256 known-vector tests in core.

## 2. Manual operator CLI implementation

- [x] 2.1 Implement `crates/workspace-ops` library/binary `moto-workspace-operator` with strict preview/create argument parsing, rejection of unknown/positional/duplicate options, `--json`, and explicit exit codes.
- [x] 2.2 Enforce non-root workspace-owner identity, canonical owner-owned non-symlink project and worktree-root paths, non-overlap/broad-root refusal, real internal `.git`, deterministic destination path, no path collision/registration/symlink.
- [x] 2.3 Validate local base branch pinned commit, new branch syntax/protected/local/remote-tracking rules, protected branch defaults/additions, and fresh worktree metadata/config/hook safety before mutation.
- [x] 2.4 Implement fixed-argv Git runner with known root-owned Git binary, cleared/sanitized env/global/system config, disabled hooks/fsmonitor/progress, bounded output, bounded timeouts, and process-group kill cleanup.
- [x] 2.5 Implement read-only preview and create confirmation bound to exact preview fingerprint with immediate final revalidation before mutation.
- [x] 2.6 Execute only fixed non-force `git worktree add --no-track -b <branch> <path> <pinned-commit>`; verify owner-owned canonical worktree, branch/HEAD/base/new-ref, base ref and primary HEAD/branch preservation postconditions.
- [x] 2.7 Emit structured `succeeded`/`rejected`/`failed`/`partial_failure` outcomes with manual recovery guidance and no automatic retry/delete/force, shell, fetch/network, Workmux/tmux/container/dependency/Pi/agent launch, sudo, service accounts, ACLs, chown, wildcard `safe.directory`, or global config change.

## 3. Fixture regression tests

- [x] 3.1 Rust integration fixtures verify read-only preview, confirmed creation, owner edit/stage/commit usability, exact fingerprint/confirm gating, base advancement revalidation, and protected/invalid/injected/existing/remote-tracking branch rejection.
- [x] 3.2 Rust integration fixtures verify non-canonical/symlink/broad/overlap/collision path rejection, unsafe repository config/hook rejection, structured failure/partial recovery guidance, and arbitrary CLI option rejection.
- [x] 3.3 Add frontend/deployment audit tests asserting static manual guidance only, no executable API/UI operation paths/controls, removed production executor assets/flags, deferred docs, and fixed Git/no privileged commands.

## 4. Dashboard, API, lifecycle, and deployment boundary

- [x] 4.1 Remove old executable operations API module/routes/config/client and old Create/Cleanup/History components; preserve existing read-only project/worktree/lifecycle/tasks/agents/OpenSpec routes and privileges.
- [x] 4.2 Add static `ManualWorkspaceGuidance` component to Projects and Worktrees clearly distinguishing manual CLI creation from automatic Dashboard operations, with no buttons/forms/fetch/browser-to-host execution.
- [x] 4.3 Confirm existing read-only lifecycle monitoring/filters/cleanup readiness/provenance remain intact and cleanup stays strictly read-only/deferred; no cleanup execution path/control.
- [x] 4.4 Restore/audit production deployment assets and script to baseline without workspace executor activation/accounts/ACLs/chown/safe.directory/state/units/native harnesses.

## 5. Documentation and isolated preview

- [x] 5.1 Add `docs/manual-workspace-operations.md` and update README, architecture, production deployment, and AGENTS with manual CLI usage/validation/recovery, read-only Dashboard/API boundary, removed activation assets, and deferred executor blockers without claiming native acceptance.
- [x] 5.2 Add temporary-fixture preview `scripts/workspace-preview.sh` and `just workspace-preview`/`just workspace-preview-verify` covering read-only CLI preview, read-only repo/UI/lifecycle, absence of old operation endpoints, and optional confirmed fixture creation/discovery.
- [x] 5.3 Refine `ManualWorkspaceGuidance` into a compact collapsed-by-default native disclosure with a short visible manual CLI description and full preview/create commands inside the expandable guide; place after primary discovery/worktree tables; preserve accessibility, responsive layout, themes, and static execution-free behavior; update placement/disclosure tests.
- [x] 5.4 Package the reviewed `moto-workspace-operator` binary in versioned releases with checksum/manifest metadata (`components` includes `workspace_operator`, `has_workspace_operator: true`), binary compatibility validation, and conditional deploy validation; document explicit absolute active-release invocation without assuming PATH or installing a service/account; add packaging regression tests.
- [x] 5.5 Add `scripts/workspace-operator-native-acceptance.py` using explicit reviewed release binary (manifest/checksum verification), temporary Git fixture repositories, and Python 3 stdlib only (no jq/Cargo/sudo/PATH lookup) with automatic fixture cleanup; update docs/deploy-check and fixture test locally against a packaged/release binary.

## 6. Quality gates

- [x] 6.1 Run `cargo fmt`, frontend format/check/lint, Rust tests/clippy, `just check`; fix failures.
- [x] 6.2 Run `just build`; verify release Rust/static SPA build.
- [x] 6.3 Run `just deploy-check`, strict OpenSpec validation for `add-safe-workspace-operations`, `git diff --check`; verify `verify-disaster-recovery` untouched/unarchived (final operator-confirmed acceptance is recorded in section 8).
- [x] 6.4 Run `just smoke-dev` and `just workspace-preview-verify`; verify health, read-only fixture UI/lifecycle, CLI preview/create discovery, no old operation endpoints, and no leftover processes/listeners.
- [x] 6.5 Verify release packaging/manifest/checksum/operator compatibility with a temporary packaged release and validate the native acceptance script locally (container/local fixture only, not native-host acceptance); operator confirmation is recorded in section 8.

## 7. Isolated preview acceptance record

- [x] 7.1 Record fixture/local isolated preview and test results separately from native/production verification; use temporary repositories/sockets/state only and modify no real repositories, accounts, permissions, ACLs, services, Docker, tmux, or agents.

## 8. Operator-confirmed native and UI acceptance evidence (2026-12-25)

- [x] 8.1 Native Arch Linux acceptance ran as non-root user `moto` using the reviewed acceptance-only release artifact (manifest/checksum verified, including `has_workspace_operator` and executable `bin/moto-workspace-operator`); result `ALL_NATIVE_ACCEPTANCE_CHECKS_PASSED`.
- [x] 8.2 All seven manual CLI acceptance checks passed: read-only preview, explicit fingerprint confirmation, successful creation with existing repository/branch/worktree preservation, duplicate branch rejection, stale fingerprint rejection, protected branch/unsafe path rejection, and workspace-owner Git workflow compatibility.
- [x] 8.3 Projects and Worktrees visual acceptance passed: collapsed-by-default guidance, expand/collapse, explicit release binary paths (no PATH assumption), light/dark themes, and read-only Dashboard behavior confirmed.

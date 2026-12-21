# Tasks

## 1. Reuse the deployment transaction for rollback

- [x] 1.1 Re-audit `do_rollback` against the existing transaction helpers (`begin_install_tx`, `rollback_failed_install`, `restore_tx_*`, `restore_service_*`, `mark_install_tx_success`) and record the exact modified-artifact/service mapping used for rollback; verify no duplicate rollback backup/restore mechanism is introduced.
- [x] 1.2 Extend the shared transaction with an explicit rollback scope that restores modified release reference/env/unit/service states without removing retained releases or empty pre-existing deployment directories; verify existing install/upgrade rollback tests still pass and retained release directories survive failed rollback.
- [x] 1.3 Derive release manifest `task_schema_version`/`ai_usage_schema_version` metadata from source checkout constants and add a bidirectional read-only rollback schema compatibility guard using `PRAGMA user_version` (target support and previous-release recovery support), failing closed before mutation for newer/undeclared schemas and preserving database bytes/permissions; add fixture tests for incompatible task/AI schemas, migration-recovery guards, and compatible rollback.
- [x] 1.4 Refactor `do_rollback` to validate first, enter the transaction, capture previous service enabled/active states, mark only artifacts/services it actually modifies (including legacy publisher disablement and collector/AI env or unit rewrites), and commit only after successful activation and verification; add fixture test coverage proving activation failure restores exact previous release symlink, env/unit contents, retained releases, and service states.
- [x] 1.5 Document the transactional rollback behavior, retained-release preservation, bidirectional schema guard, and compatible fallback-release procedure from original source checkouts in `docs/production-deployment.md`; verify the documented flow matches the implemented transaction and fixture assertions.

## 2. Bounded post-activation health verification

- [x] 2.1 Implement bounded, configurable post-activation verification for rollback covering expected deployment service activity, loopback `/api/health` status, and applicable configured integration health without reading credentials/state or calling external providers; verify fixture tests pass for healthy startup and bounded timeout/unhealthy failure.
- [x] 2.2 Run verification before transaction commit and route any verification failure through the existing rollback restoration path, with `--no-start` skipping service mutations/probes and not claiming live health; run bounded post-recovery health verification before confirming successful recovery, and add fixture tests proving verification failure restores previous release/configuration/service states and persistent recovery-health failure prevents a success claim.
- [x] 2.3 Document the bounded verification checks, configurable timeout/attempt bounds, `--no-start` behavior, and fail-closed probe behavior in `docs/production-deployment.md`; verify described defaults/bounds match code and fixture tests.

## 3. Explicit failure reporting, recovery isolation, and preservation

- [x] 3.1 Update rollback/transaction failure reporting to identify the failing phase, failed checks or service operations, restored vs unconfirmed artifacts/service states, and sanitized manual recovery instructions while continuing independent restoration attempts and exiting non-zero on incomplete recovery; add fixture test covering recovery failure reporting and continued restoration of other artifacts.
- [x] 3.2 Add fixture preservation tests proving rollback success, activation failure, verification failure, and recovery failure leave task databases, AI usage state, credentials, local input fixtures, and seeded unrelated service units unchanged with no unrelated systemctl mutations.
- [x] 3.3 Document the explicit rollback failure/recovery procedure and manual recovery guidance in `docs/production-deployment.md`, clearly distinguishing fixture coverage from the separate native maintenance-window drills in `verify-disaster-recovery`; verify no documentation claims native drills were performed.

## 4. Integration checks

- [x] 4.1 Run `just check` and `just build` after implementation and verify all deployment fixture tests, lint, type checks, and builds pass without real systemd, sudo, network, credentials, or production paths.
- [x] 4.2 Verify `openspec/changes/verify-disaster-recovery` remains a separate active change with its native drill tasks unchecked, and run `just openspec-validate harden-deployment-recovery` in strict mode successfully.

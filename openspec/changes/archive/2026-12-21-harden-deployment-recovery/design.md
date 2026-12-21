# Design

## Context

See `proposal.md` for motivation. This design is grounded in an audit of the current deployment implementation:

- `deploy/scripts/deploy-production.sh` already has a reusable transaction for install/upgrade and AI usage configuration: `begin_install_tx` snapshots the current release symlink, unit files, environment files, account identity, and service enabled/active states; `rollback_failed_install` restores modified unit/env files, release symlink, newly created resources, and service states using `restore_tx_unit_file`, `restore_tx_env_file`, `restore_service_enablement_for_tx`, `restore_service_activity_after_rollback`, and `record_rollback_failure` accumulating `ROLLBACK_ERRORS`. `mark_install_tx_success` commits and cleans backups, and the `on_exit` trap invokes rollback on non-zero exit.
- `do_upgrade` uses that transaction and validates/stages before `activate_release`, then installs units and restarts services inside the transaction. `configure_ai_usage` reuses the same transaction with `TX_ROLLBACK_SCOPE=ai_configure` to restore only modified artifacts/services.
- `do_rollback` currently validates the target and computes migrated/legacy configuration, but then mutates outside any transaction: it may disable legacy publisher services before `activate_release`, rewrites `ai-usage-publisher.env`/`collector.env`, reinstalls AI/collector units, and restarts services without `begin_install_tx`, service-state capture, or a failure trap restoring the previous release/config/service states.
- `do_rollback` has no post-activation health verification. `do_verify` has health probes (loopback `/api/health`, collector status, service activity, integration checks), but those are read-only verification rather than bounded post-activation checks with automatic rollback.
- Rollback recovery failures are printed as a count/list by `rollback_failed_install`, but rollback itself has no recovery path or manual recovery guidance; there is no explicit rollback failure-phase reporting.
- Release manifests do not declare supported persistent database schema versions, and rollback does not inspect live task (`tasks.sqlite3`) or AI usage (`usage.sqlite3`) `PRAGMA user_version` values before switching releases.
- Existing fixture tests in `tests/deployment.test.ts` cover upgrade transactional rollback and legacy rollback via fake admin/systemctl tooling, but not rollback activation failure, post-activation health failure, or rollback recovery failure.
- `openspec/changes/verify-disaster-recovery` is the separate planning-only change for explicitly approved native maintenance-window drills (native retained-release rollback/re-upgrade, live restore, uninstall, reboot). Its disaster recovery readiness assessment and `docs/production-deployment.md` records show those native drills are unperformed; this change hardens the deterministic deployment behavior and fixture coverage without running or claiming those drills.

## Goals / Non-Goals

**Goals:**

- Reuse and extend the existing deployment transaction for rollback instead of introducing a second transaction mechanism.
- Make rollback failure recovery exact for the artifacts and service states the rollback actually modified, while leaving untouched persistent state, credentials, and unrelated services alone.
- Add bounded post-activation verification with explicit failure/recovery reporting and manual recovery instructions.
- Cover activation failure, verification failure, and recovery failure in fixture tests.

**Non-Goals:**

- No native maintenance-window drill, production deployment, credential access, sudo action, or production modification.
- No change to upgrade/install semantics beyond shared transaction helpers needed for rollback reuse, and no change to task/AI usage storage, schema, credentials, or security boundaries.
- No new application API, package, or deployment action; `verify-disaster-recovery` stays separate and its tasks remain unchecked.

## Decisions

### Reuse the existing deployment transaction with an explicit rollback scope

Extend `begin_install_tx`/`rollback_failed_install` rather than creating a parallel rollback transaction. `do_rollback` will perform all target/config/unit validation before `begin_install_tx`, then:

1. Enter the existing transaction, capturing current release symlink, unit/env backups, and service enabled/active states via `capture_service_state_for_upgrade`.
2. Mark each artifact/service as modified only when the rollback actually changes it: env files via `TX_MODIFIED_ENV_*`, unit files via `TX_MODIFIED_UNIT_*`, and services via `mark_service_modified` before disables/restarts (including legacy publisher disablement and collector/unit rewrites).
3. Keep rollback's target release directory retained: rollback never sets `TX_NEW_RELEASE_DIR` and `rollback_failed_install` must not remove retained releases or empty deployment directories in rollback scope. Existing upgrade/install behavior remains unchanged.
4. Expand the previous-state restore paths to cover rollback changes, including restoring collector/AI env content, reinstalled collector/AI unit files, and any legacy publisher service that was disabled before activation. `restore_service_enablement_for_tx` plus `restore_service_activity_after_rollback` will restore exact prior enabled/active states only for modified services; services not modified by rollback are never targeted.

Using `TX_ROLLBACK_SCOPE=rollback` (alongside existing `all` and `ai_configure`) makes retention/cleanup behavior explicit and avoids accidental removal of the target release. Recovery attempts remain independent: each artifact/service is attempted even if another fails, errors accumulate in `ROLLBACK_ERRORS`, and no retained release, state, credential, or unrelated unit is removed. Alternative rejected: a bespoke rollback backup directory would duplicate restore logic and diverge from upgrade/AI configuration behavior.

### Fail-closed database schema compatibility guard

Before entering the rollback transaction, deployment reads only `PRAGMA user_version` with `sqlite3 -readonly` for an existing task database (`TASKS_STATE_DIR/tasks.sqlite3`) and, when the target has the AI usage publisher, an existing AI usage database (`AI_USAGE_STATE_DIR/usage.sqlite3`). `package-release.sh` derives `task_schema_version` and `ai_usage_schema_version` from the selected source checkout's `SCHEMA_VERSION` constants and records them in `release.json`. Rollback requires target support at least equal to the live schema, and when the target's declared schema is newer than the live schema (it may migrate on startup), requires the current/previous release manifest to declare support for that target schema so automatic recovery remains possible. Any newer/undeclared target, missing target metadata, or unconfirmed previous-release recovery support fails before mutation with guidance to prepare a compatible fallback release rather than editing retained manifests. The check reads no rows/credentials, never opens databases writable, and fails closed on unreadable/non-SQLite files. Legacy targets without the AI usage publisher remain allowed to preserve/disable that state because the target does not open that database; task databases are checked whenever present. Alternative rejected: assuming old manifests are compatible or allowing one-way migrations would risk stranding automatic recovery on an incompatible schema.

### Bounded post-activation rollback health verification

After activation/config/unit changes and service changes, rollback runs a bounded verification loop before `mark_install_tx_success`. Bounds are configurable (for implementation: timeout/attempts and interval, with conservative validated defaults such as 30 seconds total, 1 second interval, capped attempts; no unbounded loops). Verification performs:

- Expected service activity for rollback's applicable deployment services: API and collector active; workspace publisher enabled/active when the target supports it and disabled/inactive for legacy targets; Docker publisher matches whether Docker bridge configuration remains active and target supports it; AI usage publisher matches whether enabled config and target support it. Only deployment services are checked.
- Loopback API `/api/health` returns healthy `status: "ok"` using the configured loopback host/port from validated API env and bounded request timeouts. Missing required probe capability (for example unavailable curl) fails closed as a verification failure rather than silently passing.
- Applicable configured integration health checks derived from validated env without provider network calls or credential reads (for example collector status/API contract and enabled services being active). Verification must not read credentials, state contents, or modify files.

Verification failure (including timeout) calls the existing failure path so the transaction restores previous release/config/service states and exits non-zero. After automatic recovery, the same bounded loop verifies the restored previous service enabled/active states and loopback API health; recovery health failure is recorded as a recovery failure and prevents printing a successful recovery confirmation. `--no-start` skips service state mutations and live service health probes, only validating the file/release transaction and explicitly not claiming live health. Alternative rejected: a one-shot service active check misses startup races and skipping post-recovery verification can falsely report recovery success; reusing full `verify` would fail on manual host prerequisites and unrelated checks not caused by rollback.

### Failure reporting and manual recovery guidance

`record_rollback_failure` and `rollback_failed_install` will retain all recovery errors and report, on any activation, verification, or recovery failure: the failing phase, failing check/service operation, which previous artifacts/service states were restored, which could not be confirmed restored, and sanitized manual recovery instructions (stop affected deployment services, inspect/reinstall deployment-owned env/unit/release state from documented backups or retained releases, restore previous service enablement/activity, run read-only status/verify). Reports must not include secrets, state contents, or credentials. Exit status is non-zero whenever verification or recovery is incomplete; success is never reported on failure. Reporting happens after all independent recovery attempts so earlier failures do not suppress later restoration or reporting.

### Fixture regression coverage

Extend `tests/deployment.test.ts` using existing temporary roots, fake admin/systemctl commands, and fixture releases. Add fixture-only failure injection/health probe seams (for example a PATH-injected fake curl or bounded verification env plus existing fake systemctl fail toggles) to deterministically test:

- Activation failure after release/config changes restores previous release symlink, env/unit files, and exact enabled/active states, including reversing legacy publisher disable.
- Verification failure (unhealthy API/health timeout or missing expected service activity) triggers restoration and explicit failure output.
- Recovery failure during restoration reports all recovery failures and manual guidance, continues independent restoration steps, and does not touch task/AI usage state markers, credential/local input fixtures, or seeded unrelated service units.
- Successful rollback still preserves state/credentials/unrelated services and never reports fake native drill success.

Tests assert log/state transitions and use no real systemd, sudo, network, credentials, or production paths. Native maintenance-window drills remain in `verify-disaster-recovery` and are not executed or marked by these tests.

## Risks / Trade-offs

- **Reusing transaction state for rollback could accidentally delete retained releases or pre-existing dirs** → Use explicit rollback scope that skips new-release removal and empty deployment-dir cleanup; tests assert retained releases remain.
- **Health verification could be too strict and block valid rollback on optional integrations or manual prerequisites** → Check only deployment service activity and validated configured loopback/integration health, with bounded configurable retries; skip live checks for `--no-start`; do not call provider APIs or require Tailscale/Docker host prerequisites.
- **Recovery failure could leave a partially restored deployment or mask errors** → Continue independent restoration attempts, accumulate all failures, explicitly report unconfirmed artifacts/service states and manual recovery guidance, and exit non-zero; never claim success.
- **Health/verification probes could expose secrets or mutate state** → Use sanitized service/status checks and loopback health only; never read credentials/state contents or write state paths.
- **Transaction complexity could change upgrade/install behavior** → Keep existing transaction defaults for install/upgrade/AI config; rollback-specific retention/cleanup branches are scoped and covered alongside existing fixture suite.
- **Schema check could mutate databases or reject legacy manifests** → Use read-only `PRAGMA user_version` only, fail closed on unreadable/unknown compatibility, document the backup/restore or compatible-target recovery path, and add fixture tests for incompatible task/AI schemas before mutation.

## Migration Plan

1. Implement rollback transaction reuse, explicit rollback scope, and service/artifact tracking in `deploy/scripts/deploy-production.sh`; keep install/upgrade/AI configure behavior covered by existing tests.
2. Add bounded post-activation verification and explicit failure/recovery reporting plus manual recovery documentation in `docs/production-deployment.md`.
3. Add fixture regression tests for activation failure, verification failure, recovery failure, bidirectional schema migration guards, and fallback release packaging while preserving state/credentials/unrelated services; run repository quality gates (`just check`, `just build`) without deploying or executing native drills.
4. Keep `verify-disaster-recovery` unchanged and its native drill tasks unchecked; native maintenance-window drills remain a separate explicitly approved operator activity.

No data migration or rollback of this change's behavior is required; a failed rollback transaction restores the previous deployment state.

## Open Questions

- None affecting scope or specs; exact configurable defaults for verification timeout/interval can be chosen within the documented conservative bounds during implementation.

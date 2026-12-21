# Proposal

## Why

Production rollback currently validates the target release before activation, but it does not reuse the deployment transaction used by upgrade/configure, does not restore the previous release, environment/unit configuration, and service states when activation or restart fails, and performs no bounded post-activation health verification. The disaster recovery readiness assessment and `verify-disaster-recovery` change identify rollback failure handling and health checks as untested gaps; this change hardens the reusable deployment behavior while keeping disruptive native maintenance-window drills in the separate `verify-disaster-recovery` change.

## What Changes

- Make retained-release rollback transactional by reusing the existing deployment transaction backup/restore primitives instead of adding a parallel mechanism, so rollback activation failures restore the previous release symlink, environment files, unit files, and exact previous service enablement/activity states.
- Prevent unsafe rollback across incompatible task or AI usage database schemas by validating live database schema versions read-only against schema metadata declared by the target release before any mutation, failing closed when compatibility cannot be confirmed.
- Preserve persistent task and AI usage state, credentials, and unrelated services throughout normal rollback, failed rollback, and recovery; deployment must not migrate, delete, replace, or grant access to those artifacts or target unrelated service units.
- Add bounded post-activation health verification for rollback (service activity, loopback API health, and applicable configured integrations), failing the transaction and triggering restoration when verification does not pass within configured bounds.
- Report activation, verification, and recovery failures explicitly with clear operator recovery instructions instead of claiming success or leaving a silent partial state; recovery itself restores only artifacts/services changed by the rollback transaction.
- Add deployment fixture regression coverage for rollback activation failures, post-activation verification failures, and rollback recovery failures, including state/credential/unrelated-service preservation.
- Document the rollback transaction, health-verification bounds, failure reporting, and manual recovery procedure in production deployment documentation.
- Keep native maintenance-window drills (retained-release rollback/re-upgrade, live restore, uninstall, reboot) in `verify-disaster-recovery`; this change does not execute them, deploy, or access credentials or production.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `deployment-operations`: Add transactional rollback restoration, bounded post-activation verification, persistent-state/credential/unrelated-service preservation, explicit failure/recovery reporting, and rollback failure regression-test requirements.

## Impact

- `deploy/scripts/deploy-production.sh` rollback transaction and post-activation verification logic, reusing existing `begin_install_tx`/`restore_*`/`record_rollback_failure` primitives.
- `tests/deployment.test.ts` fixture-based regression tests; no real systemd, sudo, network, credentials, or production paths.
- `docs/production-deployment.md` rollback and recovery instructions.
- No application API/schema/database change, new capability, packaging change, automatic deployment, credential access, or production modification is included in planning. `verify-disaster-recovery` remains a separate active change for native maintenance-window drills.

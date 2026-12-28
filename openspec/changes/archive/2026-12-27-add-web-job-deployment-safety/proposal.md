# Proposal

## Why

The authenticated single-operator web Jobs feature is implemented but disabled by default, and `docs/production-deployment.md` records an explicit blocking prerequisite before production opt-in: release manifests declare `task_schema_version` and `ai_usage_schema_version` with automated rollback compatibility guards, but do not declare `job_schema_version` or guard deployment transitions across `jobs.sqlite3` schema versions. Without fail-closed upgrade/rollback guards, state preservation, owner-safe backup/restore, and explicit operator-controlled activation procedures, enabling Jobs in production could strand or damage job state, credentials, or unrelated Tasks/AI Usage state.

## What Changes

- Derive `job_schema_version` in `release.json` from `SCHEMA_VERSION` in `crates/api/src/jobs/store.rs` during packaging, and validate manifest schema metadata during packaging, staging, install, upgrade, validate, and rollback. Preserve legacy retained releases that lack the field.
- Add fail-closed deployment schema compatibility guards for `jobs.sqlite3` on both upgrade and rollback, regardless of `MOTO_JOBS_ENABLED`: reject incompatible or unknown live/target/previous-recovery schema versions when a Jobs database exists, while preserving compatibility with older retained releases when no Jobs database exists.
- Preserve the Jobs database, `MOTO_JOBS_*` credential configuration, API-user ownership, `0700`/`0600` permissions, and WAL/SHM sidecar boundaries through install, upgrade, rollback, disablement, and default uninstall without migration, deletion, or credential exposure.
- Reuse the Tasks/AI Usage disaster-recovery pattern for owner-UID online SQLite backup, integrity/foreign-key/schema verification, and isolated restore of `jobs.sqlite3`; root never opens a live production database and no job instructions, session secrets, or credential values are printed.
- Keep Jobs disabled by default and define explicit operator-controlled activation, disablement, credential rotation, and sanitized verification modeled on the existing Tasks activation transaction (canonical HTTPS origin, trust acceptance, Argon2id PHC credential file, conditional API state-directory directive, bounded verification, transactional rollback on failure), without adding privileges, listeners, or execution paths.
- Add regression fixtures covering missing/malformed metadata, incompatible/unknown schemas, legacy releases, rollback refusal, failed transactions, state/credential preservation, default-disabled behavior, and owner-safe backup/restore.

**BREAKING**: None for existing Tasks, AI Usage, collector, publisher, or manual `moto-workspace-operator` contracts. Deployment defaults remain disabled; opt-in Jobs activation is an additive operator-only path.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `production-packaging`: Add `job_schema_version` manifest metadata derived from the Jobs store schema constant, packaging and deployment validation of that metadata, and legacy-release compatibility without modifying retained manifests.
- `deployment-operations`: Add fail-closed Jobs upgrade/rollback schema guards, Jobs state/credential/ownership preservation, owner-safe backup and isolated restore procedures, explicit operator-controlled Jobs activation/disablement/credential rotation/verification, and regression fixture requirements.

## Impact

- `deploy/scripts/package-release.sh`, `deploy/scripts/deploy-production.sh`, `deploy/systemd/moto-dev-center-api.service`, `deploy/systemd/api.env.example`, `deploy/scripts/check-binary-compat.sh` (as needed by validation), `scripts/dr-backup-verify.py`, `justfile` (`deploy-check`).
- `tests/deployment.test.ts`, `tests/dr_backup_verify_fixtures.py`, `crates/api/tests/jobs_*`, `crates/api/src/jobs/store.rs` tests; `docs/production-deployment.md` and `README.md` runbook updates.
- Preserves loopback-only API binding, Tailscale Serve tailnet-only HTTPS, strict systemd isolation, disabled-by-default credentials/bridges, the creation-only manual `moto-workspace-operator` CLI, side-effect-free manual handoff reads, and the absence of executor, shell execution, agent launch, Docker/tmux/SSH-agent grants, ACLs, or automatic deployment.
- Planning artifacts only under `openspec/changes/add-web-job-deployment-safety/`; no production access, deployment, Jobs activation, commit, or archive.

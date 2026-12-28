# Tasks

## 1. Release manifest job schema metadata

- [x] 1.1 Derive `job_schema_version` in `deploy/scripts/package-release.sh` using `extract_schema_version` on `crates/api/src/jobs/store.rs` and write it as a positive integer into `release.json` covered by `SHA256SUMS`; verify `tests/deployment.test.ts` `packageRelease` fixtures assert the exact integer equals `SCHEMA_VERSION` and that a missing/malformed source constant fails packaging.
- [x] 1.2 Add strict single-key integer `job_schema_version` validation to `validate_release_manifest`/`validate_release_structure` and `stage` in `deploy/scripts/deploy-production.sh` without requiring the field in legacy manifests; verify fixture tests reject missing, duplicate, quoted, zero, negative, and non-numeric values before publication or release switch while accepting retained legacy manifests.

## 2. Owner-safe Jobs schema reader and fail-closed deployment guards

- [x] 2.1 Add a reviewed root-owned Python 3 stdlib helper (for example `deploy/scripts/read-jobs-schema-version.py`) that verifies regular non-symlink owner-only `jobs.sqlite3` and sidecars, runs as the existing database owner UID/GID with `mode=ro&query_only=ON`, prints only `PRAGMA user_version`, and never creates root-owned sidecars or prints row contents; verify fixture/unit tests assert owner-UID execution, no root-owned sidecars, sanitized output, and fail-closed symlink/ownership/mode rejection.
- [x] 2.2 Generalize `validate_rollback_schema_compatibility` into a pre-mutation compatibility check called by `do_install`, `do_upgrade`, `do_rollback`, and `do_validate`, adding a Jobs block gated solely on `jobs.sqlite3` existence (not `MOTO_JOBS_ENABLED`) that checks target and previous-recovery `job_schema_version` and rejects incompatible, unknown, missing, or forward-migration-unsafe targets before any mutation; verify `tests/deployment.test.ts` cases for incompatible/unknown schemas with Jobs enabled and disabled, forward migration beyond previous support, and unchanged legacy releases when no Jobs database exists.
- [x] 2.3 Add a `crates/api/src/jobs/store.rs` unit test asserting a failed transactional migration leaves `PRAGMA user_version`, schema, and rows unchanged alongside the existing newer-schema fail-closed test; verify `cargo test -p moto-dev-center-api jobs` passes.

## 3. Jobs state, credential, and permission preservation

- [x] 3.1 Add `JOBS_STATE_DIR` (default `/var/lib/moto-dev-center-jobs`, with `MOTO_DEPLOY_JOBS_STATE_DIR` and `MOTO_DEPLOY_TEST_NONROOT_ROOT` fixture overrides) and `validate_jobs_state_directory_existing` checking API-user `0700` directory and `0600` regular non-symlink `jobs.sqlite3`/`-wal`/`-shm` files; verify fixture tests reject unsafe symlink, ownership, and mode states before any release or service mutation without printing contents.
- [x] 3.2 Keep `migrate_api_env_content` additive for `MOTO_JOBS_*` keys and add conditional `@API_JOBS_STATE_DIRECTIVE@` / `@API_JOBS_STATE_MODE_DIRECTIVE@` rendering in `deploy/systemd/moto-dev-center-api.service` and `render_unit`; verify fixture tests assert byte-for-byte preservation of `jobs.sqlite3`, sidecars, directory ownership/modes, credential configuration, and unrelated services through install, upgrade, rollback, failed upgrade/rollback transactions, and default uninstall with no implicit Jobs enablement or new grants.

## 4. Owner-safe Jobs backup and isolated restore

- [x] 4.1 Extend `scripts/dr-backup-verify.py` with optional `--jobs-db`, `--expected-jobs-schema`, and `--expected-jobs-owner` so the existing owner-UID online backup, root-owned protected snapshot, SHA-256/integrity/foreign-key/`user_version` validation, and guarded isolated restore pipeline covers `jobs.sqlite3` without changing two-database invocations; verify `tests/dr_backup_verify_fixtures.py` cases for committed WAL backup, isolated restore, preserved prior backups, bounded abort, no root-owned sidecars, and no secret or job-instruction output, and add the new helper to `justfile` `deploy-check` syntax/AST checks.
- [x] 4.2 Replace the root `sudo sqlite3 ... ".backup"` Jobs runbook in `docs/production-deployment.md` with the owner-UID online backup, `dr-backup-verify.py` validation, and isolated temporary-directory restore procedure, explicitly stating no root opens live SQLite databases and live Jobs database replacement is out of scope; verify documentation assertions in `tests/deployment.test.ts` and `tests/dr_uninstall_runbook_test.py` pass and reference no root live-database backup command.

## 5. Explicit operator-controlled Jobs activation, disablement, and rotation

- [x] 5.1 Add `configure --enable-jobs` / `--disable-jobs` transactional flows in `deploy/scripts/deploy-production.sh` requiring one canonical HTTPS origin, canonical absolute worktree root, root-owned `0600` Argon2id PHC credential file (validated without printing values), explicit Tailnet/single-operator trust acceptance, bounded TTL defaults, and API-owned `0700` Jobs state directory provision/validation with exact rendered unit directive and `systemd-analyze verify`; verify fixture tests assert default-disabled install/upgrade, refusal of missing/invalid/plaintext/over-budget inputs, transactional activation, bounded API-only verification, failed-activation restoration of prior API artifacts/service state, and disablement preserving Jobs data and credential source file.
- [x] 5.2 Add `configure --rotate-jobs-credential --jobs-credential-file` and extend `status`/`verify` with sanitized Jobs reporting (disabled/enabled state, canonical-origin presence, state directory ownership/mode/symlink safety, unit isolation, cross-service denial) that fails closed on unsafe state; verify fixture tests assert only the managed PHC key is replaced, only the API restarts, no plaintext/old hash/origin secret appears in arguments or output, no database contents are read or printed, and unsafe state fails verification.

## 6. Integration validation and documentation alignment

- [x] 6.1 Update `docs/production-deployment.md` and `README.md` to reflect implemented `job_schema_version` manifest metadata, owner-safe schema guards, backup/isolated restore, and explicit opt-in activation while leaving native activation, security verification, live restore, uninstall, and reboot drills as separate explicitly approved unperformed work; verify documentation/static assertions in `just deploy-check` pass with no native verification claim.
- [x] 6.2 Run `just deploy-check`, `just check`, and `just build`; verify all fixture and Rust regression cases pass, no production services, host paths, credentials, or Jobs database are touched, and no `MOTO_JOBS_ENABLED=true` activation occurs in repository automation.

## Workflow follow-up

- Native production activation, security verification, backup/restore, rollback, uninstall, and reboot drills require separate explicit operator approval and a documented maintenance window; they are not performed or claimed by this change.
- Archive the change only after separate project review approval.

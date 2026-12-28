# Jobs deployment safety — implementation and fixture acceptance evidence

**Change:** `add-web-job-deployment-safety` (archived as `2026-12-27-add-web-job-deployment-safety`)
**Implementation status:** 13/13 tracked tasks complete; 4/4 planning artifacts complete; delta specs synced to `deployment-operations` and `production-packaging`.
**Native production status:** **NOT VERIFIED.** No production host access, sudo, deployment, Jobs activation, live database access, native backup drill, live restore, uninstall drill, or reboot drill was performed or claimed. All evidence below is repository-local, isolated fixture, and static-source evidence.

## Implemented safeguards

- `deploy/scripts/package-release.sh` derives `job_schema_version` from `SCHEMA_VERSION` in `crates/api/src/jobs/store.rs` and includes `release.json` in `SHA256SUMS`.
- `deploy/scripts/deploy-production.sh` strictly validates single-key positive-integer `job_schema_version` in packaged/staged releases while tolerating legacy retained manifests, and runs owner-UID read-only `PRAGMA user_version` checks (`deploy/scripts/read-jobs-schema-version.py`) before any install, upgrade, rollback, validation, or Jobs activation mutation. The Jobs check is gated on `jobs.sqlite3` existence, not `MOTO_JOBS_ENABLED`; missing, malformed, unknown, incompatible, or forward-migration-unsafe declarations fail closed. Existing Tasks and AI Usage rollback guards are unchanged.
- Install, upgrade, rollback, disablement, and default uninstall preserve `jobs.sqlite3`, WAL/SHM sidecars, `0700`/`0600` API-user ownership and modes, and managed `MOTO_JOBS_*` credential configuration without migration, deletion, or permission changes.
- `configure --enable-jobs`, `--disable-jobs`, and `--rotate-jobs-credential` are explicit transactional operator commands with canonical HTTPS origin, canonical worktree root, root-owned `0600` Argon2id PHC credential file (never passed in argv or printed), Tailnet/single-operator trust acceptance, `0700` API-owned state directory, exact conditional `StateDirectory` rendering, `systemd-analyze verify`, bounded loopback verification, exact prior-state restoration on failure, and sanitized `status`/`validate`/`verify` reporting. Default deployment keeps `MOTO_JOBS_ENABLED=false`.
- `scripts/dr-backup-verify.py` supports `--jobs-db`, `--expected-jobs-schema`, `--expected-jobs-owner`, and `--jobs-only` with owner-UID online backup, root-owned protected snapshots, integrity/foreign-key/`user_version`/SHA-256 checks, and guarded isolated restore. Root never opens a live production database. Reviewed verifier hash: `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`, provisioned conditionally into the new `/usr/local/lib/moto-dev-center/dr-review-jobs-v1` directory; earlier reviewed copies (`dr-review`, `dr-review-v2`, `dr-review-v7`, `dr-review-v8`) and historical evidence are preserved untouched.

## Fixture and quality-gate evidence (2026-12-27)

| Gate | Result |
| --- | --- |
| `just deploy-check` | Passed: 103/103 `tests/deployment.test.ts` cases (2105 expectations), including missing/malformed/duplicate `job_schema_version`, incompatible/unknown/forward-migration-unsafe Jobs schemas with Jobs enabled and disabled, legacy-release compatibility with and without `jobs.sqlite3`, failed upgrade/rollback/activation transactions, credential rotation, state/credential/ownership preservation, default-disabled behavior, owner-safe backup documentation assertions, and no secret/job-instruction output. |
| Python DR/schema fixture suites | Passed: 48/48 total — `dr_backup_verify_fixtures.py` 20 (including committed WAL backup, isolated restore, `--jobs-only`, preserved prior backups, bounded abort, no root-owned sidecars, sanitized output), `read_jobs_schema_version_fixture.py` 4, `dr_live_task_restore_fixtures.py` 4, `dr_live_task_restore_helper_test.py` 11, `dr_live_task_restore_acceptance_test.py` 6, `dr_uninstall_runbook_test.py` 3. |
| `cargo test --workspace` | Passed: 383/383, including `crates/api/src/jobs/store.rs::tests::failed_migration_rolls_back_transaction_without_changing_schema_or_rows` and `crates/api/tests/jobs_acceptance_matrix.rs::source_audit_confirms_no_execution_or_privileged_access` (asserting no deploy asset auto-enables `MOTO_JOBS_ENABLED=true`). |
| `just check` | Passed: rustfmt, Prettier, ESLint, clippy, Rust tests, 268/268 frontend tests, `svelte-check` 0 errors/0 warnings. |
| `just build` | Passed: release Rust build and static SPA build. |
| `openspec validate add-web-job-deployment-safety --strict` | Passed (before and after sync/archive). |

Fixture tests mock privilege-drop paths and fake `systemctl`/`curl`; they verify code paths only and **do not** prove native UID isolation or live production security. No native fixture acceptance harness was executed on the host.

## Retained native activation prerequisites (all unverified)

Before enabling `MOTO_JOBS_ENABLED=true` in production, an operator must separately approve, execute, and record:

1. **Genuinely schema-compatible retained rollback release:** prepare/stage a release declaring the live `job_schema_version` before first Jobs activation; if deriving from an older original source checkout, package under a new release name without editing retained manifests or checksums. Rollback to a legacy release without `job_schema_version` is refused once `jobs.sqlite3` exists.
2. **Fresh production baseline and verified backups:** capture a read-only baseline of release, services, configuration presence, and isolation; verify owner-only online backups (Tasks/AI Usage and, when present, Jobs) with integrity/foreign-key/schema checks and isolated restore before any mutation.
3. **Reviewed Jobs backup verifier provisioning:** conditionally install hash-pinned `dr-review-jobs-v1` (`0700 root:root` dir, `0500 root:root` file), verify SHA-256 `2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045`, and never overwrite earlier reviewed copies.
4. **Tailnet-only access verification:** confirm restrictive Tailnet policy, Tailscale Serve HTTPS to the loopback API, Funnel/public listeners disabled, and no new listener, CORS, or public exposure.
5. **Explicit Jobs activation approval:** separately approve `deploy-production.sh configure --enable-jobs ...` with a root-owned `0600` Argon2id PHC file, canonical HTTPS origin, canonical worktree root, trust acceptance, bounded endpoint/security checks, and documented rollback-of-activation criteria.
6. **Native authentication and credential rotation verification:** confirm live login, session/CSRF/Origin rejection, bounded Argon2id behavior, `configure --rotate-jobs-credential` session revocation, and no credential or job-instruction leakage in argv, logs, or outputs.

### Pre-activation backups vs. the first Jobs database backup after activation

When Jobs has never been activated, `jobs.sqlite3` does not yet exist. Pre-activation backups therefore cover only existing `tasks.sqlite3`, `usage.sqlite3`, and configuration/service baselines, using `dr-backup-verify.py` without `--jobs-only` (or `--jobs-db` omitted). A successful pre-activation backup is **not** evidence of a Jobs database backup. After explicit Jobs activation, take the **first Jobs database backup** with `--jobs-only --jobs-db /var/lib/moto-dev-center-jobs/jobs.sqlite3 --expected-jobs-schema <live user_version> --expected-jobs-owner moto-dev-center-api` from the reviewed `dr-review-jobs-v1` copy, verify integrity/foreign-key/schema and isolated restore, and record its distinct label, SHA-256, and owner/worker UID evidence. Only that post-activation backup can support later Jobs recovery; isolated restore evidence is not live Jobs database replacement evidence.

See `docs/production-deployment.md` for the full operator runbook, including compatible fallback release preparation and owner-safe backup/restore procedures.

# Design

## Context

See `proposal.md` for motivation and the two delta specs for the behavior contract.

Observed current state:

- `crates/api/src/jobs/store.rs` defines `pub const SCHEMA_VERSION: i64 = 1`, validates `PRAGMA user_version` in `0..=SCHEMA_VERSION` before opening, applies `MIGRATIONS` in an `IMMEDIATE` transaction, and refuses newer schemas with `StoreError::SchemaIncompatible`.
- `deploy/scripts/package-release.sh` derives `TASK_SCHEMA_VERSION` and `AI_USAGE_SCHEMA_VERSION` with `extract_schema_version` from source constants and writes `release.json` + `SHA256SUMS`. Retained releases lack `job_schema_version`.
- `deploy/scripts/deploy-production.sh` validates manifests in `validate_release_manifest`, checks rollback schema compatibility for `tasks.sqlite3` and `usage.sqlite3` in `validate_rollback_schema_compatibility` using `sqlite3 -batch -readonly` as root, templates API state-directory grants in `render_unit`, and offers transactional `configure --enable-tasks`/`--disable-tasks` via `begin_tasks_configure_tx`/`rollback_tasks_configure`. No `MOTO_JOBS_*` key, jobs path, or jobs directive exists in deployment scripts or systemd templates.
- `scripts/dr-backup-verify.py` implements a root coordinator / existing-owner worker online backup with `mode=ro&query_only=ON`, root-owned hash-verified protected backups, integrity/foreign-key/schema checks, and guarded isolated restore; it currently targets only tasks and AI usage. `scripts/dr-live-task-restore.py` is a separate live-replace helper.
- `docs/production-deployment.md` documents a root `sudo sqlite3 ... ".backup"` command for Jobs and explicitly records the missing `job_schema_version` manifest metadata, automated guards, and fresh native activation/security verification as blockers.

Constraints: manual operator-only production actions, no automatic deployment or activation, no root-opened live databases in the new Jobs procedures, no secret or job-instruction output, no new privileges, and Tasks/AI Usage safeguards unchanged.

## Goals / Non-Goals

**Goals:**

- Make Jobs schema state legible to deployment tooling across packaging, install, upgrade, rollback, and staging with strict fail-closed behavior.
- Reuse the Tasks/AI Usage transactional deployment and owner-UID disaster-recovery patterns for Jobs without changing their semantics.
- Provide an explicit, sanitized, reversible operator activation/disablement/rotation path while keeping default deployment disabled.

**Non-Goals:**

- No live production Jobs database replacement or restore drill in this change (isolated restore verification only, matching the AI Usage DR boundary).
- No changes to `moto-workspace-operator`, job execution, automatic workspace creation, shells, agent launch, Docker/tmux/SSH-agent grants, accounts, ACLs, listeners, or CORS.
- No native production deployment, native activation, backup drill, commit, or archive; no claim of native verification.

## Decisions

### 1. Manifest metadata derived from source and strictly validated

- `package-release.sh` adds `JOBS_SCHEMA_VERSION="$(extract_schema_version "$SOURCE_REPO/crates/api/src/jobs/store.rs" "job")"` and writes `"job_schema_version": ${JOBS_SCHEMA_VERSION}` into `release.json` (covered by `SHA256SUMS`).
- `deploy-production.sh` `validate_release_manifest` gains an awk-based strict check for `job_schema_version`: exactly one top-level `"job_schema_version"` key, unquoted non-negative integer syntax (`^[1-9][0-9]*$` with a bounded upper limit), no duplicate key, and valid surrounding JSON object. No `jq` dependency is introduced.
- Legacy retained manifests without the field stay valid for structure/checksum checks. Compatibility is decided solely by the live-database guards.

**Alternatives considered:** hardcoding a version in deployment scripts (rejected: drifts from `SCHEMA_VERSION`); requiring the field in all legacy manifests (rejected: would invalidate retained releases and require editing their checksums); adding `jq` (rejected: new host tool prerequisite).

### 2. Unified fail-closed schema guard for upgrade, install, and rollback

- Generalize `validate_rollback_schema_compatibility` into `validate_release_schema_compatibility <target_dir> <target_has_ai_usage_publisher>` invoked before mutation in `do_rollback`, `do_upgrade`, and `do_install`; `do_validate` calls the same read-only check when a deployment is present.
- Keep existing Tasks and AI Usage guard logic and error wording intact so current fixtures and safeguards remain unchanged.
- Add a Jobs block gated **only** on existence of `JOBS_STATE_DIR/jobs.sqlite3` (or symlink), never on `MOTO_JOBS_ENABLED`:
  - `JOBS_STATE_DIR="${MOTO_DEPLOY_JOBS_STATE_DIR:-/var/lib/moto-dev-center-jobs}"`, with a `MOTO_DEPLOY_TEST_NONROOT_ROOT` fixture override mirroring `TASKS_STATE_DIR`.
  - Read the live version with `read_jobs_schema_version`: preflight verifies regular non-symlink file, API-user ownership, `0600` mode, non-symlink parent path, and owner-owned sidecars, then executes a reviewed root-owned Python 3 stdlib helper as the existing database owner UID/GID (`setpriv --reuid --regid --clear-groups`, or direct execution when already the owner in fixture mode) using SQLite URI `mode=ro&query_only=ON` and printing only the `PRAGMA user_version` integer. Root never opens the live database as a SQLite connection and never creates root-owned WAL/SHM sidecars.
  - Require a valid `job_schema_version` in the target manifest; reject if missing, duplicated, non-integer, non-positive, or unreadable.
  - Reject if live version > target version (incompatible), or if target version > live version and the currently active release lacks a valid `job_schema_version` or declares a version lower than target (would strand automatic recovery after a forward migration).
  - Unknown/out-of-range `user_version` values fail closed; no database contents are read.
  - When no Jobs database exists, older releases without `job_schema_version` remain fully usable and no Jobs database is created.
- On refusal, print sanitized version numbers and recovery guidance ("prepare a compatible fallback release from the original source checkout using `package-release.sh`; do not edit retained manifests"), and exit before any symlink, env, unit, service, or file mutation.

**Alternatives considered:** continuing to call `sqlite3 -readonly` as root for Jobs (rejected: violates "never open production databases as root"); gating the guard on `MOTO_JOBS_ENABLED` (rejected: a disabled deployment can still hold an existing Jobs database that a future activation must be able to open).

### 3. State and credential preservation

- `migrate_api_env_content` is additive only and never introduces or clears `MOTO_JOBS_*` keys during install/upgrade/rollback.
- `render_unit` adds conditional `@API_JOBS_STATE_DIRECTIVE@` / `@API_JOBS_STATE_MODE_DIRECTIVE@` substitutions (empty unless explicitly enabled) without changing Tasks or collector/bridge directives.
- `do_uninstall` continues to remove only deployment-owned units (and explicitly selected `--purge-release-root` / `--remove-accounts` artifacts) and never touches `JOBS_STATE_DIR`, `jobs.sqlite3`, sidecars, `api.env` credentials, or `TASKS_STATE_DIR`. Default uninstall preserves Jobs state; destructive flags remain separately approved per existing disaster-recovery specs.
- `validate_jobs_state_directory_existing` mirrors `validate_task_state_directory_existing` for `0700` API-owned dir and `0600` API-owned `jobs.sqlite3`/`-wal`/`-shm` regular non-symlink files; unsafe state aborts before mutation without printing contents.

### 4. Owner-safe backup and isolated restore

- Extend `scripts/dr-backup-verify.py` with optional `--jobs-db` (default `/var/lib/moto-dev-center-jobs/jobs.sqlite3`), `--expected-jobs-schema` (default `1`, kept in sync with `SCHEMA_VERSION`), and `--expected-jobs-owner`. When `--jobs-db` is supplied, add `("jobs", ...)` to the target tuple so the existing coordinator/worker pipeline produces an owner-UID online backup, root-owned protected `0600` no-follow snapshot with SHA-256, `integrity_check`, `foreign_key_check`, `user_version`, and guarded isolated restore validation. Existing two-database invocations and fixture expectations remain unchanged.
- Replace the root `sudo sqlite3 ... ".backup"` instruction in `docs/production-deployment.md` with the owner-UID backup + verifier procedure using a private `0700` owner-owned staging directory, root-owned protected backup storage, bounded timeouts, and no row/secret output.
- Document isolated temporary-directory restore verification (restore into `mktemp -d` `0700` owned by API user, verify integrity/schema, remove only that temporary directory) and explicitly state that live Jobs database replacement is out of scope and not claimed.
- Add the new Python script to `justfile` `bash -n`/AST and fixture checks; keep `dr-backup-verify.py` fixture tests asserting no root-owned sidecars and no sensitive output.

### 5. Explicit operator activation, disablement, and credential rotation

- Reuse the Tasks `configure` transaction pattern with `--dry-run`/`--no-start` support and new mutually exclusive options:
  - `configure --enable-jobs --jobs-trusted-origin <https-origin> --jobs-worktree-root <canonical-dir> --jobs-credential-file <path> --accept-single-operator-tailnet-trust`
  - `configure --disable-jobs`
  - `configure --rotate-jobs-credential --jobs-credential-file <path>`
- Credential literals are never accepted on argv or logged. The operator supplies a root-owned `0600` regular non-symlink file containing only the Argon2id PHC string; deployment validates PHC syntax and bounds matching the API (`argon2id$v=19$`, memory 32768..262144 KiB, t 1..10, p 1..4, salt >= 16 bytes, hash >= 32 bytes, <= 512 chars, single line) without printing the value, and writes it to root-owned `0640` `api.env` via the existing atomic `write_root_env_file` helper.
- Activation validates one canonical HTTPS origin (reusing `validate_production_task_origin`), canonical absolute non-symlink `MOTO_JOBS_WORKTREE_ROOT` (advisory preview root only; no write grant), explicit trust acceptance, bounded TTL/Argon2 defaults from `crates/core/src/jobs.rs`, and the `0700` API-owned Jobs state directory; renders the conditional API `StateDirectory` directive, checks it with `systemd-analyze verify`, and restarts only `moto-dev-center-api`.
- `begin_jobs_configure_tx` / `rollback_jobs_configure` capture exact prior `api.env`, `UNIT_API`, API enabled/active state, and whether the state directory was created; on any failure, restore only those artifacts and prior service states while preserving `jobs.sqlite3`, credentials, and unrelated services.
- Bounded post-activation verification checks loopback `/api/health` `200 ok`, `/api/auth/session` `authenticated: false`, `/api/jobs` `401`, unchanged Tasks/AI Usage endpoints, and JSON 404 for `/api/workspace-operations/*`.
- Disablement clears managed `MOTO_JOBS_*` keys and the conditional unit directive, restarts only API, and preserves `jobs.sqlite3`, state directory, permissions, and the operator's separate credential file.
- Rotation replaces only the managed PHC key and restarts API so `revoke_sessions_except_credential` invalidates sessions bound to the prior `credential_hash_digest`; destruction of superseded operator secret material remains a documented manual step.

**Alternatives considered:** passing `--jobs-passphrase-hash <PHC>` on argv (rejected: credential leakage via process list and logs); pure manual `api.env` editing without transactional verification (rejected: misses the Tasks pattern and fails-closed runtime checks); activating by default (rejected: explicit boundary requirement).

### 6. Regression coverage strategy

- `tests/deployment.test.ts` extends fixture helpers with `JOBS_STATE_DIR`, job-capable release manifests, and synthetic `jobs.sqlite3` files built with `sqlite3`:
  - packaging and staging missing/malformed/duplicate/string/non-positive `job_schema_version`;
  - upgrade/rollback refusal for incompatible, unknown, and forward-migration-unsafe Jobs schemas with Jobs enabled **and** disabled;
  - legacy releases without metadata accepted only when no Jobs database exists;
  - exact byte, ownership, mode, sidecar, credential, and unrelated-service preservation across upgrade, rollback, failed transactions, activation failure, and default uninstall;
  - activation refusals, transactional activation/disablement/rotation, and sanitized verification with secret-leak assertions.
- `crates/api/src/jobs/store.rs` adds a failed transactional migration test proving rollback leaves `user_version` and rows unchanged alongside the existing newer-schema fail-closed test.
- `tests/dr_backup_verify_fixtures.py` adds Jobs backup/integrity/isolated-restore and unsafe-condition cases with no sensitive output.

### Assumptions

- Default production Jobs state directory is `/var/lib/moto-dev-center-jobs` with fixture override via `MOTO_DEPLOY_JOBS_STATE_DIR` and `MOTO_DEPLOY_TEST_NONROOT_ROOT`.
- Deployment `configure --enable-jobs` is the opt-in path; existing manual env/unit steps in documentation are reconciled so both describe the same managed keys and boundaries.
- Live Jobs database replacement remains out of scope; only owner-safe online backup and isolated restore verification are provided by this change.

## Risks / Trade-offs

- **Privilege-drop prerequisite** → `setpriv`/`runuser` and owner-owned sidecars are required for the Jobs schema reader and backup verifier; fail closed with sanitized diagnostics when unavailable or identity mismatches, and never claim native UID isolation from fixture tests.
- **Fallback friction after a Jobs database exists** → legacy retained manifests without `job_schema_version` cannot be rolled back to directly; mitigate with the documented compatible fallback release procedure from the original source checkout (existing Tasks/AI Usage pattern).
- **Schema constant drift** → `package-release.sh` derives from source, while backup verifier defaults to the expected schema; pass `--expected-jobs-schema` explicitly and assert sync with `SCHEMA_VERSION` in tests.
- **PHC material in `api.env`** → restrict source file to root-owned `0600`, validate without echoing, write `0640` atomically, and rotate through the transactional command with session revocation.
- **Root-owned `sqlite3 -readonly` still used by Tasks/AI Usage guards** → explicitly out of scope to preserve their existing safeguards; the new Jobs path does not repeat this pattern and documentation scopes the no-root-open rule to the Jobs procedures.

## Migration Plan

1. Update `package-release.sh` and `deploy-production.sh` manifest validation so new releases declare `job_schema_version` while legacy releases remain structurally valid.
2. Add the owner-UID Jobs schema reader, generalize the pre-mutation compatibility guard for install/upgrade/rollback/validate, and verify fail-closed refusal with fixture databases.
3. Add Jobs state directory/unit/env preservation, transactional `configure` activation/disablement/rotation, and sanitized status/verify checks.
4. Extend `dr-backup-verify.py`, `justfile`, and `docs/production-deployment.md`/`README.md` with owner-safe backup and isolated restore procedures; remove the root `sudo sqlite3 .backup` instruction.
5. Add regression fixtures and run `just deploy-check`, `just check`, and `just build`; keep native production activation, security verification, and disaster-recovery drills as separate explicitly approved operator work.

## Open Questions

None that affect specs, approach, or task breakdown.

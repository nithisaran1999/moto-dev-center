# Proposal

## Why

Native production release `0.1.0-f3ce86b` failed closed before Jobs credential mutation because `read_jobs_schema_version` drops to the database owner before Python opens the reviewed helper beneath a `0700` checkout ancestor. The schema guard must work from a reviewed private checkout without weakening home/repository permissions or ever opening the live Jobs database as root.

## What Changes

- Supply the already-validated Jobs schema helper source to the owner-UID Python process without requiring that process to traverse the source checkout, for both `setpriv` and `runuser` execution paths.
- Resolve the numeric database owner UID to a unique canonical non-root account through the system account database, verify the forward/reverse UID mapping, and pass that validated name to the Arch-compatible `runuser` fallback.
- Preserve owner-UID/GID read-only SQLite access, helper and database safety validation, fail-closed behavior, and exact sanitized integer output across validation, install/upgrade, rollback, Jobs activation, and credential rotation.
- Add regression coverage using a `0700` source ancestor and real distinct-UID execution in an isolated fixture, while retaining mocked deployment coverage for the complete operation matrix.
- Document the root cause, safe reviewed-checkout operation, and exact native operator verification commands; no production action is performed by this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `deployment-operations`: Jobs schema compatibility checks must not require the database owner to traverse the reviewed helper's source checkout, and regression coverage must prove this boundary with real distinct UIDs.

## Impact

Affected assets are `deploy/scripts/deploy-production.sh`, `deploy/scripts/read-jobs-schema-version.py` if helper-source execution requires a small validation adjustment, deployment regression fixtures under `tests/`, `justfile` check wiring, and Jobs production-deployment documentation. Rust application code, API contracts, release binaries, database schema, credentials, services, and production state are unchanged. Because this is deployment tooling only, an operator can use the reviewed fixed scripts directly from a private reviewed checkout; a new application release is not required for this fix.

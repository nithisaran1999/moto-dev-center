# Design

## Context

`read_jobs_schema_version` validates that the helper is a regular non-symlink file, resolves Python, and then invokes `python3 -I <helper>` directly, through `setpriv`, or through `runuser`. In all three cases Python opens the helper only after the command starts. With a distinct database-owner UID and a `0700` checkout ancestor, that open fails before helper validation or SQLite access. The production failure occurred before mutation and requires no application or database recovery.

The helper currently validates `sys.argv[0]` as its source path. Database validation already enforces a non-root expected UID matching the effective UID, regular owner-only `0600` database/sidecar files, no symlinks, and a read-only `mode=ro&query_only=ON` connection.

## Goals / Non-Goals

**Goals:**

- Open only the reviewed helper source before dropping privileges and execute that same source as the database owner.
- Keep one implementation for direct-owner, `setpriv`, and `runuser` launchers with sanitized interpreter environments.
- Preserve all existing schema, ownership, mode, output, transaction, and fail-closed behavior.
- Prove the original permission boundary with real distinct UIDs without accessing production.

**Non-Goals:**

- No checkout permission/ACL changes, repository access grants, copied system-wide helper, application release, schema change, service operation, credential mutation, or production access.
- No relaxation of SQLite owner/mode checks and no root SQLite connection to a live Jobs database.
- No new privilege runner, Python dependency, general script-execution interface, or deployment API.

## Decisions

### Supply the reviewed source on stdin

The shell coordinator will validate the helper path before launch, including regular-file/non-symlink checks, no symlink components, and no group/world-writable mode. Each launcher will use `< "$helper"` with `python3 -I -`; shell redirection opens the source read-only before `setpriv` or `runuser` changes identity. Python then reads source from inherited file descriptor 0, so the owner never resolves or opens the checkout path.

The helper will recognize source-stdin execution and validate file descriptor 0 with `fstat`: it must be a regular, non-group/world-writable file. Existing root-owned-source and forbidden-root-Python-environment checks remain applicable for root execution. Path-based execution retains its existing validation for direct fixture use. The shell remains responsible for path-component validation before the descriptor is opened because the owner intentionally cannot repeat that traversal.

**Alternatives considered:** an inherited descriptor referenced as `/dev/fd/N` still gives Python a path with symlink/procfs semantics, requires deliberate descriptor inheritance across both launchers, and conflicts with the helper's existing no-symlink path validation. Copying the helper into an owner-traversable location adds filesystem lifecycle and trust surface. Widening `/home`/checkout modes or ACLs violates the security boundary. Stdin is the smallest mechanism with identical source and no post-drop path lookup.

### Preserve the owner-UID SQLite boundary and output contract

Only helper source is opened by the coordinator. The database path is passed as data, and the helper opens SQLite only after confirming its effective UID is the expected non-root owner. Existing `setpriv --reuid/--regid/--clear-groups`, isolated `env -i`, read-only SQLite URI, schema bounds, sanitized errors, and integer-only result validation remain unchanged. Arch `runuser` does not reliably accept `#UID`; before that fallback, the coordinator resolves the numeric owner through `getent passwd UID`, requires exactly one entry, resolves the returned canonical name through `getent passwd NAME`, and requires the same complete account entry and exact non-root UID. Missing, ambiguous, root, malformed, or mismatched mappings fail closed before Python execution. `runuser --user "$owner_account"` receives only the validated name. Validation, install/upgrade, rollback, Jobs activation, and credential rotation continue through the shared schema-compatibility function.

### Separate mocked operation coverage from real-UID evidence

Existing TypeScript deployment fixtures will cover the shared call path and operation matrix with synthetic releases, service tooling, and databases. New shell-launcher assertions will prove both branches attach the helper as stdin and invoke Python with `-I -`, rather than regressing to a post-drop helper path.

A new Python unittest regression will create an isolated root-owned `0700` source ancestor and synthetic SQLite database owned by an existing non-root fixture account. When invoked as root, it will first prove that the owner cannot directly open the helper, then execute the same sanitized Python/stdin argv shape through real `setpriv` and real `runuser`. It will assert the real worker UID, exact `1\n` stdout, empty stderr, unchanged ownership/modes, no secret row output, and no root-owned sidecars. It will also cover fail-closed schema/path cases and clean up only its temporary fixture. Under an unprivileged quality gate this specific case will explicitly skip; the documented root fixture command is required before calling real distinct-UID coverage passed.

### Use the fixed tooling from a reviewed checkout

The changed files are operator tooling and tests, not packaged application binaries. Native operators can invoke the reviewed fixed `deploy-production.sh` from the existing private checkout against retained release `0.1.0-f3ce86b`; no new application release is needed. Upgrade and rollback previews may target that retained manifest while using the fixed outer script. A future normal release may carry the source change but is not a prerequisite.

## Risks / Trade-offs

- [A shell refactor could accidentally open the database before dropping privileges] → Keep redirection limited to the helper, retain expected-effective-UID checks, and assert worker UID plus database metadata in the real-UID fixture.
- [Python stdin semantics could alter `sys.argv[0]` validation] → Add an explicit regular-descriptor branch and direct path-execution compatibility tests.
- [A non-root routine quality run could be mistaken for real-UID proof] → Report the root-only test as skipped and record native fixture evidence separately from ordinary fixtures.
- [Unsanitized child output could be mistaken for a schema integer] → Preserve the existing integer-only coordinator validation and test exact stdout/stderr for success and sanitized failure cases.

## Acceptance Evidence

The original private-checkout `Permission denied` and subsequent Arch `runuser` `#UID` failure remain regression history. On 2026-12-28 the operator confirmed the final isolated native Arch distinct-UID fixture: `Ran 1 test in 0.383s`, `OK`, `EXIT_CODE=0`; both real `setpriv` and canonical named-account `runuser` passed every assertion. This is isolated tooling acceptance only and does not claim production credential rotation, service restart, deployment, or merge.

## Migration Plan

1. Review the tooling diff and run `just openspec-validate fix-jobs-schema-reader-owner-access`, `just deploy-check`, `just check`, and `just build` in the development workspace.
2. On a native host, run only the documented isolated root fixture to prove both real-UID launchers; it uses temporary synthetic state and no production paths or services.
3. From the reviewed fixed checkout, run read-only `status`, `validate`, and `verify`, followed by non-mutating `upgrade --dry-run`, `rollback --dry-run`, and credential-rotation `--dry-run` commands documented with the operator's retained release and separately provisioned PHC path. These previews must pass the schema read before any approved future mutation.
4. No migration or application rollback is required. Reverting the reviewed tooling checkout restores the prior bug only; it does not change release `0.1.0-f3ce86b`, application state, Jobs data, credentials, or services.

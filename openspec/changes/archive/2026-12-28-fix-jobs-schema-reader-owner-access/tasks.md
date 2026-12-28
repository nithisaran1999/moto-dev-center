# Tasks

## 1. Helper source execution

- [x] 1.1 Update `deploy/scripts/read-jobs-schema-version.py` to validate regular read-only source supplied on stdin while preserving path-based validation, root-environment checks, owner-only SQLite access, schema bounds, and sanitized output; verify `tests/read_jobs_schema_version_fixture.py` covers stdin success and unsafe-source/schema failures.

## 2. Privilege-drop coordinator and operation coverage

- [x] 2.1 Update `read_jobs_schema_version` in `deploy/scripts/deploy-production.sh` to validate and open only helper source before direct-owner, `setpriv`, or `runuser` execution and pass it via stdin to `python3 -I -`; verify shell syntax and deployment fixtures prove both fallback paths preserve the owner UID and never pass the helper as a post-drop script path.
- [x] 2.2 Extend `tests/deployment.test.ts` with a private-source regression and assertions that validation, install/upgrade, rollback, Jobs activation, and credential rotation share the fixed fail-closed schema reader without mutating synthetic database/credential/service state; verify `bun test tests/deployment.test.ts` passes.

## 3. Real distinct-UID regression

- [x] 3.1 Add an isolated Python regression with a root-owned `0700` helper-source ancestor, an existing non-root database owner, real `setpriv` and `runuser` execution, direct-open denial, exact integer output, fail-closed cases, ownership/mode preservation, and guarded temporary cleanup; wire it into `just deploy-check` with an explicit non-root skip and verify `python3 -m unittest discover -s tests -p 'jobs_schema_owner_uid_fixture.py' -v` passes or reports only the documented privilege skip.
- [x] 3.2 When root and both host privilege tools are available, run the isolated real-UID regression without production paths or service/credential operations and record its sanitized result; otherwise record the exact skip and leave native execution explicitly unclaimed.

## 4. Operator documentation

- [x] 4.1 Document the root cause, stdin design, reviewed-checkout/no-application-release decision, and exact native read-only validation plus non-mutating upgrade, rollback, and credential-rotation preview commands in `docs/production-deployment.md`; verify documentation tests and command review show no automatic deployment, restart, Jobs toggle, credential mutation, or production access.

## 5. Verification

- [x] 5.1 Run `just openspec-validate fix-jobs-schema-reader-owner-access`, `just deploy-check`, `just check`, and `just build`; inspect the final diff/status and record all results, real-UID evidence or skips, and the fact that no production action, service change, credential rotation, commit, archive, or deploy occurred.

## 6. Arch runuser account resolution follow-up

- [x] 6.1 Replace numeric `#UID` runuser invocation with canonical system-account resolution that requires unique forward/reverse passwd entries and an exact non-root UID match; verify focused fixtures cover canonical success plus missing, ambiguous, root, malformed, and mismatched resolution failures without weakening stdin/helper or owner-only SQLite boundaries.
- [x] 6.2 Update the real distinct-UID fixture to assert canonical account resolution and pass the validated name to real `runuser` while retaining all prior native assertions and `setpriv` coverage; update operator documentation and verify the same isolated fixture command reports only the root prerequisite skip locally.
- [x] 6.3 Run strict OpenSpec validation, `just deploy-check`, `just check`, `just build`, `just worktree-check`, and final diff/scope review; preserve the historical permission and `#UID` runuser failures, and record operator-confirmed 2026-12-28 native Arch fixture acceptance (`Ran 1 test in 0.383s`, `OK`, `EXIT_CODE=0`) with both `setpriv` and `runuser` passing all assertions, without claiming production credential rotation, service restart, deployment, or merge.

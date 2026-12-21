# Tasks

## 1. Safe staging implementation

- [x] 1.1 Refactor release copying into shared staging helpers that validate source release paths/names, manifest/checksums/artifacts, permissions, and staged copy before atomic no-clobber publication; add symlink/path-escape and no-overwrite/concurrent safeguards.
- [x] 1.2 Implement `deploy-production.sh stage --source-root DIR --release NAME` with required-root actual staging, non-mutating `--dry-run`, transaction-owned cleanup, preservation of current release/services/accounts/configuration/credentials/databases, and final validation before success.
- [x] 1.3 Update deployment CLI usage and `docs/production-deployment.md` with the inactive staging procedure, validation/atomic publication behavior, dry-run semantics, and preservation guarantees.

## 2. Regression tests

- [x] 2.1 Add isolated fixture tests for successful inactive staging, checksum/manifest-validation failure, existing destination refusal, unsafe release names/symlink traversal/path escapes, and cleanup of failed transaction staging artifacts.
- [x] 2.2 Add fixture tests for concurrent staging attempts, dry-run non-mutation, root requirement/non-root refusal behavior, and unchanged current release/service/account/config/credential/database production state.

## 3. Validation

- [x] 3.1 Run `just check`, `just build`, `just deploy-check`, strict OpenSpec change validation, and `git diff --check`; verify no native deployment/production changes are performed.

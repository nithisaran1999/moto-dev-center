# Design

## Context

`deploy/scripts/deploy-production.sh` already resolves packaged source releases (`resolve_source_release`), validates release structure/manifests/checksums/binaries (`validate_release_structure`, `validate_release_dir`, `validate_artifact_release`), copies releases into `.staging.*` under `$DEPLOY_ROOT/releases` (`stage_source_release`), and cleans up `STAGING_ROOT` on exit. The existing copy path is tied to install/upgrade transactions and assumes those flows already created deployment directories. It also uses `mv "$staging" "$dest_dir"`, which can replace an empty destination directory if an existing-release check races. There is no explicit inactive stage action.

## Goals / Non-Goals

**Goals:**
- Reuse existing release validation and copy/cleanup machinery for a dedicated inactive `stage` action.
- Publish atomically only when the destination is absent, including under concurrent attempts.
- Validate source and staged copy before publication and report success only after final validation.
- Keep dry-run and non-root test mode safe and non-mutating.

**Non-Goals:**
- No activation, service restart, account/config/credential/database changes, deployment, or native drills.
- No change to install/upgrade/rollback behavior beyond reuse of strengthened safe staging helpers.

## Decisions

### Shared safe staging helper
Refactor the copy logic into a shared helper used by `stage_source_release` (install/upgrade) and `do_stage`. It validates the source tree and release name, rejects unsafe/overlong/path-like names and symlink/non-regular entries, checks source permissions (no group/world write, required artifacts executable), creates a unique `.staging.XXXXXX` directory under the deployment releases directory, copies with `cp -a`, normalizes directory/file modes, sets root ownership, validates the staged copy with `validate_release_dir` plus explicit permission checks, then publishes.

### Atomic no-overwrite publication and cleanup
Publish with `mv -T -n` (no-clobber, rename semantics) followed by verifying the staging path was consumed; if another process won the destination, fail without touching it. Pre-check destination absence for actionable diagnostics, but rely on no-clobber publish for the race. Track transaction-owned staging path and any newly created deployment/releases directories; cleanup on failure removes only those owned artifacts and never pre-existing releases/current/services/state. On success clear ownership flags and verify the published destination with final read-only validation before printing success.

### Validation and preservation
`do_stage` requires `--source-root`, `--release`, and root for actual publishing; `--dry-run` validates source/paths/destination absence and prints planned steps without creating directories or touching files. It does not call transaction rollback/activation/service helpers or write config/credential/database paths. `validate_deploy_paths` and explicit releases-directory/current-link checks preserve path safety while stage only creates `$DEPLOY_ROOT/releases` if needed. Dry-run and fixtures use the existing `MOTO_DEPLOY_TEST_NONROOT_ROOT`/fake admin only where actual staging is tested; real root requirement remains enforced.

## Risks / Trade-offs

- **Concurrent staging race could overwrite a release** → Use no-clobber atomic rename and verify staging path consumption; fixtures exercise concurrent attempts and existing destinations.
- **Cleanup could remove unrelated directories** → Track only transaction-created staging directory and empty directories created by that transaction; never remove pre-existing release dirs or current link.
- **Untrusted source content could escape/contain malicious links/devices** → Validate release names, canonical source containment, tree entry types, no symlink traversal, checksums, manifest, permissions, staged copy, and required artifacts before publish.
- **Dry-run accidentally mutates** → Branch before any directory/copy/chown/mv operation and test filesystem snapshots before/after.

## Migration Plan

Implement shared staging helper and `stage` command, add fixture regression tests, update production deployment documentation and OpenSpec requirements, then run repository quality gates and strict OpenSpec validation. No production or active release change is required by this change.

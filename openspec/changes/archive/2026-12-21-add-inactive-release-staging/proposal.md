# Proposal

## Why

Production upgrades currently stage packaged releases only as part of install/upgrade transactions, with no dedicated way to safely copy and validate a release for later use without touching active configuration or services. Operators need an explicit inactive staging command that can prepare a verified retained release ahead of a maintenance window while preventing overwrites, unsafe paths, race conditions, and accidental activation.

## What Changes

- Add explicit `deploy-production.sh stage --source-root DIR --release NAME` command to publish a validated release copy under the deployment releases directory without activating it.
- Require root for actual staging and support a non-mutating `--dry-run` preview.
- Reuse existing source-release resolution, release structure/manifest/checksum/binary-compatibility validation, and staging helpers, strengthening path/name/permission checks and validating the staged copy before atomic no-overwrite publication.
- Preserve the current release symlink, service states, accounts, configuration, credentials, databases, and unrelated state.
- Prevent symlink traversal, release-name path escapes, destination overwrites, and concurrent staging attempts from corrupting an existing release; clean up only transaction-owned staging artifacts.
- Add isolated fixture regression tests and deployment/OpenSpec documentation.

## Capabilities

### Modified Capabilities

- `deployment-operations`: Add inactive release staging requirements covering command behavior, validation, atomic publication, concurrency/cleanup safety, dry-run, preservation, and fixture tests.

## Impact

- `deploy/scripts/deploy-production.sh` stage command and shared staging helpers.
- `tests/deployment.test.ts` fixture/regression coverage.
- `docs/production-deployment.md` deployment procedure documentation.
- No application API/schema, service, credential, database, production, or automatic deployment change.

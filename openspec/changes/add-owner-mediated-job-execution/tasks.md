# Tasks

## 0. Release A — isolated compatibility baseline, stop before Release B

- [x] 0.1 Open existing Jobs schemas 1 and 2 without forward migration, initialize new stores at schema 1, and verify authenticated manual handoff and schema-2 evidence preservation with owner execution absent.
- [x] 0.2 Package existing schema range and non-migrating startup separately, preserve conservative legacy guards, and test deferred migration and fail-closed recovery against isolated deployment fixtures.
- [x] 0.3 Document the baseline and run strict OpenSpec, deployment, check, build, and smoke gates; report results before implementing Release B.

## 1. Release B — shared execution contracts and preserving Jobs schema v2

- [ ] 1.1 Add strict versioned grant/export/attempt/outcome DTOs, digest/size constants, and `MOTO_JOBS_EXECUTION_ENABLED` default-false parsing in `crates/core` and `crates/api`; verify unit tests reject unknown/malformed/oversized fields and leave existing Jobs DTO parsing compatible.
- [ ] 1.2 Implement the schema-v2 grant/attempt tables, unresolved-job/project indexes, and transactional audit-table CHECK rebuild in `crates/api/src/jobs/store.rs`; verify migration fixtures preserve every v1 row/audit hash, advance `user_version` once, roll back failures, refuse newer schemas, and leave Tasks/AI Usage fixtures byte-identical.
- [ ] 1.3 Document the additive execution data model, disabled default, and unchanged `handed_off` semantics in `docs/architecture.md`; verify documentation/source assertions and the focused core/store test suites pass.

## 2. Approval-bound grant issuance and atomic claim

- [ ] 2.1 Implement browser `POST /api/jobs/{id}/execution-grant` with approval-token exchange, 120-second maximum TTL, hash-only storage, replacement/revocation, and redacted idempotency; verify session/credential/job/revision/digest/expiry binding tests and secret-leak tests pass.
- [ ] 2.2 Add the exact bearer-grant middleware exception for claim, runner-status, and outcome routes; verify all other Jobs routes still require session/Origin/CSRF, grant scope cannot escalate, OPTIONS/CORS behavior is unchanged, and disabled grant/claim routes fail closed.
- [ ] 2.3 Implement atomic `POST /api/jobs/{id}/execution-claim`, fresh discovery revalidation, approval consumption, one attempt per job/project, `approved→handed_off`, deterministic bounded export, and same-key replay reconstruction; verify competing claim, stale evidence, existing-worktree, lost-response, and manual-outcome race tests pass without API Git/process access.
- [ ] 2.4 Document the grant/claim HTTP contract and web-digest versus native-fingerprint boundary in the Jobs architecture/runbook; verify endpoint documentation and source-audit tests show no `/api/workspace-operations/*` route or generic executor client.

## 3. Attempt cancellation, outcomes, and recovery evidence

- [ ] 3.1 Implement attempt reads, browser cancellation requests, grant-bound runner-status, and idempotent outcome upload with lease/grace, revision, plan/fingerprint, mutation-state, timestamp, and outcome-consistency validation; verify the full attempt state/negative matrix passes.
- [ ] 3.2 Implement ten-minute outcome grace, effective `outcome_unknown`, fresh-step-up browser reconciliation, explicit stopped/inspected acknowledgement, and fail-closed project-lock release; verify interruption, late outcome, conflicting outcome, unresolved lock, and no-retry/no-cleanup tests pass.
- [ ] 3.3 Extend sanitized audit events and attempt views for grant/claim/cancel/outcome/unknown/reconcile provenance; verify chain preservation, no instructions/grants/raw output/free-text leakage, and all existing Jobs auth/intake/handoff acceptance tests remain green.
- [ ] 3.4 Document cancellation races, outcome provenance, grace, unknown outcomes, and manual reconciliation in the Jobs operator runbook; verify the documented state transitions match automated state-table tests.

## 4. Owner runner scaffold and bounded pull transport

- [ ] 4.1 Create `crates/job-runner` and the fixed single-job CLI with owner/effective-UID, canonical origin/job-id, existing `0700` receipt-directory, and TTY preflight checks; verify unexpected arguments, root/sudo, non-TTY, unsafe paths, and pre-claim failure tests perform no network or Git mutation.
- [ ] 4.2 Implement the verified-TLS fixed-route client with no redirects, environment proxies, cookies, arbitrary paths, or insecure mode and with bounded bodies/timeouts; verify exact-origin, private-CA fixture, redirect/proxy/oversize/timeout, and grant-secret redaction tests pass.
- [ ] 4.3 Implement strict execution-export validation and canonical digest checks while keeping typed instructions opaque; verify malicious shell/argv/path/environment/prompt-like data never reaches `OperatorRequest`, process environment, logs, receipts, or confirmation.
- [ ] 4.4 Create `docs/owner-mediated-job-execution.md` with the fixed invocation, hidden TTY grant entry, transport restrictions, disabled state, and same-owner—not distinct-UID—security boundary; verify examples contain no grant, arbitrary command, sudo, Docker socket, or automatic launch.

## 5. Native preview, confirmation, execution, and local receipts

- [ ] 5.1 Link the reviewed workspace-operator library and implement exact native-plan comparison, full-plan display, `CREATE <job-id> <fingerprint>` confirmation, final status/expiry checks, and confirmed creation; verify temporary-repository and PTY tests cover success, divergence, stale base, non-TTY/wrong/late confirmation, and fixed postconditions.
- [ ] 5.2 Implement cooperative remote/local cancellation and signal handling before versus after mutation; verify pre-preview/pre-create cancellation and mutation-race tests produce truthful outcomes, wait for bounded native results, and never claim rollback or automatically clean artifacts.
- [ ] 5.3 Implement deterministic atomic `0600` sanitized receipts, receipt/outcome digests, bounded outcome retry, and recovery instructions; verify owner-only/no-symlink storage, upload loss, grace expiry, late reconciliation, and secret/instruction exclusion tests pass.
- [ ] 5.4 Add an isolated end-to-end runner fixture and Just recipe covering approval→grant→claim→preview→confirmation→creation→outcome→discovery refresh plus negative recovery cases; verify it uses only temporary HTTPS/Jobs/Git/PTY fixtures and leaves no listener, process, or real repository/host state changed.
- [ ] 5.5 Complete `docs/owner-mediated-job-execution.md` and `docs/manual-workspace-operations.md` with native outcomes, partial-failure recovery, receipt handling, and the inert future `scripts/container-pi`/`scripts/pi-workspace.sh` seam; verify source assertions prohibit actual Pi/Workmux/tmux/container/dependency launch and retain the existing no-network operator CLI contract.

## 6. Jobs Dashboard grant and attempt experience

- [ ] 6.1 Add strict frontend execution-status/grant/attempt DTO parsers and API methods in `web/src/lib/jobs*`; verify malformed responses, disabled/unavailable states, secret non-persistence, and existing JobView/manual-handoff parser compatibility tests pass.
- [ ] 6.2 Implement **Prepare owner-runner grant** with one-time secret display, approval-token-in-memory requirements, exact non-secret runner invocation, and explicit no-browser-execution notices; verify grant loss/replacement, reload, URL/storage/log exclusion, and unchanged manual-handoff UI tests pass.
- [ ] 6.3 Implement attempt status, native fingerprint/provenance, cancellation request, fresh-step-up reconciliation, unknown/late/partial recovery, and accessible light/dark responsive presentation; verify keyboard/screen-reader labels and absence of Run/Execute/Create Worktree/Launch Agent/cleanup/retry controls in frontend tests.
- [ ] 6.4 Extend the isolated Jobs UI preview fixture and `docs/jobs-ui-preview.md` for disabled, grant-ready, claimed, succeeded, cancelled, partial, and unknown states; verify the fixture contains no real execution capability and the documented browser acceptance steps match frontend tests.

## 7. Release packaging and fail-closed deployment transitions

- [ ] 7.1 Package `bin/moto-job-runner` with `job_runner`/`has_job_runner` metadata, checksums, root ownership, and binary compatibility validation; verify missing/symlink/incompatible runner and legacy-release fixtures pass without adding a unit, PATH symlink, account, group, socket, or privilege.
- [ ] 7.2 Add explicit transactional deployment enable/disable operations for `MOTO_JOBS_EXECUTION_ENABLED` only after valid Jobs activation; verify default-disabled, invalid-prerequisite, failed-restart rollback, disablement recovery, and Tasks/AI Usage/other-service preservation fixtures pass.
- [ ] 7.3 Implement a separate explicitly authorized offline Jobs migration with `--jobs-recovery-release` validation and schema-compatible recovery selection (never on startup, configure, or ordinary upgrade); verify v1→v2 refusal without a distinct compatible release, acceptance with one, checksum/binary/schema failures, v1 rollback refusal after v2, and failed-transaction fixtures preserve all state.
- [ ] 7.4 Document the v2 rollout, compatible recovery release, backup/isolated-restore gates, disabled-first upgrade, and explicit execution activation in `docs/production-deployment.md`; verify `just deploy-check` and deployment documentation assertions pass without performing deployment or production database access.

## 8. Production Jobs acceptance record and architecture boundaries

- [ ] 8.1 Update `docs/job-deployment-safety-acceptance.md` with the completed native Production Jobs activation, browser lifecycle, Jobs backup/isolated restore, credential rotation, session revocation, password reset, and job preservation; verify the record explicitly retains non-browser old-password reverification, no independent fallback-artifact application rollback, and no live-restore claim.
- [ ] 8.2 Reconcile current-status text in `docs/production-deployment.md` and `README.md` with the completed acceptance while preserving historical fixture narratives and all evidence limitations; verify no current section still claims activation/rotation is unperformed and no old limitation is deleted or promoted to new evidence.
- [ ] 8.3 Update `docs/architecture.md` and `docs/workspace-executor-feasibility-evaluation.md` references only by adding a clearly dated successor note linking this owner-mediated design, leaving archived decisions/blockers intact; verify Model 1 remains blocked, Model 3 remains historical, no dedicated-executor acceptance is claimed, and DR limitations remain unchanged.

## 9. Integrated repository verification

- [ ] 9.1 Run every new focused core/API/runner/frontend/deployment test plus existing Jobs, workspace-operator, Tasks, and AI Usage suites; verify all pass and source scans show no arbitrary shell, sudo, privileged service, wildcard Git trust, ACL expansion, Docker socket, automatic agent launch, cleanup, merge, or push path.
- [ ] 9.2 Run `just check` and `just build`; verify formatting, lint, Rust/frontend tests, type checks, release binaries including the owner runner, and static SPA all succeed.
- [ ] 9.3 Run `just smoke-dev` and the isolated Jobs/runner preview verification; verify health/frontend and owner-execution-disabled behavior are truthful, existing Jobs remains usable, and no child process or listener remains afterward.
- [ ] 9.4 Run `openspec validate add-owner-mediated-job-execution --strict` and review all tasks/specs against the implemented behavior; verify strict validation passes and any native production items remain honestly unchecked unless separately approved and evidenced.

## 10. Separately approved native production migration and execution acceptance

- [ ] 10.1 After explicit operator approval, take owner-safe pre-migration backups with isolated restore, stage a distinct v2-compatible recovery release, and run read-only/dry-run deployment checks; verify sanitized release/schema/checksum/backup evidence and confirm no independent application rollback is claimed from artifact preparation.
- [ ] 10.2 After a separate approved maintenance window, retain independently built Release A, upgrade with owner execution disabled, then separately authorize the offline migration with Release A as the verified recovery release; verify v1→v2 preservation of jobs/approvals/audit/manual handoffs, existing browser Jobs behavior, Tasks/AI Usage and service isolation, fresh v2 backup/isolated restore, and no activation of grants.
- [ ] 10.3 After explicit activation approval, enable owner execution and run the reviewed native fixture as the existing non-root owner; verify grant/claim/preview/confirmation/outcome/revocation/cancellation/recovery cases on temporary repositories, `0600` receipts, no privileged changes, and no real project mutation.
- [ ] 10.4 After individual job approval, exercise one real approved job through browser grant and owner confirmation; verify native postconditions, outcome/audit evidence, read-only discovery refresh, owner Git and same-path Workmux/DevContainer usability, job preservation, and that no Pi/agent launch, dependency setup, cleanup, merge, commit, or push occurred.
- [ ] 10.5 Record sanitized native evidence and every untested boundary in `docs/production-deployment.md` and `docs/owner-mediated-job-execution.md`; verify old-password browser rejection remains unclaimed unless separately exercised, isolated restore is not called live restore, and fallback preparation is not called independent application rollback.

## Workflow follow-up

- Stop after Release A and obtain explicit approval before implementing Release B.
- Obtain separate operator approval for every production staging, migration, activation, native execution, rollback, or restore action; repository automation must not perform Group 10.
- Do not commit, push, merge, deploy, sync specs, or archive until explicitly requested and all review/acceptance requirements are satisfied.

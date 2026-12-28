# Proposal

## Why

The authenticated Jobs Dashboard stops at a manual command handoff, so an approved job still requires the operator to transcribe advisory arguments and separately record an unverified outcome. The archived feasibility decision selected the reviewed owner CLI plus controlled handoff as the safe near-term architecture; now that application authentication and production Jobs activation have been accepted, the next bounded step is an owner-initiated runner that performs native preview and explicitly confirmed worktree creation without giving the API execution privileges.

## What Changes

- Add a manually invoked, single-job `moto-job-runner` that runs directly as the existing non-root workspace owner, pulls one bounded export from the authenticated Jobs API, and links the reviewed `moto-workspace-operator` library for live preview, fingerprint-bound confirmation, fixed non-force Git creation, postcondition checks, and structured recovery outcomes.
- Extend approval with a short-lived, single-use, job/revision/digest/session-bound runner grant. Atomically consume the approval at claim time, prevent replay and concurrent execution, and keep the existing web job digest distinct from the native plan fingerprint.
- Export only versioned, size-bounded, strictly validated structured job and candidate-plan data. Job instructions remain untrusted data: they are never interpreted as shell, argv, environment, paths, Git options, or confirmation.
- Require an interactive owner review of the native plan and exact fingerprint immediately before creation; provide no noninteractive approval, `--yes`, background daemon, automatic retry, or API/browser execution button.
- Add separate execution-attempt persistence and sanitized audit evidence for grant issuance, claim, cancellation, native outcome, unknown outcome, and late reconciliation. Preserve terminal `handed_off` as “not execution success”; runner outcomes do not become API-verified Git claims.
- Add Jobs UI for grant preparation, runner instructions, attempt freshness/status, cancellation request, and recovery evidence while retaining the existing manual handoff path and accessible session-gated lifecycle.
- Define cooperative cancellation before native mutation, conservative interruption behavior, lease/concurrency controls, owner-only local receipts, manual partial-failure recovery, and late-outcome reconciliation without cleanup or automatic retry.
- Deliver a distinct non-migrating Release A that opens existing Jobs schema 1 and 2 and contains no owner runner or execution routes. Stop and verify the baseline before Release B adds the explicitly authorized offline migration and the manual owner runner. Keep Jobs and execution independently disabled by default; require separate approval for all production operations.
- Record the completed native Production Jobs acceptance baseline—activation, browser lifecycle, Jobs backup/isolated restore, credential rotation, session revocation, password reset, and job preservation—with its evidence limitations, including no browser reverification of old-password rejection and no independent application rollback using the fallback artifact.
- Provide a future-only extension seam from a successful structured receipt to the established `scripts/container-pi` / `scripts/pi-workspace.sh` workflow at the same absolute worktree path. No Pi, Workmux, tmux, container, dependency installation, or agent launch occurs in this phase.
- **BREAKING**: None to existing Jobs, Tasks, AI Usage, workspace-operator, collector, publisher, or read-only API contracts. Jobs storage receives a preserving versioned migration; older binaries must fail closed on the newer schema.

## Capabilities

### New Capabilities

- `owner-mediated-job-execution`: Owner-pulled bounded job exports, native preview and explicit confirmation, fixed workspace creation, execution leases and concurrency, structured outcomes and receipts, cancellation/recovery, audit evidence, and the future DevContainer Pi launch seam.

### Modified Capabilities

- `web-job-intake`: Add execution-attempt records and truthful Jobs Dashboard presentation while preserving bounded intake, existing job states, terminal-state semantics, persistence isolation, and sanitized audit guarantees.
- `job-approval-authorization`: Add runner-grant issuance and atomic claim to the existing approval/digest/expiry/replay boundary without confusing web digests with native fingerprints or treating handoff as execution success.
- `job-authentication`: Define the narrow non-cookie runner-grant authentication exception for exact claim/outcome routes while retaining browser session, Origin, CSRF, credential-rotation, and credential-isolation controls everywhere else.
- `deployment-operations`: Add a fail-closed forward-migration recovery-release path for the Jobs schema and distinguish preserving additive migrations from forbidden state destruction.
- `production-packaging`: Package and validate the explicit owner-run Jobs runner without adding a service or implicit execution capability.
- `workspace-operations-executor`: Distinguish the manual same-owner Jobs runner from the still-blocked dedicated-identity executor without claiming distinct-UID isolation.
- `workspace-operations-api`: Clarify that bounded Jobs grant/claim/outcome exchanges do not execute workspace operations or create a generic executor client/route surface.

## Impact

- **Backend contracts and API:** `crates/core/src/jobs.rs`, `crates/api/src/jobs/{mod,handlers,store,error}.rs`, authenticated router/middleware, additive response DTOs, and Jobs schema/migration tests.
- **Owner execution:** a new owner-run crate/binary linking `crates/workspace-ops`; the reviewed preview/create implementation and fixed Git argv remain the authority and require no privileged wrapper or service.
- **Frontend:** `web/src/lib/jobs*`, `web/src/routes/jobs/+page.svelte`, and focused Jobs UI tests; Projects/Worktrees execution-free guidance remains unchanged.
- **Packaging/deployment/docs:** release component manifests and checksums, Jobs schema compatibility fixtures, explicit manual runner guidance, production Jobs acceptance evidence, and architecture boundaries. No automatic deployment or activation.
- **Compatibility and security:** `jobs.sqlite3` remains separate from Tasks and AI Usage with owner-only modes and fail-closed newer-schema behavior. No arbitrary shell, sudo, new privileged service/account, Docker socket, ACL or group expansion, wildcard/global Git trust, SSH-agent/credential relay, automatic cleanup, merge, commit, push, or agent launch is introduced.
- **Acceptance baseline:** the planning design records the operator-supplied completed native Production Jobs acceptance and its limits without rerunning production operations or promoting isolated restore/fallback preparation into live rollback evidence.

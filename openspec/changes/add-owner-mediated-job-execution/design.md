# Design

## Context

See `proposal.md` for motivation. The current authenticated Jobs implementation has bounded `fix_bug`/`refactor` intake, fresh discovered-project pinning, step-up approval, a session/revision/digest-bound single-use approval token, an owner-only schema-v1 SQLite store, a sanitized hash-chained audit log, and a session-gated manual handoff UI. `handed_off` is terminal and explicitly means an operator-reported handoff, not execution success. Advisory candidate arguments are derived from cached discovery; the API never reads repositories or produces a native fingerprint.

The archived `add-dedicated-workspace-executor-feasibility` decision selected Model 3, the existing manual owner CLI plus controlled handoff, and deferred Model 2 until authentication and an owner runner were designed. Model 1 remains blocked by exact-path Git trust and unproven distinct-UID/ACL/sticky isolation. This change implements the authenticated Model 2 evolution without changing Model 1's status or claiming a distinct-UID boundary.

`crates/workspace-ops` already exposes synchronous `preview_workspace` and `create_workspace` library functions. They enforce direct non-root owner identity, canonical owner-owned paths, repository config/hook safety, deterministic branch/path planning, SHA-256 plan binding, immediate revalidation, fixed non-force Git argv, sanitized environment, bounded process-group execution, postconditions, and `succeeded`/`rejected`/`failed`/`partial_failure` recovery. The existing CLI remains network-free and unchanged.

Workmux uses the same branch-directory convention and the persistent `dev-moto-dev-center`. `scripts/container-pi` verifies the running container and exact same-path worktree before `docker exec -w <worktree>`, and `scripts/pi-workspace.sh` derives workspace-scoped Pi state from the canonical path. Those are future launch integration points only.

### Completed native Production Jobs acceptance baseline

The operator supplied the following completed native Production Jobs acceptance for recording in this change. This planning activity did not rerun production operations and does not infer additional timestamps, release names, backup labels, secret values, or command transcripts.

| Accepted area | Recorded result |
| --- | --- |
| Production activation | Explicit Jobs activation completed on the native production environment with the existing loopback/Tailnet and owner-only state boundaries. |
| Browser lifecycle | The authenticated browser Jobs lifecycle completed, including protected access and the established intake/review/approval/handoff behavior. |
| Jobs backup and isolated restore | Owner-safe Jobs backup, integrity/schema verification, and guarded isolated restore completed. |
| Credential rotation and revocation | Credential rotation and session revocation completed with job access controlled by the new credential/session binding. |
| Password reset and preservation | Password reset completed and existing jobs were preserved across the exercised credential/session lifecycle. |

Evidence limitations that MUST remain attached to this record:

- Old-password rejection was **not reverified through the browser**. Existing automated rejection tests are not a substitute for that browser check.
- The prepared fallback artifact was **not exercised as an independent application rollback**. Artifact preparation/schema compatibility is not rollback evidence.
- Isolated restore was not a live production Jobs database replacement and does not establish a live-restore drill.
- The acceptance predates owner-mediated execution; it does not prove a runner claim, native worktree creation, cancellation race, schema-v2 migration, Pi launch, or agent behavior.
- Existing archived DR limits remain unchanged: native rollback/recovery failure injection, destructive uninstall failure paths, and production failure recovery during reboot are not established by this Jobs acceptance.
- No secret, credential, job instruction, browser token, private repository content, or unsanitized production output is added to the planning record.

Current documentation contains pre-acceptance statements that native activation/rotation had not occurred. Implementation documentation must add the newer accepted record and update current-status guidance without erasing those historical fixture records or their limitations.

## Goals / Non-Goals

**Goals:**

- Keep the API as an authenticated data/control plane and make the owner initiate one bounded pull/claim per job.
- Make a short-lived grant and an atomic database lease the only bridge from web approval to the owner runner.
- Reuse native workspace-operator preview/create behavior without bypassing interactive review, freshness checks, or postconditions.
- Make concurrent claims, cancellation races, interruption, lost outcomes, and partial failure explicit and recoverable without destructive automation.
- Preserve existing Jobs/manual handoff, Tasks, AI Usage, schema, deployment, Workmux, and DevContainer boundaries.

**Non-Goals:**

- No direct API/Dashboard execution, background runner, dedicated executor identity, privileged service, new listener, or repository credential relay.
- No execution of job instructions, arbitrary shell/argv/environment, generic Git interface, fetch, force, cleanup, merge, commit, push, or noninteractive confirmation.
- No automatic Workmux/tmux/container/dependency/Pi/agent launch and no new Docker or host tmux socket access.
- No live production migration, activation, rollback, restore, or native execution as part of this planning change.
- No changes to the existing no-network `moto-workspace-operator` CLI contract.

## Decisions

### D1. Use a separate owner-invoked pull runner, not API execution or a resident executor

Add `crates/job-runner`, producing `/opt/moto-dev-center/current/bin/moto-job-runner`. It links `moto-dev-center-workspace-ops` and calls the library directly; it does not spawn the operator CLI or reinterpret its output. Its fixed invocation is conceptually:

```text
moto-job-runner run \
  --api-origin https://<canonical-jobs-origin> \
  --job-id <opaque-id> \
  --receipt-dir <existing-owner-only-directory>
```

The runner refuses root/effective-real UID mismatch, non-TTY operation, unexpected arguments, and unsafe receipt storage before claiming. The grant is read from a hidden TTY prompt, never argv, environment, URL, or a persisted plaintext file. One process claims at most one job and exits.

**Alternatives considered:**

- **Direct API Git/CLI execution:** rejected; it violates API isolation and the archived feasibility decision.
- **A dedicated executor service/account:** remains blocked and unnecessary because owner identity avoids dynamic `safe.directory` grants.
- **Adding network/pull subcommands to `moto-workspace-operator`:** rejected to preserve its reviewed no-network CLI boundary.
- **Offline browser-downloaded handoff only:** retained as the existing manual path, but not chosen for the runner because online claim gives stronger session/discovery freshness, single-use consumption, idempotency, cancellation, and per-project concurrency.
- **A long-running polling daemon:** rejected; owner initiation and one-job process lifetime minimize standing privilege and automatic execution risk.

The runner has owner privilege, not distinct-UID isolation. Its controls are strict inputs, explicit human confirmation, narrow operation, bounded transport, and evidence.

### D2. Make owner-mediated execution independently disabled by default

Add `MOTO_JOBS_EXECUTION_ENABLED=false`, meaningful only when the existing Jobs service is fully enabled and valid. Grant issuance and claim return `503 job_execution_disabled` unless explicitly enabled. Existing Jobs/manual handoff behavior does not depend on this flag. Disabling stops new grants/claims but leaves runner-status, cancellation, outcome, reconciliation, and reads available for prior claims.

Deployment gains explicit configure enable/disable operations for this flag only after Jobs is active. Activation changes only managed API environment/service state, creates no runner unit or privilege, and rolls back transactionally on verification failure. Packaging the runner never enables the flag.

### D3. Preserve job state; add one separate execution attempt per job

Keep all existing `JobStatus` values and transitions. A successful runner claim performs the existing `approved -> handed_off` transition exactly once and increments the job revision. Manual outcome and runner claim compete to consume the same approval, so they are mutually exclusive. Existing manually handed-off rows have no execution attempt and retain their current meaning.

Attempt state is independent of terminal job state:

| Attempt state | Meaning | Resolution behavior |
| --- | --- | --- |
| `claimed` | Export issued; native preview/confirmation/outcome not reported | Holds job/project execution lock |
| `cancel_requested` | Browser requested cooperative cancellation | Holds lock until bound outcome/recovery |
| `succeeded` | Reviewed operator postconditions passed, as reported by runner | Resolved; never API-verified Git |
| `rejected` | Native preflight/confirmation/freshness rejected before mutation | Resolved |
| `failed` | Native failure with no observed partial artifacts | Resolved, with recovery guidance |
| `partial_failure` | Mutation may have artifacts or postconditions failed | Resolved as an outcome, but manual inspection required; never auto-cleaned |
| `cancelled` | Cancellation completed before native mutation | Resolved |
| `outcome_unknown` | Lease/grace expired, interruption, or operator could not establish a native outcome | Unresolved until explicit recovery acknowledgement; not success or artifact absence |

`resolved_at` controls concurrency, independently of display status. `outcome_unknown` remains unresolved until an authenticated operator confirms the runner has stopped and native state has been inspected. No expiry automatically frees a project lock while a native process might still exist. A new attempt for the same job is never created; retry requires a newly reviewed/approved job after recovery.

### D4. Add schema v2 with hash-only grants and bounded attempt evidence

Release A establishes read/write compatibility with existing schema versions 1 and 2, initializes new stores at 1, and ships no forward-migration entry point. Release B owns the explicit, separately authorized v1→v2 migration using one additive transaction:

- `job_execution_grants`: `grant_id`, unique `grant_hash`, `job_id`, `approval_id`, `session_hash`, `credential_hash_digest`, approved `job_revision`, `request_digest`, created/expiry timestamps, consumed/revoked timestamps, and bound attempt id. No raw grant.
- `job_execution_attempts`: unique `attempt_id`, unique `job_id`, `approval_id`, `grant_id`, canonical `project_path`, approved and handed-off job revisions, `request_digest`, `export_digest`, candidate plan JSON, attempt revision/status, lease and outcome-grace timestamps, cancellation timestamp, native plan/fingerprint, outcome/phase/digest/receipt digest, mutation-attempted flag, bounded recovery guidance, late/reconciled provenance, and created/updated/completed/resolved timestamps. No raw instructions, grants, cookies, command output, or environment.
- Indexes enforce one attempt per job and one unresolved attempt per canonical project. Claim uses an `IMMEDIATE` transaction and conditional inserts so competing runners cannot both pass.
- Extend the audit `event_type` allowlist for grant issue/revocation, claim, cancellation, outcome, unknown, and reconciliation. Because SQLite cannot alter the v1 CHECK directly, rebuild `job_audit_events` inside the migration with identical `seq` and hash fields, copy rows in sequence order, and verify count plus the original chain before committing. Never recompute or rewrite historical hashes.
- Keep existing job/idempotency/approval/manual-handoff rows unchanged. Do not attach any cascading session or approval delete to retained execution evidence: baseline session revocation and credential rotation must not delete it. Do not duplicate instructions into attempt evidence. Claim replay responses are reconstructed from the canonical job row and stored attempt/export binding, not from a plaintext grant or a second instruction copy.

Attempt status and native plan JSON contain canonical paths already present in Jobs records. Audit events continue to contain only opaque ids, digests, and bounded codes.

### D5. Use a two-stage, single-use grant and an atomic claim

#### Browser grant issuance

`POST /api/jobs/{id}/execution-grant` uses the existing browser session, `job:handoff:prepare`, canonical Origin, CSRF, JSON, idempotency key, and body:

```text
schema_version, expected_revision, expected_digest, approval_token
```

The API verifies owner-execution enablement, approved state, active session and credential binding, current revision/digest, fresh non-truncated discovery, unchanged base branch/commit, null existing-worktree binding, unconsumed approval, and no existing attempt. It returns `grant_id`, a 256-bit base64url `runner_grant`, and expiry. Only the hash is stored.

Grant TTL is `min(120 seconds, remaining approval TTL)`. Replacement requires the still-valid approval token and revokes prior unclaimed grants. Grant issuance does not consume the approval. A lost grant response cannot recover the secret from idempotency storage; the stored replay body is redacted and the owner may issue a replacement with a new idempotency key while the approval remains valid.

Logout, login rotation, credential rotation, session expiry, job cancellation/expiry, or evidence divergence revokes unclaimed grants in the same store operation where applicable. Claim always rechecks the current session row and credential digest.

#### Runner claim

`POST /api/jobs/{id}/execution-claim` accepts the bearer grant, exact canonical Origin, JSON, idempotency key, and `schema_version`, `grant_id`, `expected_revision`, and `expected_digest`. It uses no cookie or CSRF because the grant is non-ambient and single-use. The route exception is exact; it never extends to other Jobs APIs.

In one transaction the API repeats all grant/approval/discovery checks, consumes grant and approval, inserts the unresolved attempt, transitions the job to `handed_off`, appends the audit event, and stores the redacted idempotent response. The export contains:

```text
schema_version = 1
api_origin
job_id, job_type, typed_instructions
approval_id, approved_job_revision, handed_off_job_revision
request_digest, approval_expires_at_unix_ms
attempt_id, attempt_revision = 1
lease_expires_at_unix_ms = approval_expires_at_unix_ms
outcome_grace_expires_at_unix_ms = lease_expiry + 600 seconds
candidate_plan {
  project_path, worktree_root, base_branch, base_commit,
  new_branch, target_worktree_path, protected_branches
}
export_digest
```

`export_digest` is SHA-256 over canonical serialization of every field except itself. The approved and handed-off revisions are distinct, preventing ambiguity about the approval revision and post-claim job revision. Candidate data comes from stored advisory arguments revalidated against discovery; no native fingerprint is claimed.

An identical claim retry with the same grant and idempotency key reconstructs the original export without a second transition. A different key, body, grant, job, or authorization scope conflicts. Claim response bodies are capped at 16 KiB; request/outcome bodies remain at or below 8 KiB.

### D6. Keep runner transport narrow and fail closed

The runner builds a fixed HTTPS client with verified TLS, no redirects, no environment proxy, no cookies, no ambient SSH/Pi/provider credentials, bounded connect/total timeouts, and exact route construction from the validated job/attempt ids. The response `api_origin` must exactly match `--api-origin`. Only the following routes exist for a grant:

- `POST /api/jobs/{id}/execution-claim`
- `GET /api/jobs/{id}/execution-attempts/{attempt_id}/runner-status`
- `POST /api/jobs/{id}/execution-attempts/{attempt_id}/outcome`

After claim, the grant no longer depends on the browser session and cannot claim again. It authorizes only status for that attempt and terminal outcome submission until the outcome grace expires. This preserves native evidence if the owner logs out while Git is running. After grace, outcome upload is refused and browser reconciliation is required; status remains available for recovery.

For isolated HTTPS acceptance, inject a private test CA through the transport fixture or an explicit bounded CA-file option. There is no insecure-certificate, redirect-following, arbitrary-URL-path, or proxy option.

### D7. Make native preview and TTY confirmation the mutation gate

Before network claim, the runner validates TTY, owner identity, origin/job arguments, and receipt directory. After claim it:

1. Strictly deserializes the export with unknown-field rejection, validates all bindings and `export_digest`, enforces size/expiry, and verifies the job has no existing-worktree binding.
2. Fetches runner-status and aborts before preview if cancellation is requested, owner execution/attempt state conflicts, or the status call cannot establish safety.
3. Constructs `OperatorRequest` only from candidate plan fields. Typed instructions remain opaque and are never printed as commands, passed to the operator, placed in argv/env, or used to derive paths.
4. Calls `preview_workspace` and requires every returned `OperatorPlan` field to equal the candidate plan. A blocker/divergence produces `rejected` with `mutation_attempted=false`.
5. Displays the canonical native plan, full fingerprint, job id, web digest, approval expiry, and an explicit untrusted-data notice. The owner must type `CREATE <job-id> <full-native-fingerprint>` at the TTY. There is no `--yes`, saved answer, default, or noninteractive path.
6. Immediately before creation, fetches runner-status again and checks local signal/cancellation state, lease expiry, and exact confirmation. Any status/transport uncertainty rejects before mutation.
7. Calls `create_workspace` with `confirmed=true` and the exact native fingerprint. Its second preflight and fixed Git/postcondition behavior remain authoritative.

A successful result requires `mutation_attempted=true`, native plan/fingerprint, and the operator's verified success. `rejected` and `cancelled` require no mutation attempt. `failed` and `partial_failure` preserve the operator distinction and bounded recovery guidance.

### D8. Define cancellation and interruption races conservatively

Browser cancellation after claim uses `POST /api/jobs/{id}/execution-attempts/{attempt_id}/cancel` with the normal session/Origin/CSRF/idempotency boundary and expected attempt revision. It only sets `cancel_requested`; it never reports rollback.

The runner checks that flag before preview and again immediately before creation. A local SIGINT/SIGTERM before creation sets the same cooperative cancellation state. Once `create_workspace` begins, the signal handler only records the race and waits for the bounded operator result; it does not kill arbitrary processes or report `cancelled`. The actual operator outcome is uploaded with `cancellation_raced=true`. A forced kill or host/process failure leaves the attempt unresolved and eventually `outcome_unknown`.

This cannot eliminate the narrow race between the last status check and Git mutation. The design makes that race visible and forbids false artifact-absence/rollback claims instead of pretending distributed cancellation is transactional.

### D9. Make outcome upload idempotent and late evidence recoverable

The outcome body includes `schema_version`, expected attempt revision, export digest, canonical native plan/fingerprint, terminal outcome and phase, mutation-attempted/cancellation-raced flags, bounded started/confirmed/completed timestamps, sanitized recovery code/guidance, canonical `outcome_digest`, and local `receipt_digest`.

The runner atomically writes the sanitized receipt before attempting upload. Receipt filenames derive from attempt id, and receipt bytes contain no instructions or grant. The API validates binding, allowed state transition, timestamp ordering, lease rules, and outcome/postcondition consistency:

- Native mutation may start only before lease expiry. Completion may be later and is marked late.
- The same grant may submit the terminal outcome until the ten-minute outcome grace expires. Identical retries return the stored result; conflicting outcomes never overwrite the first.
- An outcome after grace requires `POST /api/jobs/{id}/execution-attempts/{attempt_id}/reconcile` through an active browser session with fresh step-up verification, Origin/CSRF/JSON/idempotency, expected attempt revision, matching outcome/receipt digests, and explicit confirmation that the runner stopped and native artifacts were inspected.
- Reconciliation appends late/operator-attested provenance. It never calls Git, creates a new lease, or hides the earlier unknown interval.
- `outcome_unknown` may be explicitly recovery-acknowledged without inventing a native result. That releases the project lock only after the fresh operator confirmation; the display remains unknown, not failed or succeeded.

GET responses compute expired/unconfirmed presentation without mutating on reads. The first subsequent cancellation/outcome/reconciliation transaction records the corresponding unknown/late audit transition atomically.

### D10. Add sanitized evidence and truthful Jobs UI

Extend shared DTOs and the existing Jobs store rather than creating another database. An authenticated `GET /api/jobs/execution-status` reports only owner-execution enablement/availability. `GET /api/jobs/{id}/execution-attempt` returns the latest/only attempt with status, revisions, lease/grace, native plan/fingerprint, outcome provenance, cancellation/recovery state, and digests. No grant hash, session hash, raw instructions copy, raw output, or internal database path is exposed.

The Jobs page:

- Keeps manual handoff unchanged.
- Shows owner execution disabled/unavailable independently of Jobs status.
- Offers **Prepare owner-runner grant** only for an eligible approved job with the in-memory approval token. The grant is displayed once with secret handling guidance and is never put in URLs, browser storage, or logs.
- Shows the fixed runner invocation without the grant and explains that claiming changes `handed_off`, not success.
- Shows native fingerprint and owner-runner/API-verification provenance, unresolved/late/cancel-requested states, and recovery guidance.
- Offers cancellation request and fresh-step-up reconciliation only as evidence operations; no Run, Execute, Create Worktree, Launch Agent, cleanup, or automatic retry control exists.
- Preserves accessible dialogs, textual labels, responsive code overflow, and light/dark themes.

Existing `JobView` and manual handoff contracts remain intact; execution data is fetched additively. Tasks, AI Usage, Projects, Worktrees, and their parsers/stores remain untouched.

### D11. Roll out schema v2 with an explicit compatible recovery release

1. **Release A:** Stage an independently buildable compatibility baseline with no runner, owner execution routes, or forward-migration entry point. Declare supported existing schemas separately from ordinary-startup migration (`job_schema_existing_min_version: 1`, `job_schema_version: 2`, `job_schema_startup_migration_target: null`). This is an intrinsic release property, not an operator override. Keep the legacy interpretation and migration guard for older metadata. Check an existing Jobs schema again after a non-migrating release transition. Unexpected advancement fails closed; if live schema or compatible recovery cannot be confirmed, stop API activation, retain the selected artifact and state, and report incomplete recovery rather than restoring a schema-1-only API.
2. **Release B (later approval):** Install/restart with execution disabled and no implicit migration, even if execution configuration is present. A separate explicitly authorized offline migration operation, not `configure` or API startup, must validate the distinct retained Release A before writing. Verify checksums, binaries, existing-schema support, and independent build provenance (distinct source revisions and API binary identity, not renamed copies); verify compatible recovery in fixtures before production use. Never edit an old manifest to pretend support.
3. After migration use only schema-2-compatible recovery; never downgrade the database, restore a backup automatically, or choose the original schema-1-only release. Verify preserved Jobs/manual handoff and take a fresh v2 owner-safe backup with isolated restore before separately approving execution activation.
4. Stop at the Release A milestone and report isolated evidence before implementing Release B. A pre-v2 backup is recovery data for an independently approved restore procedure, not proof of application rollback.

A v2 compatibility artifact prepared for recovery is not, by itself, independent application rollback acceptance; the earlier native acceptance limitation remains explicit.

### D12. Leave a receipt-based Pi extension seam, with no launch implementation

A successful receipt supplies `job_id`, `attempt_id`, canonical worktree path, new branch, pinned commit, native fingerprint, and request/export/outcome digests. A future separately approved change can let the owner select that receipt, validate freshness/ownership again, run frozen dependency setup deliberately, and invoke `scripts/container-pi` from the created worktree so the existing wrapper starts `scripts/pi-workspace.sh` in `dev-moto-dev-center` at the identical path.

This phase defines no launch queue, webhook, event, prompt construction, agent command, Docker call, Workmux invocation, or automatic handoff of instructions. Any future agent prompt must continue to treat job instructions as untrusted input and requires its own approval/specification.

### D13. Verification strategy

- **Core/API:** strict DTO tests; grant scope/expiry/revocation; idempotent/redacted responses; approval race; per-job/project concurrency; migration row/hash preservation; v2 newer-schema refusal; cancellation/outcome/reconciliation state tables; route and secret-leak audits.
- **Runner:** mock fixed transport for protocol failures plus temporary Git repositories for native preview/create. Use a PTY harness for confirmation, non-TTY refusal, hidden grant input, signals, and cancellation races. Verify no instruction reaches operator inputs and receipts are `0600` in an existing `0700` directory.
- **Isolated end-to-end:** temporary HTTPS API/discovery/Jobs database and temporary owner repositories; cover draft→review→approval→grant→claim→preview→confirmation→creation→outcome→discovery refresh, plus failed upload and late reconciliation. No production host state.
- **Frontend/deployment:** truthful UI states and secret handling; runner package/checksum/compatibility; recovery-release acceptance/refusal; disabled-by-default activation; failed transaction and v1/v2 preservation; Tasks/AI Usage regression.
- Run focused suites, `just check`, `just build`, and `just smoke-dev`. Native production migration/execution remains separately approved and unchecked in `tasks.md` until actually performed.

## Risks / Trade-offs

- **Owner runner compromise has owner repository privileges** → Narrow fixed operation, no resident process, strict export, TTY confirmation, no credential relay, and no claim of UID isolation.
- **Grant theft before claim** → 120-second maximum TTL, TLS, job/session/digest/credential binding, hash-only storage, single-use consumption, revocation, and no grant in argv/logs/receipts.
- **Claim response loss can confuse the owner** → Same-key idempotent reconstruction returns the same export; grant issuance replay is redacted and supports safe replacement before claim.
- **Cancellation can race Git** → Cooperative double-check, explicit race evidence, no automatic cleanup or artifact-absence claim, unresolved lock on uncertainty.
- **Outcome loss can block later project jobs** → Intentional fail-closed lock, owner-only receipt, grace upload, fresh-step-up reconciliation, and explicit stopped/inspected acknowledgement.
- **Native operator postconditions are not independently API-verified** → Label all outcomes owner-runner reported; retain native fingerprint/plan/outcome/receipt digests and tamper-evident audit events.
- **Audit table rebuild could damage historical evidence** → Transactional copy preserving sequence/hash bytes, chain verification before commit, failed-migration fixtures, and pre-upgrade owner-safe backup.
- **Schema recovery could select an incompatible release** → Explicit prevalidated recovery release and transaction-phase recovery selection; v1 rollback remains refused.
- **Runner acceptance could be mistaken for dedicated executor acceptance** → Documentation and specs keep same-owner and Model 1 evidence categories separate.
- **Approval token remains in-memory only** → Reload cannot mint a grant, matching current manual-outcome behavior; the UI must explain this rather than persist the token insecurely.

## Migration Plan

Implementation begins with additive DTO/store/protocol and isolated tests, then runner and UI, then packaging/deployment assets. No production state is touched by repository checks. The production sequence, when separately approved later, is backup/isolated restore → staged v2-compatible recovery release → dry-run → schema upgrade with execution disabled → existing-Jobs regression and fresh v2 backup → explicit execution activation → isolated native runner acceptance → individually approved owner-run job.

Disablement stops new grants/claims and preserves all evidence. Application rollback must remain at or above Jobs schema v2. Restore of a pre-v2 backup requires the documented separately approved maintenance process and a compatible application; it is not an automatic deployment rollback.

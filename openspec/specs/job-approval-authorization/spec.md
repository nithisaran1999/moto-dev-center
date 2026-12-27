# job-approval-authorization Specification

## Purpose

Defines explicit job authorization, approval digest binding and expiry, stale-request rejection, replay prevention and idempotency, and the gated read-only handoff to the manual workspace operator CLI.

## Requirements

### Requirement: Explicit authorization for creation, review, and approval
The authenticated single-operator principal SHALL hold only the capabilities `job:create`, `job:review`, `job:approve`, and `job:handoff:prepare`; login alone SHALL NOT authorize approval. Approval SHALL require an explicit separate action with fresh step-up verification of the operator credential, an explicit review state, and an explicit confirmation payload; create SHALL NOT imply review or approval, and no role assignment or second user SHALL exist.

#### Scenario: Authenticated operator creates and reviews a job
- **WHEN** an authenticated operator submits a valid job and later explicitly marks it reviewed
- **THEN** creation requires `job:create` and review requires `job:review` on the current revision, and approval remains ungranted

#### Scenario: Approval requires explicit step-up confirmation
- **WHEN** a request attempts approval in `draft`, without fresh step-up verification, or without explicit confirmation of the canonical digest
- **THEN** the API returns HTTP 409 or 403 and no approval token or state change is produced

### Requirement: Approval binding to an immutable request digest
Approval SHALL bind a unique approval identifier to the job identifier, current job revision, server-side SHA-256 web job digest over canonicalized allowlisted intake fields (type, canonical project, optional worktree, pinned base branch/commit, bounded instructions), session identifier, approval timestamp, and bounded expiry. The API SHALL issue a single-use server-bound approval token consumed only by an authorized handoff outcome write.

#### Scenario: Approval binds exact reviewed parameters
- **WHEN** the operator explicitly approves a reviewed job with fresh step-up verification
- **THEN** the API stores the approval binding and returns a single-use approval token tied to that exact request digest and expiry

#### Scenario: Approval is bound to identity and session
- **WHEN** an approval token or digest from another session, job, or revision is presented
- **THEN** the API rejects it with HTTP 403 or 409 and records a sanitized denial event

### Requirement: Approval expiry and stale-request rejection
Approvals SHALL expire after a bounded configured TTL, and jobs in non-terminal states SHALL expire after a bounded intake TTL. Before approval, handoff preparation, or handoff outcome recording, the API SHALL revalidate the active session, job revision, recomputed canonical request digest, discovery snapshot and pinned base commit freshness, configured preview fingerprint, and approval expiry; any mismatch or expiry MUST reject the request without transition or handoff output.

#### Scenario: Stale or expired approval is rejected
- **WHEN** an approval is past expiry, the session was revoked, or the job revision, request digest, base commit, or project snapshot changed after approval
- **THEN** the API returns HTTP 409 with a structured stale/expired code, makes no transition or handoff bundle, and appends a sanitized rejection event

#### Scenario: Unexpired approval permits repeatable side-effect-free reads
- **WHEN** all bindings and freshness checks pass for an unexpired approval
- **THEN** the API returns the immutable handoff bundle without consuming the approval token or changing job status

### Requirement: Idempotency and replay prevention
Every job and approval mutation SHALL require a bounded `Idempotency-Key` and `expected_revision`, persisted atomically with the request digest and response status. Repeating the same key and identical digest SHALL return the original stored response without a new transition or audit event; reusing the key with a different digest, replaying a consumed approval or step-up nonce, or supplying a stale revision MUST return HTTP 409 without state mutation.

#### Scenario: Identical retry is idempotent
- **WHEN** a client repeats a mutation with the same idempotency key and identical canonical request digest
- **THEN** the API returns the original stored response without incrementing the revision or appending a duplicate event

#### Scenario: Replay and key reuse are rejected
- **WHEN** an idempotency key is reused with different content, a consumed approval token or step-up nonce is replayed, or an expected revision is stale
- **THEN** the API returns HTTP 409 with a structured conflict code and no job, approval, or handoff state changes

### Requirement: Safe manual handoff to moto-workspace-operator
An approved, unexpired approval SHALL yield only a side-effect-free handoff bundle of reviewed parameters, advisory preview arguments, web job digest, expiry, and manual `moto-workspace-operator` preview/ `--confirm` command text. The `handed_off` status SHALL be entered only by an explicit authenticated, authorized, audited outcome write and MUST NOT be interpreted as verified execution success. The API SHALL NOT execute Git/CLI, expose `/api/workspace-operations/*`, or hold credentials.

#### Scenario: Approved job yields a reviewed manual handoff bundle
- **WHEN** the operator prepares a handoff from a valid unexpired approval
- **THEN** the UI displays the exact reviewed parameters, fingerprint, canonical release binary path, non-root owner requirement, and explicit `--confirm`/expected-fingerprint commands with no execution button

#### Scenario: Handoff read is side-effect free and contains no credentials
- **WHEN** a handoff bundle is read one or more times
- **THEN** no approval token is consumed, no audit transition is appended, status remains `approved`, and no SSH agent socket, private key, `/srv/pi` content, password, token, shell/argv, fetch/force/delete, agent launch, or execution capability is present

#### Scenario: Handed_off is operator-reported only
- **WHEN** an explicit authorized outcome write transitions a job to `handed_off`
- **THEN** the API records an operator-reported sanitized code without claiming verified CLI execution or success

### Requirement: Separation of web job digest and native operator fingerprint
The server-generated web job digest SHALL be an approval/replay binding computed only from stored web job fields and cached discovery metadata. The API MUST NOT execute Git, shell commands, or access repositories directly to obtain native workspace-operator preview evidence; the native SHA-256 plan fingerprint is produced only by the operator's CLI preview and is authoritative for confirmation.

#### Scenario: Web digest never impersonates a native fingerprint
- **WHEN** a job is approved or its handoff is read
- **THEN** the API exposes the web job digest and labeled non-authoritative advisory arguments, and never claims a native operator fingerprint

#### Scenario: No API-side repository or Git access
- **WHEN** approval or handoff code and routes are inspected or exercised
- **THEN** no Git invocation, shell, subprocess, or direct repository file access occurs and live preview divergence requires operator re-review

#### Scenario: Handoff outcome recording is sanitized and bounded
- **WHEN** an operator explicitly records a manual CLI outcome with the matching fingerprint
- **THEN** only `succeeded`, `rejected`, `failed`, or `partial_failure` and bounded manual recovery guidance are stored as an allowed `approved` to `handed_off` transition, with no automatic retry or cleanup

### Requirement: Authorization, binding, expiry, replay, and handoff rejection tests
Automated tests SHALL verify the single-operator authorization matrix, step-up requirement for approval, digest and session/approval binding, expiry and stale revalidation on changed revision/digest/base commit/project/session, idempotent retries, replayed nonces/tokens, idempotency-key misuse, handoff immutability and credential isolation, sanitized outcome recording, and absence of `/api/workspace-operations/*` or process execution.

#### Scenario: Authorization and replay negative matrix passes
- **WHEN** the authorization and handoff test suite runs
- **THEN** every unauthorized, stale, expired, replayed, malformed, or credential-bearing case is rejected without transition, execution, or sensitive logging

#### Scenario: Tests use isolated fixtures only
- **WHEN** authorization tests execute
- **THEN** they use temporary databases, cached snapshots, in-process routers, and fake operator CLI text without invoking Git, the real CLI, Tailscale, SSH, or Docker

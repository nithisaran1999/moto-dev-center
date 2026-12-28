# Spec Delta

## ADDED Requirements

### Requirement: Single-use owner-runner grant and atomic claim
An authenticated operator with `job:handoff:prepare` SHALL exchange a valid approval token for a random short-lived runner grant bound to the job, revision, digest, approval, session, credential, and expiry. Only a successful claim SHALL consume the approval and grant and create the execution attempt.

#### Scenario: Grant issuance preserves approval bindings
- **WHEN** the operator submits the current approval token, expected revision/digest, active session, CSRF, Origin, and idempotency key for an eligible approved job
- **THEN** the API stores only the grant hash, returns the grant once with its bounded expiry, and leaves the approval unconsumed until claim

#### Scenario: Replacement and expiry invalidate unclaimed grants
- **WHEN** a replacement grant is issued, a grant expires, or its session/credential/job binding is revoked or changed before claim
- **THEN** prior unclaimed grants are refused and no execution attempt or job transition is created

#### Scenario: Claim and manual outcome are mutually exclusive
- **WHEN** a valid grant claims the job or a manual handoff outcome consumes the same approval
- **THEN** one atomic transaction wins, the other path receives replay/state conflict, and only the claim creates an owner-runner attempt

## MODIFIED Requirements

### Requirement: Approval binding to an immutable request digest
Approval SHALL bind a unique id to the job/revision, SHA-256 web digest over canonical type/project/optional worktree/base branch/commit/instructions, session, timestamp, and bounded expiry. Its single-use token SHALL be consumed only by manual handoff outcome or runner claim. Every runner grant SHALL retain the same job/revision/digest/approval/session/credential bindings.

#### Scenario: Approval binds exact reviewed parameters
- **WHEN** the operator explicitly approves a reviewed job with fresh step-up verification
- **THEN** the API stores the approval binding and returns a single-use approval token tied to that exact request digest and expiry

#### Scenario: Approval is bound to identity and session
- **WHEN** an approval token, runner grant, or digest from another session, job, revision, credential, or approval is presented
- **THEN** the API rejects it with HTTP 403 or 409 and records a sanitized denial event

#### Scenario: Runner grant cannot broaden approval scope
- **WHEN** a runner grant is issued or claimed
- **THEN** its job, revision, digest, approval, session, and credential bindings exactly match the stored approval and it cannot authorize another operation

### Requirement: Approval expiry and stale-request rejection
Approvals and non-terminal jobs SHALL expire within bounded TTLs. Before approval, manual handoff/outcome, grant issuance, or claim, the API SHALL revalidate session, revision, canonical digest, fresh non-truncated discovery/base commit, preview parameters, and expiry. Any mismatch or expiry MUST reject without transition or handoff output.

#### Scenario: Stale or expired approval is rejected
- **WHEN** an approval is past expiry, the session was revoked, or the job revision, request digest, base commit, or project snapshot changed after approval
- **THEN** the API returns HTTP 409 with a structured stale/expired code, makes no transition or handoff bundle, and appends a sanitized rejection event

#### Scenario: Unexpired approval permits repeatable side-effect-free reads
- **WHEN** all bindings and freshness checks pass for an unexpired approval
- **THEN** the API returns the immutable handoff bundle without consuming the approval token or changing job status

#### Scenario: Claim requires freshness at the mutation boundary
- **WHEN** a runner grant is issued or claimed after any binding, session, discovery, revision, digest, or expiry change
- **THEN** no grant, attempt, approval consumption, or `handed_off` transition is produced

### Requirement: Idempotency and replay prevention
Every job, approval, and execution mutation SHALL require a bounded `Idempotency-Key` and expected job/attempt revision, persisted atomically with request digest and response. Identical retry through the original scope SHALL return the stored response without a new transition/audit. Key reuse with different content, replayed one-time values, or stale revisions MUST return HTTP 409 without mutation.

#### Scenario: Identical retry is idempotent
- **WHEN** a client repeats a mutation with the same idempotency key and identical canonical request digest through the original session or attempt-scoped grant scope
- **THEN** the API returns the original stored response without incrementing a revision, creating another attempt, or appending a duplicate event

#### Scenario: Replay and key reuse are rejected
- **WHEN** an idempotency key is reused with different content, a consumed approval, runner grant, or step-up nonce is replayed, or an expected revision is stale
- **THEN** the API returns HTTP 409 with a structured conflict code and no job, approval, handoff, or execution-attempt state changes

#### Scenario: One-time secrets are not recoverable from replay storage
- **WHEN** grant issuance, approval, or another one-time-secret mutation is stored for idempotency
- **THEN** only a redacted response is persisted and an identical retry cannot recover or regenerate a consumed secret

# Spec Delta

## ADDED Requirements

### Requirement: Execution-attempt persistence preserves Jobs schema safety
Execution grants, attempts, outcomes, and reconciliation evidence SHALL use additive versioned migrations in the dedicated Jobs database. Existing jobs, manual handoffs, approvals, idempotency records, and audit chains SHALL be preserved transactionally without changing Tasks or AI Usage storage.

#### Scenario: Existing Jobs database migrates without data loss
- **WHEN** the separately authorized offline migration runs against schema 1 after schema-2 recovery compatibility is verified
- **THEN** it adds execution tables/indexes transactionally, preserves every prior row and audit link, advances `user_version` exactly once, and leaves Tasks and AI Usage bytes untouched

#### Scenario: Non-migrating startup preserves existing Jobs and execution data
- **WHEN** either release starts or restarts with existing Jobs schema 1 or 2, even with execution configuration present
- **THEN** `user_version` remains unchanged, normal authentication and manual handoff remain available, and disabled or unavailable execution never deletes attempts, grants, or audit evidence

#### Scenario: Migration or newer-schema handling fails closed
- **WHEN** migration fails or an older release encounters a newer Jobs schema
- **THEN** no partial execution schema or state change is exposed, job endpoints fail closed as appropriate, and unrelated endpoints/databases remain untouched

## MODIFIED Requirements

### Requirement: Explicit job lifecycle and allowed state transitions
Job status SHALL be `draft`, `reviewed`, `approved`, `handed_off`, `rejected`, `cancelled`, or `expired`. Only `draft→reviewed/cancelled/expired`, `reviewed→approved/rejected/cancelled/expired`, and `approved→handed_off/cancelled/expired` are allowed. Terminal jobs are immutable; each transition requires expected revision, increments once, and appends audit. Runner claim MAY perform `approved→handed_off`; attempt state/revision remains separate.

#### Scenario: Valid explicit transition advances status
- **WHEN** an authorized request transitions a job along an allowed edge with the current expected revision
- **THEN** the status changes, the revision increments once, timestamps refresh, and an audit event is appended

#### Scenario: Runner claim hands off without claiming success
- **WHEN** an atomic owner-runner claim consumes a valid approval
- **THEN** the job enters terminal `handed_off` exactly once, a separate attempt tracks native execution, and neither status means verified execution success

#### Scenario: Illegal transition or stale revision is rejected
- **WHEN** a request attempts `draft` to `approved`/`handed_off`, modifies a terminal job state, changes job revision for an attempt update, or supplies a stale expected revision
- **THEN** the API returns HTTP 409 with a structured state or revision conflict and leaves the job and audit log unchanged

### Requirement: Sanitized append-only audit events
Every auth, intake, lifecycle, handoff, and execution outcome SHALL append a SHA-256 hash-chained event with sequence, UTC time, opaque ids, request digest, and sanitized codes. The chain is tamper-evident, not tamper-proof against root or a compromised API. Events/errors MUST exclude instructions, credentials, grants/tokens, headers, IPs, Tailscale identities, source, raw CLI output, and recovery free text.

#### Scenario: Lifecycle actions are auditable without sensitive contents
- **WHEN** a job is created, reviewed, approved, and handed off manually or to an owner runner
- **THEN** the audit log contains chained events for each action with only opaque identifiers, digests, and sanitized codes

#### Scenario: Execution evidence links without sensitive contents
- **WHEN** a grant is issued, claimed, cancelled, completed, marked unknown, or reconciled
- **THEN** the audit chain links the job/approval/attempt and native digest evidence by opaque identifiers without storing grants, instructions, raw output, or unbounded guidance

#### Scenario: Rejected actions produce sanitized denial events
- **WHEN** an intake, review, approval, handoff, claim, outcome, cancellation, or reconciliation request is rejected
- **THEN** a sanitized denial event is appended without storing submitted text, credentials, grants, or headers

### Requirement: Read-only Dashboard job intake and lifecycle UI
The Dashboard SHALL provide a session-gated job surface with bounded intake, canonical review, manual handoff, owner-runner grant preparation, attempt status, cancellation request, and recovery views. It SHALL show truthful disabled/stale/expired/unknown states and MUST NOT execute workspace creation, expose an execution endpoint, or imply that handoff, cancellation, or runner-reported success is API-verified.

#### Scenario: Unauthenticated or disabled UI shows truthful state
- **WHEN** no operator session is active or job activation is disabled
- **THEN** the job surface prompts for login or reports disabled/unavailable and shows no job data or connected-backend indicator

#### Scenario: Intake and review views reflect canonical server data
- **WHEN** an authenticated operator opens the job surface
- **THEN** project options come from discovery snapshots, bounded fields show limits, and review/manual-handoff views display canonical parameters, digest, fingerprint, and expiry without execution controls

#### Scenario: Runner grant preparation is explicit and non-executing
- **WHEN** an approved job is eligible for owner-mediated creation
- **THEN** the UI offers a clearly labeled grant-preparation action, displays the one-time grant and exact manual runner invocation without embedding secrets in URLs/storage/logs, and states that no worktree was created by the browser

#### Scenario: Attempt and cancellation states remain truthful
- **WHEN** an attempt is claimed, awaiting confirmation, cancelled, completed, partial, late, or outcome-unknown
- **THEN** the UI displays runner-reported provenance, native fingerprint when present, freshness/expiry, and manual recovery state without a Run/Execute/Create Worktree/Launch Agent/cleanup control or rollback claim

#### Scenario: Dashboard job UI remains accessible and consistent
- **WHEN** the job surface is used via keyboard/screen readers on desktop or mobile in light or dark themes
- **THEN** native accessible controls, textual status labels, scrollable code blocks, secret-field warnings, and existing design tokens are used without relying on color alone

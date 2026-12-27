# web-job-intake Specification

## Purpose

Defines bounded `fix_bug` and `refactor` web job intake, discovered-project selection, explicit job lifecycle and state transitions, dedicated persistent job records, sanitized audit events, and read-only Dashboard presentation requirements.

## Requirements

### Requirement: Bounded job types and structured instructions
Job creation SHALL accept only `fix_bug` or `refactor` and only allowlisted, bounded structured instruction fields for the chosen type, including a short summary and bounded detail fields. Inputs SHALL reject unknown fields, unknown types, control characters, command or shell syntax, absolute paths, environment or credential material, and values beyond defined character/field-count bounds without creating a record.

#### Scenario: Valid typed job is created
- **WHEN** an authenticated operator submits a `fix_bug` or `refactor` job with valid bounded structured instructions
- **THEN** the API stores a normalized job with revision `1` and UTC millisecond timestamps and returns it with a canonical request digest

#### Scenario: Unbounded or unsafe instructions are rejected
- **WHEN** a request uses an unsupported type, unknown field, oversized text, control character, shell/argv syntax, absolute path, or credential-like value
- **THEN** the API returns HTTP 400 with a structured validation error and creates no job row or audit event

### Requirement: Discovered-project selection and optional worktree binding
A job SHALL reference exactly one canonical project path selected from the current cached project discovery snapshot, and MAY reference one discovered linked worktree belonging to that project. Free-form project paths, path traversal, symlinks, undiscovered repositories, mismatched worktree/project pairs, and truncated or unavailable discovery context MUST be rejected without storing the job.

#### Scenario: Discovered project and matching worktree are accepted
- **WHEN** a job selects a canonical project path and optional linked worktree present and fresh in the current discovery snapshot
- **THEN** the job stores those canonical references and reports them as resolved

#### Scenario: Undiscovered or degraded project context is rejected
- **WHEN** the selected project or worktree is missing, non-canonical, mismatched, stale beyond the allowed freshness bound, or the snapshot is unavailable/truncated
- **THEN** the API returns a structured validation or context-unavailable error and stores no job

### Requirement: Explicit job lifecycle and allowed state transitions
Each job SHALL have an explicit status from `draft`, `reviewed`, `approved`, `handed_off`, `rejected`, `cancelled`, or `expired`, with only the transitions `draft` to `reviewed`/`cancelled`/`expired`, `reviewed` to `approved`/`rejected`/`cancelled`/`expired`, and `approved` to `handed_off`/`cancelled`/`expired`. Terminal states SHALL be immutable; every successful transition SHALL require an expected revision, increment it exactly once, and append an audit event.

#### Scenario: Valid explicit transition advances status
- **WHEN** an authorized request transitions a job along an allowed edge with the current expected revision
- **THEN** the status changes, the revision increments once, timestamps refresh, and an audit event is appended

#### Scenario: Illegal transition or stale revision is rejected
- **WHEN** a request attempts `draft` to `approved`/`handed_off`, modifies a terminal state, or supplies a stale expected revision
- **THEN** the API returns HTTP 409 with a structured state or revision conflict and leaves the job and audit log unchanged

### Requirement: Dedicated owner-only persistent job records
Job records SHALL be stored in a dedicated API-owned SQLite database separate from `tasks.sqlite3` and AI usage storage, with `0700` owner-only directory, `0600` database and sidecar files, no symlinks, versioned transactional migrations, and bounded busy handling. Unsafe, wrongly owned, group/world-accessible, corrupt, or newer-schema storage MUST fail closed while leaving existing read-only endpoints and other databases untouched.

#### Scenario: Job records persist safely across restarts
- **WHEN** the API restarts against valid owner-only job storage
- **THEN** previously created jobs retain their identifiers, fields, status, revision, and timestamps without touching task or AI usage databases

#### Scenario: Unsafe or incompatible job storage is refused
- **WHEN** the job state directory or files are symlinked, group-accessible, wrongly owned, or have a newer schema version
- **THEN** job endpoints report storage unavailable/incompatible without creating files or affecting unrelated endpoints

### Requirement: Sanitized append-only audit events
Every auth, intake, review, approval, handoff, expiry, and cancellation outcome SHALL append an append-only SHA-256 hash-chained audit event with sequence, UTC timestamp, opaque identifiers, request digest, and sanitized codes. The chain is tamper-evident within API-owned storage, not tamper-proof against root or a compromised API process. Audit events and errors MUST NOT contain instructions, credentials, tokens, headers, IPs, Tailscale identities, repository source, or CLI output.

#### Scenario: Lifecycle actions are auditable without sensitive contents
- **WHEN** a job is created, reviewed, approved, and handed off
- **THEN** the audit log contains chained events for each action with only opaque identifiers, digests, and sanitized codes

#### Scenario: Rejected actions produce sanitized denial events
- **WHEN** an intake, review, approval, or handoff request is rejected
- **THEN** a sanitized denial event is appended without storing submitted text, credentials, or headers

### Requirement: Read-only Dashboard job intake and lifecycle UI
The Dashboard SHALL provide a session-gated job surface with a bounded `fix_bug`/`refactor` intake form, discovered-project selector, canonical review view, and read-only approval-bound handoff view, plus explicit logout and expiry states. It SHALL show truthful disabled/unavailable/stale/expired states, never demo or fabricated connected data, and contain no execution, Run, Execute, Create Worktree, Launch Agent, or cleanup controls.

#### Scenario: Unauthenticated or disabled UI shows truthful state
- **WHEN** no operator session is active or job activation is disabled
- **THEN** the job surface prompts for login or reports disabled/unavailable and shows no job data or connected-backend indicator

#### Scenario: Intake and review views reflect canonical server data
- **WHEN** an authenticated operator opens the job surface
- **THEN** project options come from discovery snapshots, bounded fields show limits, and review/handoff views display canonical parameters, digest, fingerprint, and expiry without execution controls

#### Scenario: Dashboard job UI remains accessible and consistent
- **WHEN** the job surface is used via keyboard/screen readers on desktop or mobile in light or dark themes
- **THEN** native accessible controls, textual status labels, scrollable code blocks, and existing design tokens are used without relying on color alone

### Requirement: Intake, lifecycle, persistence, and UI acceptance tests
Automated backend and frontend tests SHALL cover bounded type/instruction validation, project/worktree selection and degraded snapshots, all allowed and illegal state transitions, revision conflicts, persistence and storage permission refusal, sanitized audit chaining, UI disabled/login/intake/review/handoff states, and absence of execution controls using temporary fixtures and static source assertions only.

#### Scenario: Intake and lifecycle suite passes with negative cases
- **WHEN** backend and frontend test suites run
- **THEN** valid lifecycle paths, all illegal transitions, unsafe inputs, storage failures, and UI safety assertions pass without touching real repositories or services

#### Scenario: Tests require no host state
- **WHEN** intake tests execute
- **THEN** they use in-process routers, temporary databases, cached snapshot fixtures, and static UI fixtures without production state, Tailscale, SSH, or Docker

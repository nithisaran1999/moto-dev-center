# tasks-api Specification

## Purpose

Defines the typed task HTTP API with disabled-by-default configuration, read-only GET semantics, canonical-origin mutation protection, validation, lifecycle operations, queries, structured errors, and explicit single-operator trust documentation.

## Requirements

### Requirement: Disabled by default and fail-closed task configuration
The task API SHALL be disabled unless `MOTO_TASKS_ENABLED=true` is explicitly configured, and enabled access SHALL fail closed unless a valid single canonical trusted origin and validated storage are also configured. Missing, blank, wildcard, multi-value, non-canonical, or malformed origin configuration MUST make task endpoints report explicit disabled/configuration-unavailable errors without serving task data; existing endpoints MUST remain unchanged.

#### Scenario: Default configuration leaves tasks disabled
- **WHEN** the API starts without explicit task enablement or with task enablement false
- **THEN** all task endpoints return a structured disabled error and no task database is opened or task list is returned

#### Scenario: Enabled without a valid canonical origin fails closed
- **WHEN** task enablement is true but the trusted canonical origin is missing, blank, wildcarded, malformed, contains a path/query/fragment/userinfo, or lists multiple origins
- **THEN** task endpoints report configuration unavailable and never serve or mutate task data while existing endpoints remain available

### Requirement: Task collection query contract
`GET /api/tasks` SHALL accept bounded optional `q` search, status/priority filters, exact project/worktree filters, archived selector (`exclude` default, `include`, `only`), sort/order, limit, and offset. Invalid, repeated, unknown, control-character, or conflicting parameters SHALL return HTTP 400. Responses SHALL include `items`, `total`, `limit`, and `offset` in deterministic order with an identifier tie-breaker.

#### Scenario: Filters and pagination narrow results
- **WHEN** a client requests tasks filtered by status, priority, project, worktree, search text, and archived selection with a valid limit and offset
- **THEN** the response contains only matching tasks, accurate total count, deterministic page ordering, and echoed limit and offset

#### Scenario: Archived tasks are excluded by default
- **WHEN** a client lists tasks without an archived selector
- **THEN** active tasks are returned and archived tasks are omitted unless `archived=include` or `archived=only` is requested

#### Scenario: Invalid query returns a structured error
- **WHEN** a client sends an unknown parameter, invalid enum/date/order, duplicate conflicting parameter, non-positive or excessive limit, negative offset, or overlong search text
- **THEN** the API returns HTTP 400 with a structured JSON error and changes no state

### Requirement: Task create, read, and edit endpoints
The API SHALL expose typed JSON operations to create a task (`POST /api/tasks`), read one task including archived tasks (`GET /api/tasks/{id}`), and edit mutable task fields (`PATCH /api/tasks/{id}`). Create SHALL return HTTP 201 with the stored task. Edit SHALL require the caller's expected revision and SHALL update only allowed mutable fields while rejecting unknown fields, archived tasks, and stale revisions. Missing task identifiers SHALL return HTTP 404.

#### Scenario: Create returns the stored task
- **WHEN** a client posts a valid task creation payload
- **THEN** the API stores the task transactionally and returns HTTP 201 with the full task, associations, revision, and timestamps

#### Scenario: Edit updates mutable fields with current revision
- **WHEN** a client edits title, description, priority, due date, or associations with the current revision
- **THEN** the API updates only those fields, increments the revision, refreshes the updated timestamp, and returns the task

#### Scenario: Unknown task is not found
- **WHEN** a client requests, edits, transitions, archives, or restores an identifier that does not exist
- **THEN** the API returns HTTP 404 with a structured not-found error

### Requirement: Explicit status transition endpoint
The API SHALL expose a typed status transition operation (`POST /api/tasks/{id}/transition`) accepting a target status and expected revision, validating that the task is active and that the target is one of the five supported statuses. Status changes MUST NOT be accepted through general edit payloads. A transition to the same status SHALL be rejected or returned as an explicit no-op without inventing a revision change; the chosen behavior SHALL be consistent for every status.

#### Scenario: Valid transition changes status
- **WHEN** a client posts a valid target status and the current revision for an active task
- **THEN** the API updates the status, increments the revision once, refreshes the updated timestamp, and returns the task

#### Scenario: General edit cannot change status
- **WHEN** a client includes a status field in the edit payload
- **THEN** the API rejects the unknown/immutable field with a validation error and does not change the status

#### Scenario: Transition rejects invalid or archived state
- **WHEN** a client targets an unsupported status, supplies a stale revision, or attempts to transition an archived task
- **THEN** the API returns the appropriate validation or conflict error and leaves the task unchanged

### Requirement: Archive and restore endpoints
The API SHALL expose typed archive (`POST /api/tasks/{id}/archive`) and restore (`POST /api/tasks/{id}/restore`) operations requiring the expected revision. Archiving an active task SHALL record the archived timestamp and make it immutable until restored; restoring an archived task SHALL clear the archived timestamp and return it to its prior status. Repeating archive on an archived task or restore on an active task SHALL return a state-conflict error rather than silently overwriting state.

#### Scenario: Archive and restore round trip
- **WHEN** a client archives an active task and later restores it, each with the current revision
- **THEN** the archive response reports an archived timestamp excluded from default lists, and the restore response clears that timestamp, preserves the prior status, and increments the revision

#### Scenario: Conflicting archive state is rejected
- **WHEN** a client archives an already archived task or restores a task that is not archived
- **THEN** the API returns a conflict error with the current task state and does not change stored data

### Requirement: Association validation and resolution in responses
Task create and edit SHALL validate supplied project, worktree, and OpenSpec references against the current cached snapshots before writing, returning a validation error when a reference cannot be verified. Task responses SHALL include stored association values plus per-association resolution state (`resolved`, `stale`, `missing`, or `context_unavailable`) derived from the latest snapshots so clients can distinguish a disappeared reference from unavailable context without task mutation.

#### Scenario: Valid references are stored and resolved
- **WHEN** a client creates or edits a task with references present in the current project and OpenSpec snapshots
- **THEN** the task stores canonical references and the response reports those associations resolved

#### Scenario: Unverifiable reference is rejected at write time
- **WHEN** a client supplies a project, worktree, or OpenSpec reference that is not verifiable in the current snapshot or is malformed
- **THEN** the API returns a validation error and does not store the association

#### Scenario: Later snapshot loss reports stale association
- **WHEN** a task with previously valid references is read after the project, worktree, or OpenSpec change disappears from the latest snapshot
- **THEN** the response preserves the stored references and marks the affected association as stale or missing without modifying the task

#### Scenario: Snapshot absence reports context unavailable
- **WHEN** a task is read while the relevant project or OpenSpec snapshot is unavailable or disconnected without a cached value
- **THEN** the response reports the association context as unavailable rather than stale or missing

### Requirement: Structured errors, limits, and truthful storage state
Task operations SHALL use a consistent structured JSON error body with a stable error code and human-readable message, distinguishing invalid input, not found, revision/state conflict, unsupported media type, oversized request, forbidden origin, disabled task feature, invalid origin configuration, and unavailable storage. Request bodies and field sizes SHALL be bounded; errors and logs MUST NOT expose database file paths, SQL text, task descriptions, credentials, or internal stack details.

#### Scenario: Conflict returns current state safely
- **WHEN** a mutation fails due to a stale revision or archive/restore state conflict
- **THEN** the API returns HTTP 409 with a structured conflict code, a safe message, and the current task state without leaking internal storage details

#### Scenario: Storage unavailable is explicit and isolated
- **WHEN** task storage is disabled, fails validation, or is temporarily locked/unavailable
- **THEN** task endpoints return an explicit unavailable/disabled structured error while health, version, collector status, and existing read-only domain endpoints continue their existing behavior

#### Scenario: Oversized or wrong-type request is rejected
- **WHEN** a task write exceeds the configured body bound, uses a non-JSON content type, or contains invalid JSON
- **THEN** the API rejects it without partial mutation and returns a structured error with the appropriate non-success HTTP status

### Requirement: Canonical-origin mutation protection
Unsafe task methods SHALL require exactly one `Origin` header equal to the explicitly configured trusted canonical origin; missing, `null`, empty, malformed, multiple, or mismatched origins MUST return HTTP 403 before body parsing or mutation. Mutation bodies SHALL require `application/json` (optional charset), other media types HTTP 415, and trust MUST NEVER derive from `Host`, `X-Forwarded-*`, `Forwarded`, or other headers. No permissive CORS headers or successful preflight SHALL be emitted.

#### Scenario: Missing, null, malformed, or mismatched origin is rejected
- **WHEN** a mutation request omits the Origin header or sends `null`, an empty value, a malformed origin, multiple origin values, or an origin other than the configured canonical origin
- **THEN** the API returns HTTP 403 and performs no task mutation or body-driven storage write

#### Scenario: Spoofed host and forwarding headers do not grant trust
- **WHEN** a request supplies `Host`, `X-Forwarded-Host`, `X-Forwarded-Proto`, or `Forwarded` values matching a trusted-looking host but its Origin is missing or mismatched
- **THEN** the API rejects the mutation with HTTP 403 and does not derive a trusted origin from those headers

#### Scenario: Same-origin JSON write succeeds without CORS
- **WHEN** a client sends a valid task mutation with Origin exactly equal to the configured canonical origin and `Content-Type: application/json`
- **THEN** the request is processed normally and the response contains no `Access-Control-*` headers

#### Scenario: Non-JSON mutation is rejected
- **WHEN** an origin-valid mutation uses form, text, multipart, missing, or other non-JSON content types
- **THEN** the API returns HTTP 415 and changes no task state

#### Scenario: Task endpoint exposes no execution capability
- **WHEN** any task endpoint is invoked
- **THEN** it only reads or writes task data and does not spawn processes, call Git/OpenSpec/Docker/collector operations, contact agents, or write files outside task storage

### Requirement: Read-only GET and method semantics
Task GET and HEAD endpoints SHALL be strictly read-only and MUST NOT create, edit, transition, archive, restore, or otherwise mutate tasks through query parameters, special identifiers, or side effects. All mutations SHALL occur only through non-GET endpoints behind the canonical-origin mutation guard, and unsupported methods SHALL fail without changing state.

#### Scenario: GET requests cannot change task state
- **WHEN** a client sends GET or HEAD requests to collection or detail task routes, including requests carrying mutation-looking query parameters or bodies
- **THEN** no task state or storage is changed and the response remains read-only or a validation error

#### Scenario: Mutations require explicit non-GET endpoints
- **WHEN** a client attempts to create, edit, transition, archive, or restore through GET or another unsupported method
- **THEN** the API rejects the request without mutation and only documented POST/PATCH mutation routes can change tasks

### Requirement: Single-operator trust and no implicit identity
The task API SHALL NOT introduce users, sessions, roles, task owners/authors, or multi-user authorization claims; the MVP is explicitly single-operator. Documentation SHALL state that Origin/Content-Type checks provide CSRF protection, not authentication, that any client allowed by the private network and able to send the configured origin can mutate tasks, and that production activation requires confirmation of a restrictive Tailnet access policy and localized trust assumptions.

#### Scenario: No implicit identity or multi-user controls are added
- **WHEN** task requests or responses are inspected
- **THEN** no user, session, token, role, owner, or per-user permission fields or login/identity endpoints are introduced

#### Scenario: Trust assumptions are documented
- **WHEN** an operator reads the task security documentation
- **THEN** it explicitly describes single-operator trust, CSRF-is-not-authentication, no multi-user authorization claims, restrictive Tailnet ACL confirmation, and localized trust assumptions before production activation

### Requirement: Task API compatibility and automated tests
Adding tasks SHALL NOT change existing API contracts, bind policy, static SPA fallback, unknown `/api` JSON 404 behavior, or collector refresh behavior. Automated API tests SHALL use temporary state directories, explicit fixture origins, and cached snapshots to cover lifecycle, validation, queries, conflicts, associations, disabled/fail-closed config, negative origin/content-type, Host/X-Forwarded spoofing, read-only GET/methods, no CORS, limits, corrupt storage, and compatibility.

#### Scenario: Existing endpoints remain unchanged
- **WHEN** task storage is disabled, unavailable, misconfigured, or serving mutations
- **THEN** existing health, version, collector, project, agent, OpenSpec, system, container, and AI usage responses retain their documented contracts and behavior

#### Scenario: API fixture matrix verifies task behavior and negative security cases
- **WHEN** the API task test suite runs
- **THEN** it exercises all required lifecycle, validation, query, conflict, disabled/fail-closed, negative origin/content-type, Host/X-Forwarded spoof, read-only GET, no-CORS, storage, association, and compatibility cases against temporary fixtures without touching production data or network services

# Spec Delta

## Purpose

Defines controlled owner-pulled worktree creation for approved jobs, preserving native preview and explicit owner confirmation while keeping the API, Dashboard, and dedicated executor boundaries execution-free.

## ADDED Requirements

### Requirement: Owner-mediated execution is independently disabled by default
Owner-mediated grant issuance and claim SHALL require explicit activation separate from authenticated Jobs enablement. Default, disabled, or invalid configuration SHALL fail closed without affecting existing Jobs/manual handoff, while attempt status, cancellation, outcome, and reconciliation SHALL remain available for prior claims.

#### Scenario: Upgrade does not enable owner execution
- **WHEN** a release is installed or upgraded without explicit owner-execution activation
- **THEN** grant and claim routes report a structured disabled error, existing Jobs and manual handoff retain their behavior, and no runner grant or attempt is created

#### Scenario: Disablement preserves recovery evidence
- **WHEN** an operator disables owner-mediated execution after a claim
- **THEN** new grants and claims stop while attempt-scoped status, cancellation, terminal outcome, late reconciliation, audit history, and job records remain available

### Requirement: Owner-initiated single-job runner and unchanged privilege boundary
The system SHALL provide a manually invoked runner that handles exactly one approved job per process as the existing non-root workspace owner. The API and Dashboard MUST NOT execute the runner, Git, shell commands, or browser-to-host actions, and no privileged runner service or account SHALL exist.

#### Scenario: Owner starts one bounded execution
- **WHEN** the owner invokes the runner for one approved job
- **THEN** it verifies non-root owner identity, pulls only that job, and exits after a terminal outcome or recovery result without remaining resident

#### Scenario: Privileged or automatic execution is refused
- **WHEN** invocation uses root, sudo, a privilege transition, a service manager, or an API/browser trigger
- **THEN** no worktree mutation occurs and no account, group, ACL, socket, wildcard Git trust, or privileged service is created

### Requirement: Versioned bounded structured execution export
A successful claim SHALL return a versioned, size-bounded, strict export containing the job and approval bindings, candidate native-plan fields, typed instructions, and lease expiry. Unknown fields, unsupported versions, excess sizes, inconsistent bindings, and free-form execution fields MUST be rejected.

#### Scenario: Export contains only allowlisted data
- **WHEN** a valid owner grant claims an approved job
- **THEN** the export contains canonical identifiers, revisions, digests, expiry, project/root/branch/commit candidates, typed instructions, and no argv, shell, environment, credential, socket, fetch, force, cleanup, or launch field

#### Scenario: Malformed or inconsistent export fails closed
- **WHEN** an export has an unknown field, unsupported schema, oversized body, invalid canonical value, or mismatched job/revision/digest/approval/lease binding
- **THEN** the runner rejects it before preview or mutation and records a sanitized failure without executing its contents

### Requirement: Exported instructions are untrusted data
Typed job instructions SHALL be treated only as opaque data associated with the job. They MUST NOT be evaluated, interpolated into commands or paths, exported to the process environment, used as confirmation, or passed to the workspace operator or an agent in this phase.

#### Scenario: Instruction text cannot alter execution
- **WHEN** stored instruction text resembles shell syntax, Git options, paths, environment assignments, credentials, or agent prompts
- **THEN** the runner neither executes nor forwards it to the operator and the native plan remains derived only from allowlisted candidate fields

### Requirement: Native preview is authoritative and exactly compared
Before confirmation, the runner SHALL perform a fresh read-only native workspace-operator preview and compare every canonical plan field with the export. The native fingerprint SHALL remain distinct from the web job digest, and any mismatch or unsupported existing-worktree binding MUST reject execution.

#### Scenario: Live plan matches the approved candidates
- **WHEN** preview succeeds for an approved job without an existing-worktree binding
- **THEN** the runner displays the canonical project, root, destination, base branch/commit, new branch, protected branches, web digest, and native fingerprint for owner review

#### Scenario: Preview diverges or job targets an existing worktree
- **WHEN** any native plan field differs, preview reports a blocker, or the job has an existing-worktree binding
- **THEN** the runner returns a structured rejection without mutation and requires revised review and approval rather than silently selecting another repository or worktree

### Requirement: Fresh interactive owner confirmation is mandatory
Creation SHALL require a TTY-based explicit confirmation of the exact job and native fingerprint after plan review, followed immediately by expiry, cancellation, and native precondition revalidation. Noninteractive confirmation, stored confirmation, and implicit confirm-on-claim MUST NOT exist.

#### Scenario: Owner explicitly confirms the reviewed plan
- **WHEN** the owner enters the required confirmation matching the displayed job and full native fingerprint before lease expiry
- **THEN** the runner rechecks cancellation and expiry and invokes confirmed creation with that exact fingerprint

#### Scenario: Missing, late, or automated confirmation rejects creation
- **WHEN** confirmation is absent, incorrect, expired, cancelled, supplied through a non-TTY source, or requested through a yes/auto-confirm option
- **THEN** no Git mutation occurs and the attempt records cancellation or rejection without retry

### Requirement: Reviewed fixed creation and postconditions are reused
Owner-mediated creation SHALL reuse the reviewed workspace-operator behavior: canonical validation, immediate revalidation, fixed non-force `git worktree add --no-track -b` arguments, sanitized environment, bounded execution, and postcondition verification. The runner SHALL add no generic Git or command interface.

#### Scenario: Confirmed creation succeeds
- **WHEN** native revalidation passes and fixed creation completes
- **THEN** success is reported only after owner/path/branch/HEAD/base-ref/primary-worktree postconditions pass at the pinned commit

#### Scenario: Forbidden operations remain unavailable
- **WHEN** runner commands and execution behavior are inspected
- **THEN** no shell, fetch, force, branch deletion, worktree removal, cleanup, merge, commit, push, Workmux/tmux/container/Pi launch, wildcard `safe.directory`, ACL, chown, or global Git configuration operation exists

### Requirement: Atomic execution lease and concurrency control
Claim SHALL atomically consume the approval and grant, create one attempt, and transition the job to `handed_off`. At most one active attempt SHALL exist per job and per canonical project; conflicting, replayed, or stale claims MUST NOT create an attempt or mutate Git.

#### Scenario: Competing claims have one winner
- **WHEN** two runners claim the same job or two jobs target the same canonical project concurrently
- **THEN** one transaction wins, the other receives a conflict without mutation, and no second active lease is created

#### Scenario: Claim retry is safely idempotent
- **WHEN** the original runner repeats an identical claim with the same idempotency key after a lost response
- **THEN** the original export and attempt are returned without a second transition, while a different key, digest, grant, or session is rejected

### Requirement: Structured execution outcomes have truthful provenance
Attempts SHALL end in `succeeded`, `rejected`, `failed`, `partial_failure`, `cancelled`, or `outcome_unknown`, with bounded phase, timestamps, native plan/fingerprint evidence, mutation-attempted state, and sanitized recovery codes. API records SHALL identify outcomes as owner-runner reported, not independently API-verified Git results.

#### Scenario: Native operator result is recorded faithfully
- **WHEN** the runner submits a bound terminal result
- **THEN** the API stores the native outcome and evidence without raw CLI output or instructions and does not relabel `handed_off` as execution success

#### Scenario: Outcome binding is invalid
- **WHEN** a result names another job, attempt, approval, plan, fingerprint, revision, or grant
- **THEN** it is rejected without replacing prior evidence and a sanitized denial is audited

### Requirement: Cooperative cancellation never implies rollback
Cancellation before claim SHALL invalidate unclaimed grants. After claim, cancellation SHALL be a cooperative request checked before preview and again before mutation; once mutation starts, cancellation MUST NOT be reported as proof that no artifacts exist or that cleanup occurred.

#### Scenario: Cancellation arrives before native mutation
- **WHEN** the owner or Dashboard requests cancellation before preview or confirmation
- **THEN** the runner aborts before creation, records `cancelled`, and performs no cleanup or retry

#### Scenario: Cancellation races native mutation
- **WHEN** cancellation or interruption arrives after fixed Git creation starts
- **THEN** the runner waits for the bounded native outcome, records the actual result and cancellation race, and never claims automatic rollback or artifact absence

### Requirement: Conservative interruption and unknown-outcome recovery
A lost response, expired lease, interrupted runner, or unavailable API after claim SHALL produce `outcome_unknown` until bound evidence arrives. The system SHALL retain owner-only local receipts and allow authenticated late reconciliation without retrying creation or deleting possible artifacts.

#### Scenario: Runner cannot upload its result
- **WHEN** native execution finishes but outcome upload fails or the result grace expires
- **THEN** the runner preserves a sanitized owner-only receipt, the Dashboard shows unknown/unconfirmed outcome, and manual inspection is required

#### Scenario: Late receipt is reconciled
- **WHEN** an authenticated operator supplies the matching late outcome and receipt digest for the same attempt
- **THEN** the API appends reconciled evidence idempotently without creating another lease, repeating Git, or concealing lateness

### Requirement: Runner network and credential isolation
The runner SHALL contact only the explicitly selected canonical HTTPS Jobs origin and exact claim/attempt-status/outcome routes with verified TLS, redirects and environment proxies disabled, bounded bodies/timeouts, and no cookies. Grants SHALL be entered without argv or persistent plaintext storage and never appear in receipts, logs, audit events, or exports.

#### Scenario: Transport or credential handling is unsafe
- **WHEN** the origin is non-HTTPS or mismatched, a redirect/proxy is requested, a response exceeds bounds, or a grant would be supplied in argv, environment, URL, or a group/world-readable file
- **THEN** the runner refuses before native mutation and emits no secret or job instruction content

#### Scenario: Browser session ends during an attempt
- **WHEN** logout, session rotation, or credential rotation occurs before claim
- **THEN** unclaimed grants are refused; after claim, the grant is reduced to attempt-scoped status reads and outcome evidence submission and cannot claim again or authorize other job actions

### Requirement: Execution evidence is sanitized and owner-only
Execution receipts and API attempt evidence SHALL contain only allowlisted identifiers, digests, canonical plan fields, timestamps, outcome/phase codes, and bounded recovery guidance. Instructions, grants, sessions, credentials, raw command output, repository contents, and private Pi data MUST be excluded.

#### Scenario: Local receipt is written safely
- **WHEN** the runner records an execution or recovery receipt
- **THEN** it uses an existing canonical owner-only `0700` receipt directory outside repositories and `/srv/pi`, atomic regular-file creation with `0600`, no symlinks, and a deterministic attempt-bound name

### Requirement: Future Pi launch seam is receipt-based and inert
A successful receipt SHALL expose sufficient structured worktree identity for a later separately approved launcher to use the established same-path DevContainer workflow. This phase SHALL NOT invoke, schedule, or emit an automatic launch event for Workmux, tmux, Docker, dependency setup, Pi, or agents.

#### Scenario: Future launcher can identify the created workspace
- **WHEN** a receipt records successful native postconditions
- **THEN** it includes the job/attempt identity, canonical worktree path, branch, pinned commit, native fingerprint, and untrusted-job reference needed by a future explicit owner launcher

#### Scenario: Established workflow remains the only future path
- **WHEN** the extension seam is reviewed
- **THEN** it names `scripts/container-pi` and `scripts/pi-workspace.sh` inside the existing persistent `dev-moto-dev-center` at the identical absolute path and introduces no per-worktree container, Docker socket, host tmux socket, or direct API launch

### Requirement: Owner-mediated execution safety and compatibility tests
Automated tests SHALL cover export validation, grant/replay/concurrency controls, native preview/confirmation, outcome provenance, cancellation races, interruption/unknown recovery, receipt permissions, schema preservation, UI truthfulness, and forbidden-operation source audits using isolated fixtures.

#### Scenario: End-to-end fixture covers the owner lifecycle
- **WHEN** the isolated owner-runner acceptance suite runs
- **THEN** it exercises approval, grant, claim, native preview, explicit confirmation, creation/postconditions, outcome upload, refreshed discovery, and audit/receipt verification without real production repositories or services

#### Scenario: Negative matrix fails closed without mutation
- **WHEN** tests exercise stale/replayed grants, competing claims, malicious instruction text, plan mismatch, non-TTY confirmation, cancellation, timeout, partial failure, upload loss, late reconciliation, and unsafe identity/paths
- **THEN** each case preserves the required no-mutation or manual-recovery behavior and existing Jobs, Tasks, AI Usage, workspace-operator, and read-only API tests remain green

# Design

## Context

See `proposal.md` for motivation and `openspec/changes/archive/2026-12-27-add-dedicated-workspace-executor-feasibility/design.md` plus `docs/workspace-executor-feasibility-evaluation.md` for the accepted **Model 3** architecture (existing manual non-root owner CLI `moto-workspace-operator` + controlled job handoff). The evaluator explicitly states that the preview SHA-256 fingerprint is an integrity binding only, and that Tailnet trust, canonical `Origin`, and JSON `Content-Type` checks are **CSRF/network controls, not authentication**.

Observed current implementation boundaries that constrain this design:

- **Axum API** (`crates/api/src/lib.rs`): loopback-only production binding (`MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true`), static SPA fallback, unknown `/api` JSON 404, library router construction for in-process tests. No `/api/workspace-operations/*` routes, no executor client, no authentication, no CORS.
- **Task API** (`crates/api/src/tasks/mod.rs`, `crates/core/src/tasks.rs`): disabled-by-default task feature with `MOTO_TASKS_ENABLED`, `MOTO_TASKS_STATE_DIR` (`0700` directory, `0600` `tasks.sqlite3`), `MOTO_TASKS_TRUSTED_ORIGIN`, exact-canonical-Origin + `application/json` mutation guard, `normalize_origin`/`origin_header_matches`, bounded body `64 KiB`, revision-optimistic SQLite store (`crates/api/src/tasks/store.rs`) with versioned migrations, WAL, `synchronous=FULL`, and sanitized errors. This is the proven pattern to mirror for job state, with authentication layered on top.
- **SvelteKit SPA** (`web/src/lib/tasks.svelte.ts`, `web/src/routes/+layout.svelte`): Svelte 5 runes, strict TypeScript, same-origin `fetch` with `PUBLIC_API_BASE_URL` default empty, `cache: 'no-store'`, structured API error parsing, shadcn-svelte/Tailwind tokens, truthful disabled/degraded states, no demo/connected claims.
- **Tailscale Serve deployment** (`deploy/systemd/moto-dev-center-api.service`, `deploy/systemd/api.env.example`, `deploy/tailscale/acl-example.hujson`, `docs/production-deployment.md`): loopback-only API on `127.0.0.1:3000`, tailnet-only HTTPS via Serve, Funnel/public listeners prohibited, `UMask=0077`, `ProtectSystem=strict`, `ProtectHome=yes`, `NoNewPrivileges=yes`, no capabilities, no Docker/tmux/SSH agent access. Task activation requires explicit operator confirmation of restrictive Tailnet policy and documented single-operator trust limitations.
- **Manual operator CLI** (`crates/workspace-ops`, `crates/core/src/operations.rs`): `OperatorPlan` with canonical `project_path`, `worktree_root`, `worktree_path`, `base_branch`, `base_commit`, `new_branch`, sorted `protected_branches`; deterministic `operator_plan_fingerprint(&plan)`; `validate_canonical_path`, `validate_branch_name`, `validate_commit_id`, `validate_fingerprint`, `branch_directory_name`, `bounded_message`, and `OperationOutcome` (`succeeded`/`rejected`/`failed`/`partial_failure`). Creation requires `--confirm` + exact `--expected-fingerprint` + immediate revalidation and fixed non-force Git argv.
- **Discovery snapshots** (`crates/core/src/collector.rs`): `DiscoveredProject` provides canonical `path`, `branch`, full `head_commit`, and `worktrees` with path/branch/head; `ProjectDiscoverySnapshot` carries `collected_at_unix_ms`, `environment`, and `truncated`. This is sufficient to derive a deterministic *candidate* `OperatorPlan` at intake without invoking Git.

## Goals / Non-Goals

**Goals:**

- Recommend one implementable authentication architecture for a **single operator**, with explicit rejection of alternatives and precise trust boundaries.
- Specify an end-to-end, implementation-ready contract from login through bounded intake, review, explicit approval, and read-only Model 3 manual handoff.
- Preserve all existing production isolation, manual operator CLI privileges, read-only API/UI workspace-operation boundaries, and disabled-by-default activation.
- Provide concrete acceptance criteria and negative security rejection tests for backend, frontend, and configuration.

**Non-Goals:**

- No implementation, deployment, native host operations, commit, or archive in this change.
- No shell execution, automatic `moto-workspace-operator` invocation, automatic worktree creation, automatic Pi/agent/Workmux/tmux/container launch, Docker access, cleanup execution, or public API exposure.
- No new service/account/group, ACL/chown/wildcard `safe.directory`, executor socket, or `/api/workspace-operations/*` route.
- No multi-user platform, user registration, roles beyond the single operator principal, self-service invite flows, or claimed two-person separation of duties.

## Decisions

### D1. Authentication architecture evaluation and recommendation

| Option | What it would require | Trust boundary and failure modes | MVP decision |
| --- | --- | --- | --- |
| **A. Application-managed single-operator authentication** | Argon2id PHC passphrase hash configured by the operator, server-side opaque sessions in the API-owned SQLite job database, `HttpOnly`/`Secure`/`SameSite=Strict`/`__Host-` cookie, session-bound CSRF token, bounded login throttling | Authentication is enforced by the API for every job route regardless of transport. Does not depend on Tailnet connectivity, forwarded headers, or external IdP availability. Single operator means one credential, one principal, no user directory. | **RECOMMENDED** |
| **B. Trusted identity-provider integration (OIDC/OAuth2/SSO)** | External IdP registration, redirect callbacks, client secret, JWKS/signature/audience/issuer/expiry validation, clock-skew handling, subject mapping, IdP outage/rotation recovery | Strong identity for multi-user orgs, but introduces external availability dependency, new secret/callback surface, and multi-user authorization questions the single-operator MVP does not need. | **REJECTED for MVP**; keep an internal `AuthenticatedPrincipal { subject: "operator" }` seam so a future IdP can map to the same authorization capabilities without redesigning job logic |
| **C. Tailscale identity integration** | Trust `Tailscale-User-Login` via Serve, or call `tailscale whois` / local tailscaled API and pin one tailnet login, plus enforce Serve/Funnel/direct-loopback confinement | Tailnet ACL/Serve is a **network-access boundary**; forwarded identity headers are unauthenticated unless cryptographically verified against a trusted source, and even verified WhoIs depends on tailscaled availability, control-plane state, and absence of direct loopback or local-root bypass. Granting the API tailscaled socket access would expand privileges. | **REJECTED as authenticator**; Tailnet policy remains a required defense-in-depth network control, and forwarded identity headers are ignored (never used to authenticate or elevate) |

**Recommendation:** Option A as the sole MVP authentication boundary, with Tailnet ACL + Serve + loopback-only binding as the network boundary, and canonical Origin/CSRF as layered browser protections. The UI and documentation MUST state that login is required even over Tailscale Serve and even on direct loopback, and that application authentication does not protect against a local root/owner process on the host (an inherent limitation documented, not solved by adding Tailscale WhoIs privileges).

### D2. Direct-access protections and credential isolation

- Activation is fail-closed: `MOTO_JOBS_ENABLED=true` requires a single canonical HTTPS `MOTO_JOBS_TRUSTED_ORIGIN`, a valid Argon2id PHC hash, a canonical `MOTO_JOBS_WORKTREE_ROOT`, bounded TTLs, and a validated owner-only state directory. Disabled/misconfigured startup never opens job storage or accepts login; existing health, collector, project, task, and other read-only endpoints remain unchanged.
- Every `/api/jobs*` and `/api/auth/session` mutation enforces session + canonical Origin + session-bound CSRF token + `application/json` **including on direct loopback requests**. No special-case bypass for `127.0.0.1`, `::1`, `Host`, `X-Forwarded-Host`, `X-Forwarded-Proto`, `X-Forwarded-User`, `X-Forwarded-For`, `Forwarded`, or `Tailscale-User-Login`.
- Cookie uses `__Host-` prefix (`Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`, no `Domain`), so it cannot be set from a subdomain or non-HTTPS origin and is unavailable to JS or cross-site requests. Production `MOTO_JOBS_TRUSTED_ORIGIN` must be `https://<tailnet-host>.<tailnet>.ts.net`; development HTTP single-origin fixture overrides are test-only and never activate in production deployment templates.
- No `Access-Control-*` response headers, no CORS preflight success, GET/HEAD strictly read-only.
- API process keeps existing systemd sandbox (`ProtectHome=yes`, `ProtectSystem=strict`, `NoNewPrivileges=yes`, `UMask=0077`, no capabilities, no Docker/tmux/SSH agent access). Passphrase hash provisioning, rotation, revocation, and Argon2id resource bounds are specified in D3a. The API never reads `/srv/pi`, `~/.ssh`, private keys, Pi transcripts, task descriptions, or repository source; no new grants or group memberships.

### D3. Session lifecycle and CSRF layering

- **Login** `POST /api/auth/session/login` with `{ "credential": "<bounded>" }`: requires canonical Origin, `application/json`, body ≤ 8 KiB, constant-time Argon2id verification, bounded failed attempts (default 5 in 300 s → temporary lockout). On success: generate 32 random bytes (`base64url`), store only `sha256_hex(token)` in `sessions`, generate 32-byte CSRF token (store its SHA-256 in the session row, return raw token in JSON), rotate/invalidate any prior session for the single operator, set `__Host-moto_job_session` cookie with idle and absolute expiry. Never log or echo the credential, hash, token, or CSRF value.
- **Status** `GET /api/auth/session`: returns `{ authenticated: bool, expires_at_unix_ms, csrf_token?, feature_state }` with no identity claims; unauthenticated returns `authenticated: false` and HTTP 200 (not a fake connected state), while disabled/unavailable configuration returns structured `503`.
- **Logout** `POST /api/auth/session/logout`: requires session, Origin, CSRF token, JSON; deletes session row and clears cookie immediately.
- **Sweeps/expiry**: on every authenticated request, check `now < expires_at_unix_ms` and `now - last_seen_unix_ms <= idle_ttl`; refresh idle window on successful authenticated read, persist bounded last-seen updates; absolute expiry never extends. Expired sessions are deleted or marked revoked and rejected with `401 auth_unauthenticated`.
- **CSRF**: canonical Origin guard (reusing `normalize_origin`/`origin_header_matches` semantics from `crates/core/src/tasks.rs`) plus constant-time comparison of `X-Moto-CSRF-Token` against the session's stored CSRF hash. Origin/Content-Type/CSRF are **not** authentication; they only prevent cross-origin misuse of an already authenticated browser session.
- **Credential binding**: each session stores `credential_hash_digest` = `sha256_hex` of the configured PHC string, so credential rotation can revoke sessions issued under the previous hash.

### D3a. Passphrase provisioning, rotation, revocation, and Argon2id resource bounds

- **Provisioning (explicit manual operator action):** generate a high-entropy passphrase (>= 80 bits) and pre-hash it outside the API with Argon2id PHC (`argon2id$v=19$m=65536,t=3,p=1$<salt>$<hash>`; memory 32..262144 KiB, iterations 1..10, parallelism 1..4, salt >= 16 bytes, hash >= 32 bytes). Store only the PHC string in a root-owned `0640` `api.env` or API-user-owned `0600` secret file; never commit it or pass plaintext via environment. At startup the API rejects missing, plaintext, non-Argon2id, malformed, or over-budget PHC parameters fail-closed (`503`) without opening job storage.
- **Rotation and revocation:** operator generates a new PHC hash, updates the root-owned secret file, and restarts the API; startup deletes/invalidates all sessions whose `credential_hash_digest` differs from the active hash, revoking every prior session. Logout revokes a single session, and new login rotates/invalidates prior sessions for the single operator. Emergency revocation is a documented operator action (stop API, delete rows in the API-owned `sessions` table, restart), never a shell feature of the web app. Destroy old hash material after rotation.
- **Bounded Argon2id resource usage:** verification runs behind a bounded concurrency semaphore (default 2, max 4) with bounded wait/verification timeout (default 2 s), bounded per-verification memory enforced by validated PHC `m` (default 65536 KiB, max 262144 KiB), bounded login body `<= 8 KiB`, and bounded failed-attempt lockout. When saturated or timed out, return a uniform structured `429 auth_busy` without creating a session or logging the credential. Constant-time password verification prevents timing disclosure within the configured bounds.

### D4. Authorization model and explicit approval step-up

- Single fixed principal `"operator"`; fixed capability set `job:create`, `job:review`, `job:approve`, `job:handoff:prepare`. No user table, roles table, owners/assignees, or per-user permissions.
- Every authorization decision requires a valid session and the capability for the action. Login grants `job:create`, `job:review`, `job:approve`, and `job:handoff:prepare` as a single fixed operator principal, but `job:approve` is gated by explicit **step-up reauthorization** (`POST /api/jobs/{id}/step-up` verifies the bounded `step_up_credential` via Argon2id and discards it immediately, issuing a 60-second single-use `step_up_nonce` bound to session hash, job id, revision, and digest). Step-up is deliberate reauthorization of the same human, **not independent two-person approval**.
- Honest limitation: with one operator, create and approve are performed by the same human, so approval is a deliberate **explicit second action with fresh credential confirmation and digest binding**, not a two-person control. This is documented rather than misrepresented.

### D5. Job types, project selection, and bounded instructions

- `job_type` enum: `fix_bug`, `refactor` only; unknown values return `400 job_validation_error`.
- Allowlisted, type-specific instruction schemas (`#[serde(deny_unknown_fields)]`):
  - `fix_bug`: `summary` (required, 1..500 chars), `observed_behavior` (required, 1..2000), `expected_behavior` (required, 1..2000), `failing_check` (optional, ≤256).
  - `refactor`: `summary` (required, 1..500), `scope` (required, 1..2000), `invariant_to_preserve` (required, 1..2000), `rationale` (optional, ≤1000).
  - Global bounds: ≤ 8 KiB total JSON body, no control characters except `\n`/`\t` in multi-line fields, no shell metacharacter command lines (`;`, `&&`, `|`, backticks, `$(`), no absolute filesystem paths, no `argv`/`env`/`command`/`prompt` keys, no URL/userinfo or credential-like prefixes.
- Project selection: `project_path` must exactly match a canonical `DiscoveredProject.path` in the current fresh, non-truncated `ProjectCache` snapshot; optional `worktree_path` must exactly match a linked worktree of that project. Detached HEAD or missing `head_commit` is rejected. `MOTO_JOBS_WORKTREE_ROOT` is an operator-configured canonical absolute root used only for deterministic preview-plan derivation; the API does not create or write to it.
- **Digest separation:** the API computes only a server-side **web job digest** (`request_digest`) over allowlisted web job intake fields and cached discovery metadata; it is an approval/replay binding, not a `moto-workspace-operator` plan fingerprint. The API MUST NOT execute Git, shell commands, or read repository files to obtain native preview evidence. Advisory candidate preview parameters may be derived solely from cached discovery snapshots and labeled non-authoritative; the **native workspace-operator fingerprint** is produced only by the operator running `moto-workspace-operator preview` as the non-root owner with live Git inspection and is authoritative for `--confirm --expected-fingerprint`. Divergence between advisory parameters and live preview requires operator re-review, never API-side Git access.

### D6. Explicit job lifecycle and allowed state transitions

| From | Allowed targets | Guard |
| --- | --- | --- |
| `draft` | `reviewed`, `cancelled`, `expired` | `job:review` for `reviewed`; intake TTL for `expired` |
| `reviewed` | `approved`, `rejected`, `cancelled`, `expired` | `job:approve` + step-up + approval binding for `approved`; `job:review` for `rejected`/`cancelled` |
| `approved` | `handed_off`, `cancelled`, `expired` | `job:handoff:prepare` + unconsumed valid approval token for `handed_off` outcome; approval TTL for `expired` |
| `handed_off`, `rejected`, `cancelled`, `expired` | none (terminal) | reject all transitions with `409 job_state_conflict` |

- `draft` → `approved` and `reviewed` → `handed_off` are impossible by construction; general edit of canonical job fields after creation is forbidden (immutable request parameters per Model 3). Every successful transition requires `expected_revision`, increments `revision` once, and appends one audit event.
- Expiry may be recorded lazily on read/action against stored TTL timestamps (no background mutation of job rows needed for MVP, but `expired` is enforced before any approval/handoff).

### D7. Approval binding, expiry, and stale-request rejection

- Canonical **web job digest** (`request_digest`) = `sha256_hex` of canonical JSON (fixed key order) over immutable intake fields `{ schema_version, job_id, job_type, project_path, worktree_path, base_branch, base_commit, instructions }`, computed **only server-side** from stored canonical fields and cached discovery metadata. Revision is bound separately in `job_approvals.job_revision` and `job_nonces.job_revision`, so the digest stays stable across immutable transitions. It contains **no** native workspace-operator fingerprint and is distinct from `OperatorPlan.fingerprint`; native preview evidence is never obtained by the API (see D5).
- On `POST /api/jobs/{id}/approve`: require `reviewed`, valid session, canonical Origin, CSRF, unconsumed unexpired `step_up_nonce` (from `/step-up`), `expected_revision`, `expected_digest`, and `Idempotency-Key`. Revalidate discovery snapshot freshness and that `project.branch`/`head_commit` still match the pinned `base_branch`/`base_commit`; recompute digest and compare with `expected_digest`. Inside one `IMMEDIATE` transaction, consume the nonce once, store `approval_id`, `request_digest`, `session_hash`, `step_up_nonce_hash`, `approval_expires_at_unix_ms` (default 600 s, max 1800 s), and hash of a single-use `approval_token`; transition to `approved`, append the audit event, record idempotency, and return the raw `approval_token` once.
- On handoff **read** and handoff **outcome write**: revalidate active session, digest, job revision, pinned base commit/project still present and fresh, and approval not expired or consumed (read only; token is consumed solely by the authorized outcome write in D10). Any failure → `409 job_stale` / `409 approval_stale` / `401` with no state transition on reads. Re-review and fresh step-up approval are required after divergence.

### D8. Replay prevention and idempotency

- All job state/approval mutations require bounded `Idempotency-Key` (16..128 ASCII characters from an allowed set) and `expected_revision`. `job_idempotency` stores `(key_hash, job_id, action, request_digest, response_status, response_digest, created_at_unix_ms)` atomically with the state change in one SQLite `IMMEDIATE` transaction.
- Same key + same digest → return stored response verbatim without a new transition, revision bump, or audit event. Same key + different digest → `409 idempotency_key_conflict`. Stale `expected_revision` → `409 job_revision_conflict` with current revision (safe scalar only).
- `step_up_nonce` and `approval_token` are single-use; their hashes are marked consumed in the same transaction that transitions state. Replayed tokens/nonces → `409 replay_rejected` and a sanitized denial event.

### D9. Persistent job records and sanitized audit events

- Dedicated `jobs.sqlite3` in `MOTO_JOBS_STATE_DIR` (`0700` owner API user, files `0600`, no symlinks, validated like `TaskStore`), separate from `tasks.sqlite3` and AI usage DB. `PRAGMA user_version` versioned transactional migrations, WAL, `synchronous=FULL`, bounded busy timeout, `IMMEDIATE` transactions for mutations, newer-schema fail-closed.
- Tables: `sessions`, `login_attempts`, `jobs`, `job_approvals`, `job_idempotency`, `job_audit_events`. No hard delete or background purge in MVP; operator manual backup/restore follows documented task-DB practice.
- `job_audit_events` is append-only with `seq`, `created_at_unix_ms`, `event_type`, `job_id`, `session_id` (opaque), `approval_id`, `request_digest`, `outcome_code`, `reason_code`, `prev_event_hash`, `event_hash` = `sha256_hex(prev_event_hash || canonical_event_fields)`. The chain is **tamper-evident within its stated trust boundary** (the API-owned `0700`/`0600` storage): it detects post-hoc modification of individual stored rows, but is **not tamper-proof** against a compromised API process, root/owner with database write access, or whole-database deletion/replacement; no external anchoring or signing is claimed in the MVP. Errors and logs emit only stable codes and bounded sanitized messages (`bounded_message`), never raw instructions, task contents, credentials, cookies, tokens, headers, client IPs, Tailscale identities, paths, or CLI output.

### D10. Safe manual handoff to `moto-workspace-operator` (Model 3)

- **Handoff reads are side-effect free:** `GET /api/jobs/{id}/handoff` (and the corresponding Dashboard view) is repeatable while the job is `approved` and unexpired, consumes no approval token, appends no state-transition event, and NEVER changes status to `handed_off`. It returns only reviewed web job parameters, advisory non-authoritative candidate preview arguments derived from cached discovery metadata, the web job `request_digest`, `approval_id`, `expires_at_unix_ms`, and exact manual command text: run `/opt/moto-dev-center/current/bin/moto-workspace-operator preview ...` as the non-root owner, verify the live plan against approved parameters, then run `create --confirm --expected-fingerprint <native-fingerprint>` plus manual recovery guidance. No native fingerprint is stored, generated, or claimed by the API.
- The API has **no** execution endpoint, subprocess spawn, executor client, shell, fetch, force, Git invocation, repository read, or `/api/workspace-operations/*` path; handoff is data rendered in the Dashboard for the operator to run manually in the owner container/session.
- **Explicit write for `handed_off`:** only `POST /api/jobs/{id}/handoff-outcome`, with an authenticated session, `job:handoff:prepare`, canonical Origin/CSRF, `expected_revision`, `Idempotency-Key`, unconsumed approval token, and an operator-supplied sanitized `OperationOutcome` (`succeeded`, `rejected`, `failed`, `partial_failure`), consumes the approval, appends an audit event, and transitions `approved` → `handed_off`. `handed_off` means only that the operator **voluntarily recorded a handoff outcome**; it MUST NOT be interpreted as verified execution success or as API-observed CLI evidence. An optional operator-supplied native fingerprint hex may be recorded solely for advisory audit correlation, never as authorization or proof of execution. `failed`/`partial_failure` stores only bounded manual recovery guidance and never triggers retry, cleanup, or branch/worktree deletion.

### D11. Dashboard UI requirements

- New `/jobs` route with sidebar entry; no authentication/identity controls added to Projects/Worktrees or other read-only workspace-operation pages.
- Unauthenticated state: clean login form (passphrase) showing that authentication is required even via Tailnet; never show cached job data or a connected-backend badge when `401` or `503`. Disabled/unavailable state shows explicit structured API status.
- Intake view: `fix_bug`/`refactor` type selector, project `<select>` populated only from `/api/projects` discovered projects (canonical paths, freshness/truncation/degraded banner), bounded structured fields with character counters, explicit submit (no auto-approval).
- Review view: canonical status/revision, full bounded instructions, advisory candidate preview arguments (labeled non-authoritative), web job digest, approval/rejection expiry timestamps, explicit "Mark reviewed" action.
- Approval dialog: native accessible dialog requiring explicit Approve/Reject and fresh passphrase re-entry (step-up), displaying the exact canonical `request_digest` (short with expandable full value), pinned project/base commit/new branch, and expiry countdown; no confirm-on-submit.
- Handoff view: side-effect-free immutable parameters, advisory preview arguments, web job digest, copyable operator `preview` + `--confirm --expected-fingerprint <native-fingerprint>` commands with explicit release binary path and non-root owner requirement, explicit non-automatic notice, and optional sanitized outcome recording clearly labeled as operator-reported (no Run/Execute/Create Worktree/Launch Agent/cleanup controls).
- Session indicator with explicit Logout, expiry warning, re-login on `401`, same-origin `fetch` with credentials and `X-Moto-CSRF-Token`, no cross-origin secrets, existing Svelte 5 runes/Tailwind/shadcn-svelte tokens, keyboard/screen-reader accessibility, textual status labels (not color-only), scrollable code blocks, light/dark responsive layout.

### D12. Proposed API and configuration surface

- Routes: `GET /api/auth/session`, `POST /api/auth/session/login`, `POST /api/auth/session/logout`, `GET /api/jobs`, `POST /api/jobs`, `GET /api/jobs/{id}`, `POST /api/jobs/{id}/review`, `POST /api/jobs/{id}/reject`, `POST /api/jobs/{id}/cancel`, `POST /api/jobs/{id}/step-up` (fresh step-up reauthorization → single-use nonce), `POST /api/jobs/{id}/approve` (nonce-bound approval), `GET /api/jobs/{id}/handoff` (side-effect-free read), `POST /api/jobs/{id}/handoff-outcome` (explicit authorized write). All job mutations require `Idempotency-Key`; all mounted in `crates/api` library router via a `jobs::router(JobsService)` group; existing routes and `/api` JSON 404 unchanged.
- New env keys (disabled by default): `MOTO_JOBS_ENABLED`, `MOTO_JOBS_STATE_DIR`, `MOTO_JOBS_TRUSTED_ORIGIN`, `MOTO_JOBS_PASSPHRASE_HASH`, `MOTO_JOBS_WORKTREE_ROOT`, `MOTO_JOBS_IDLE_TTL_SECS`, `MOTO_JOBS_ABS_TTL_SECS`, `MOTO_JOBS_APPROVAL_TTL_SECS`, `MOTO_JOBS_INTAKE_TTL_SECS`, `MOTO_JOBS_MAX_FAILED_LOGINS`, `MOTO_JOBS_LOCKOUT_SECS`, `MOTO_JOBS_ARGON2_MAX_CONCURRENCY`, `MOTO_JOBS_ARGON2_MAX_MEMORY_KIB`, `MOTO_JOBS_ARGON2_TIMEOUT_MS`.
- Manual deployment activation (future separately approved implementation) mirrors `--enable-tasks` transactional configure/disable with an explicit operator confirmation flag, canonical HTTPS origin, owner-only `0700` state dir, `0600` hash/DB files, and loopback/Serve/Funnel verification. Repository automation never activates it.

### D13. Implementation-ready acceptance criteria and security rejection matrix

Acceptance criteria (all must pass in isolated fixtures, without native host mutation):

1. Full happy path: disabled → explicit activation → login → bounded intake → review → step-up approval → repeatable side-effect-free handoff read → explicit authorized sanitized outcome write, with revision increments, persisted records across restart, and tamper-evident chained audit events.
2. All allowed state transitions succeed once with `expected_revision`; every illegal transition and terminal mutation returns `409`.
3. Idempotent retry with identical key/digest returns the original response with no duplicate transition or audit row.
4. Existing API contracts and no-`/api/workspace-operations/*` audit tests continue passing.

Security rejection tests (each returns the specified status with no state mutation and no sensitive data in response, audit, or logs):

| Category | Rejected case | Expected |
| --- | --- | --- |
| Session | Missing, expired, tampered, revoked, or wrong-prefix cookie; idle or absolute TTL exceeded | `401` |
| Cookie safety | Production config missing `Secure`/`HttpOnly`/`SameSite=Strict`/`__Host-`; plaintext passphrase or non-PHC hash | config fail-closed `503` |
| Brute force | Repeated bad passphrases beyond threshold | throttled `429`/`401`, uniform message |
| Identity spoofing | `Tailscale-User-Login`, `X-Forwarded-User`, `X-Forwarded-For`, `Forwarded`, `Host`, `X-Forwarded-Host`, `X-Forwarded-Proto` without session or for elevation | `401`/`403` |
| Direct loopback | Valid Origin + JSON directly to loopback without session | `401` |
| CSRF/Origin | Missing, `null`, empty, malformed, multiple, mismatched Origin; missing/invalid CSRF token; non-JSON content type; CORS preflight | `403`/`415`, no `Access-Control-*` |
| Authorization | `draft`→`approved`, `reviewed`→`handed_off`, approve without review or step-up, terminal mutation | `403`/`409` |
| Approval binding | Wrong/other-session/other-job approval token, mismatched `expected_digest` or revision, changed base commit/project/branch after approval, expired approval | `409` |
| Replay | Reused `Idempotency-Key` with different digest, replayed step-up nonce or consumed approval token, stale `expected_revision` | `409` |
| Input bounds | Unknown `job_type`/fields, oversized text, control chars, shell/argv syntax, absolute path, credential-like content, undiscovered or mismatched project/worktree, detached HEAD, truncated/unavailable snapshot | `400`/`409`/`503` |
| Isolation/storage | Symlinked or group/world-accessible job state, newer schema, missing canonical root, unreadable hash; any attempt to read SSH agent, keys, `/srv/pi`, credentials, tasks DB, or spawn a process | fail-closed `503`/`403`, no leakage |

## Risks / Trade-offs

- **Single-operator step-up is not two-person approval** → Document explicitly; approval is an auditable deliberate second action, not separation of duties. Future multi-user work can reuse the principal seam and add role/policy design.
- **Application passphrase becomes a new secret to manage** → Store only an operator-generated Argon2id PHC hash in root-owned `0640`/API-owned `0600` secret material, never plaintext, with bounded verification concurrency/memory/timeout, throttling, no logging, and credential-digest-bound sessions revoked on rotation (D3a).
- **Native preview fingerprint is unavailable to the API by design** → Revalidate pinned base commit/branch from cached snapshots at approval and handoff; native CLI preview/fingerprint remains operator-owned and authoritative, divergence yields `rejected`/`plan_mismatch` with manual re-review and no API-side Git access or automatic retry.
- **Audit hash chain is tamper-evident, not tamper-proof** → Detects row modification within API-owned `0700`/`0600` storage; does not protect against a compromised API process, root/owner with DB write access, or whole-database replacement. Documented backup/restore and systemd sandboxing remain the surrounding controls.
- **Local root/owner host processes can still reach loopback** → Inherent to loopback binding; documented as an existing boundary, not claimed solved by application authentication. Do not grant API tailscaled or socket privileges as a workaround.
- **Discovery staleness can block approval** → Short bounded TTLs and truthful stale/unavailable errors require operator refresh/re-review rather than silent trust; preserves provenance semantics.
- **Additional SQLite database increases migration/backup surface** → Reuse the proven `TaskStore` validation/migration pattern and document manual consistent backup/restore; keep schema version guards so rollback remains safe.

## Operator-confirmed browser acceptance (2026-12-27)

Operator-confirmed acceptance in the **actual isolated HTTPS Jobs UI** (`scripts/jobs-ui-preview.py`, loopback-only self-signed certificate, temporary test credential, fixture discovery data, temporary `jobs.sqlite3`):

- Login with the temporary test passphrase; protected `/jobs` UI and logout behavior verified.
- Created a `fix_bug` draft.
- Review: revision `1 → 2`.
- Step-up approval: revision `2 → 3`.
- Displayed the read-only manual handoff bundle (non-authoritative advisory arguments, quoted preview/confirm commands, no native fingerprint claim).
- Recorded an operator outcome: revision `3 → 4`.
- Terminal `handed_off` state with operator-reported provenance and **no API-verified execution claim**.
- Dark-theme visual acceptance.

**No native workspace commands or agents were executed.** Production remains disabled by default; no production activation, deployment, or native host operation was performed. Outstanding production-activation prerequisite: `job_schema_version` manifest metadata and an automated rollback compatibility guard for `jobs.sqlite3` in deployment tooling (separate change required before production activation).

## Migration Plan

Implementation landed in ordered groups: (1) shared core contracts and disabled-by-default config, (2) owner-only job SQLite store and sanitized audit, (3) application session/auth service with negative security tests, (4) job intake/lifecycle/approval/idempotency handlers and tests, (5) read-only handoff bundle and UI with accessibility/UI tests, (6) explicit manual deployment activation documentation and fixture verification. Disabling preserves job and audit data; `JobStore::open` refuses newer schemas fail-closed. No collector, publisher, Docker, workspace-operator, task, or AI usage state is altered. No production migration or host mutation occurs in this change.

## Open Questions

These are intentionally deferred beyond the single-operator MVP and do not affect its specs or task breakdown:

- When a trusted IdP is eventually adopted for multi-user operation, which IdP issuer/audience and subject-to-principal mapping policy should be used?
- If Model 2 owner-mediated execution is ever reconsidered, what separately approved owner-side runner and native evidence would satisfy the feasibility gates recorded in `workspace-executor-feasibility`?

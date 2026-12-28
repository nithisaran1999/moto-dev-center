# Spec Delta

## ADDED Requirements

### Requirement: Non-cookie runner grants are narrowly scoped credentials
Runner grants SHALL be random, hashed at rest, short-lived bearer credentials accepted only on exact execution claim, attempt-status, and outcome routes. They SHALL NOT authenticate browser session status, job intake/review/approval/manual handoff, discovery, browser cancellation, reconciliation, or any non-Jobs API.

#### Scenario: Grant cannot act as a general operator session
- **WHEN** a runner grant is presented to any route other than its bound claim, attempt-status, or outcome operation
- **THEN** the API returns an unauthenticated or forbidden structured error without job data or mutation

#### Scenario: Claim reduces grant authority to evidence submission
- **WHEN** a valid grant completes its atomic claim
- **THEN** the same grant cannot claim again and is accepted only for attempt-scoped status reads and the first idempotent terminal outcome or late evidence for that exact attempt within its recovery boundary

#### Scenario: Revocation affects unclaimed grants
- **WHEN** logout, session rotation, credential rotation, session expiry, or approval/job invalidation occurs before claim
- **THEN** the unclaimed grant is refused uniformly and no attempt is created; an already claimed grant retains only its outcome-evidence authority

## MODIFIED Requirements

### Requirement: Origin, session-bound CSRF token, and direct-access enforcement
Browser job mutations SHALL require active session, one canonical Origin, session CSRF, and JSON; GET/HEAD remain read-only. Exact runner claim/status/outcome routes SHALL require a bound non-ambient grant, canonical Origin, and applicable JSON/idempotency instead. No other route is exempt. Host, forwarded, loopback, or Tailscale identity never grants trust, and no permissive CORS is emitted.

#### Scenario: Direct loopback request without session is rejected
- **WHEN** a client sends a browser job mutation directly to the loopback API with a valid canonical Origin and JSON body but no valid session
- **THEN** the API returns HTTP 401 and performs no job read or mutation

#### Scenario: Authenticated mutation with missing or spoofed origin/CSRF is rejected
- **WHEN** a browser request has a valid session but omits or mismatches the canonical Origin or session-bound CSRF token, uses a non-JSON body, or relies on spoofed forwarding headers
- **THEN** the API returns HTTP 403 or 415 before parsing or mutating state and emits no `Access-Control-*` headers

#### Scenario: Runner exception is exact and non-ambient
- **WHEN** a runner calls its exact claim, attempt-status, or outcome route with a valid grant, canonical Origin, applicable JSON/idempotency protection, and no browser cookie
- **THEN** only that bound operation proceeds; missing/invalid grants, other routes, cookies substituted for grants, or cross-job requests are rejected without CORS or session creation

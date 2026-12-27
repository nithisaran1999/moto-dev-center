# job-authentication Specification

## Purpose

Defines the application-managed single-operator authentication boundary, session lifecycle, trust-boundary evaluation, direct-access protections, and credential isolation for web-based job intake.

## Requirements

### Requirement: Application-managed single-operator authentication is the MVP authenticator
The system SHALL require application-managed single-operator authentication before granting any protected job access. The design SHALL evaluate application-managed authentication, trusted IdP integration, and Tailscale identity integration, rejecting the latter two as MVP authenticators. No user table, registration, roles, or multi-user authorization SHALL exist.

#### Scenario: Operator authenticates explicitly
- **WHEN** a browser submits the configured operator credential to the session login endpoint
- **THEN** the API verifies it in constant time and establishes one opaque single-operator session bound to that login

#### Scenario: Alternative authenticators are evaluated and rejected for MVP
- **WHEN** the authentication boundary design is reviewed
- **THEN** it records why OIDC/SSO integration and Tailscale identity or forwarded identity headers are not adopted as MVP authenticators while preserving an internal stable operator principal for future extension

### Requirement: Authentication disabled by default and fail-closed configuration
Job authentication and job routes SHALL be disabled unless explicitly activated with a single canonical HTTPS trusted origin, a root-owned credential hash, and validated owner-only state storage. Missing, malformed, multi-value, plaintext-credential, or conflicting configuration MUST make job endpoints report an explicit disabled or configuration-unavailable error without opening authentication or job storage, while existing endpoints remain unchanged.

#### Scenario: Default installation leaves job authentication disabled
- **WHEN** the API starts without explicit job activation
- **THEN** all job and session endpoints return a structured disabled error and no credential or job database is opened

#### Scenario: Invalid authentication configuration fails closed
- **WHEN** activation supplies a malformed origin, multiple origins, an empty or plaintext passphrase hash, invalid TTL bounds, or unsafe state paths
- **THEN** job endpoints report configuration unavailable and never accept a login or job request

### Requirement: Session creation, cookie binding, and lifecycle
Login SHALL create a random session identifier, store only its SHA-256 digest with idle and absolute expiry timestamps, and issue an opaque `HttpOnly`, `Secure`, `SameSite=Strict`, `__Host-` cookie scoped to the canonical HTTPS origin. Login SHALL rotate sessions, expiry SHALL invalidate them, and logout SHALL revoke them immediately.

#### Scenario: Valid login issues a bound session
- **WHEN** the operator submits a valid credential with a canonical Origin and JSON content type
- **THEN** the API returns a new opaque session cookie with `HttpOnly`, `Secure`, `SameSite=Strict`, and `__Host-` attributes and stores only a hash of the token

#### Scenario: Expired or logged-out session is refused
- **WHEN** a request presents an expired, revoked, malformed, or tampered session cookie
- **THEN** the API returns HTTP 401 with a structured unauthenticated error and grants no job access

#### Scenario: Repeated login rotates identity
- **WHEN** the operator logs in again while an earlier session exists
- **THEN** a new session identifier is issued and the prior session is invalidated

### Requirement: Bounded login attempts and constant-time verification
Login SHALL verify credentials using a memory-hard password hash with constant-time comparison, apply a bounded request body size, and enforce bounded failed-attempt rate limiting with temporary lockout. Authentication errors and logs SHALL be uniform and MUST NOT disclose the credential, its hash, session tokens, whether an account exists, or internal storage details.

#### Scenario: Invalid credential is rejected uniformly
- **WHEN** a login attempt supplies an incorrect credential or malformed payload
- **THEN** the API returns a uniform HTTP 401 structured error, records a sanitized failure event, and creates no session

#### Scenario: Repeated failures trigger bounded lockout
- **WHEN** failed login attempts exceed the configured threshold within the configured window
- **THEN** further login attempts are refused with a structured throttled error until the bounded lockout expires

### Requirement: Secure passphrase provisioning, rotation, and bounded verification
The operator SHALL provision only an operator-generated Argon2id PHC hash in root-owned `0640` or API-owned `0600` secret material, never plaintext or repository content. The API SHALL reject invalid or over-budget PHC parameters fail-closed, bind sessions to a credential-hash digest so rotation revokes prior sessions, and bound verification concurrency, memory, and timeout with a uniform busy response.

#### Scenario: Rotated credential revokes prior sessions
- **WHEN** the operator installs a new valid PHC hash and restarts the API
- **THEN** sessions bound to the previous credential hash are revoked and the old passphrase is refused

#### Scenario: Verification load is bounded
- **WHEN** concurrent or oversized login verifications exceed configured concurrency, memory, or timeout bounds
- **THEN** excess attempts receive a uniform structured busy error without creating sessions or unbounded memory use

### Requirement: Origin, session-bound CSRF token, and direct-access enforcement
Every authenticated job mutation SHALL require a valid active session, exactly one canonical `Origin` header, a session-bound CSRF token, and `application/json`; GET and HEAD job routes SHALL be read-only. Trust MUST NEVER derive from `Host`, `X-Forwarded-*`, `Forwarded`, loopback source address, or Tailscale identity headers, and NO permissive CORS headers or preflight SHALL be emitted.

#### Scenario: Direct loopback request without session is rejected
- **WHEN** a client sends a job mutation directly to the loopback API with a valid canonical Origin and JSON body but no valid session
- **THEN** the API returns HTTP 401 and performs no job read or mutation

#### Scenario: Authenticated mutation with missing or spoofed origin/CSRF is rejected
- **WHEN** a request has a valid session but omits or mismatches the canonical Origin or session-bound CSRF token, uses a non-JSON body, or relies on spoofed forwarding headers
- **THEN** the API returns HTTP 403 or 415 before parsing or mutating state and emits no `Access-Control-*` headers

### Requirement: Tailnet and identity-header trust boundary
Tailscale Serve and Tailnet ACL policy SHALL remain network-access controls only and MUST NOT establish application authentication. The API SHALL NOT trust, parse for identity, or elevate privileges from `Tailscale-User-Login`, `Tailscale-User`, `X-Forwarded-User`, `X-Forwarded-For`, `Forwarded`, or `Host`; SHALL NOT contact the Tailscale WhoIs API or tailscaled socket; and SHALL continue to require loopback-only binding with Funnel and public listeners disabled.

#### Scenario: Forwarded identity headers do not authenticate
- **WHEN** a request supplies `Tailscale-User-Login` or `X-Forwarded-User` values matching an operator identity without a valid application session
- **THEN** the API returns HTTP 401 and records no authenticated principal

#### Scenario: Tailnet access does not bypass application login
- **WHEN** an authorized tailnet device reaches the dashboard through Tailscale Serve
- **THEN** the UI still requires an explicit operator login before showing or submitting job data

### Requirement: Credential isolation and truthful session status
The API process SHALL hold no SSH agent socket, private keys, `~/.ssh`, `/srv/pi` contents, provider credentials, Pi transcripts, task contents, Docker socket, host tmux socket, or repository write privileges. A read-only session status endpoint SHALL report only authenticated state and expiry without exposing identity claims, tokens, or secrets; configuration secrets SHALL NOT appear in responses, handoff bundles, audit events, or logs.

#### Scenario: Session status is truthful and minimal
- **WHEN** the dashboard queries session status with and without a valid session
- **THEN** it receives only authenticated state, expiry, and configuration availability without tokens or identity details

#### Scenario: Secrets never leak through errors or logs
- **WHEN** authentication fails, configuration is invalid, or storage is unavailable
- **THEN** no passphrase, hash, cookie, token, or state-file path appears in HTTP responses, audit events, or logs

### Requirement: Authentication security rejection tests
Automated tests SHALL use in-process routers and temporary owner-only state fixtures to verify login, session rotation, idle and absolute expiry, logout revocation, cookie attributes, canonical-Origin and CSRF rejection, non-JSON rejection, no CORS, read-only GET/HEAD, brute-force throttling, spoofed identity/forwarding/Host headers, direct loopback denial, plaintext/malformed config fail-closed, and absence of secrets in responses and audit events.

#### Scenario: Authentication negative matrix passes
- **WHEN** the authentication test suite runs
- **THEN** every missing, expired, tampered, spoofed, throttled, or malformed case is rejected without state mutation and existing API endpoints remain compatible

#### Scenario: Tests require no host state or network identity
- **WHEN** authentication tests execute
- **THEN** they use only fixture credentials, temporary state directories, and in-process requests without Tailscale, SSH, Docker, or production files

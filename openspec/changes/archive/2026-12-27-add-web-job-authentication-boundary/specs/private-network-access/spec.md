# Spec Delta

## ADDED Requirements

### Requirement: Authenticated job access disabled by default with no direct-access bypass
Production authenticated job intake SHALL be disabled by default and, when activated, stay inside the loopback-only API and tailnet-only Tailscale Serve boundary with no new listener, public proxy, Funnel, port forward, wildcard CORS, or cross-origin path. Session, canonical Origin, and CSRF checks SHALL be enforced even on direct loopback; Tailnet membership, forwarded identity headers, and loopback source SHALL NOT bypass login or elevate authorization.

#### Scenario: Default production leaves job intake disabled
- **WHEN** production is installed or upgraded without explicit job activation
- **THEN** job and session endpoints report disabled, no credential hash or job storage is configured, and no new listener or exposure exists

#### Scenario: Direct loopback and forwarded identity never bypass authentication
- **WHEN** a request reaches an activated job endpoint directly over loopback or through Tailscale Serve with spoofed identity or forwarding headers and no valid application session
- **THEN** the API returns HTTP 401 without reading or mutating job data and emits no permissive CORS headers

#### Scenario: Activation preserves existing isolation
- **WHEN** an operator explicitly activates authenticated job intake with a canonical HTTPS origin
- **THEN** the API stays loopback-only, Funnel and public listeners remain absent, and collector, publisher, Docker, SSH, and workspace-operator boundaries are unchanged

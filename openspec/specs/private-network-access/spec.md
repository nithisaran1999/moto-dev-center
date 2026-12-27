# private-network-access Specification

## Purpose

Defines loopback-only production API binding and tailnet-only HTTPS access through Tailscale Serve without public exposure, Funnel, or port forwarding.

## Requirements

### Requirement: Loopback-only API binding
The production API service SHALL bind only to a loopback address (`127.0.0.1` or `::1`) and SHALL NOT listen on wildcard or public interfaces. Deployment verification SHALL fail if the production API is bound to a non-loopback address.

#### Scenario: Production listener is loopback only
- **WHEN** the production API is started under its systemd unit
- **THEN** its TCP listener is bound to loopback and not to `0.0.0.0`, `::`, or a LAN address

#### Scenario: Non-loopback production configuration is rejected
- **WHEN** configuration validation detects a production bind host other than loopback
- **THEN** validation fails before service changes or a release becomes active

### Requirement: Tailscale Serve HTTPS exposure
Remote access SHALL be provided through Tailscale Serve with HTTPS proxying only to the loopback API origin (which serves both the SPA and API). The API SHALL NOT require CORS or a separate public web server, and no Node.js runtime SHALL be introduced.

#### Scenario: Tailscale Serve reaches the dashboard privately
- **WHEN** an authorized tailnet device requests the configured Tailscale HTTPS URL
- **THEN** Tailscale Serve proxies to loopback and the dashboard loads with same-origin API requests

#### Scenario: Direct non-loopback access is unavailable
- **WHEN** a device outside the tailnet or on the local LAN attempts to reach the API port directly
- **THEN** no listener is reachable because the API binds loopback only and no port forwarding is configured

### Requirement: Restricted tailnet access policy documented
Documentation SHALL provide a restricted Tailscale ACL/policy example granting access to the service only to specified authorized users, groups, or devices, and SHALL instruct operators to verify the active Serve configuration and tailnet policy. The repository MUST NOT contain tailnet credentials or keys.

#### Scenario: Restricted policy example is provided
- **WHEN** an operator reads the deployment documentation
- **THEN** they find a tailnet policy example limiting service access and steps to verify Tailscale Serve status and HTTPS availability

#### Scenario: No credentials are committed
- **WHEN** Tailscale configuration is added to the repository
- **THEN** it contains only policy/configuration examples and no auth keys, certificates, or private credentials

### Requirement: No public exposure mechanisms
Production deployment SHALL NOT enable Tailscale Funnel, configure a public reverse proxy for the API, forward ports on the router or host firewall, or bind the API to a non-loopback interface. Verification SHALL detect and fail on Funnel or public listeners.

#### Scenario: Funnel remains disabled
- **WHEN** deployment verification runs on the host
- **THEN** it confirms Tailscale Funnel is disabled and no public listener or port-forwarding rule is required or enabled by deployment scripts

#### Scenario: Deployment scripts do not create public listeners
- **WHEN** install, upgrade, or configuration scripts are reviewed or run
- **THEN** they configure Tailscale Serve only and never enable Funnel, public ports, or non-loopback API binding

### Requirement: Task access disabled by default inside private-network boundary
Production task access SHALL be disabled by default and, when enabled, stay inside loopback-bound API and tailnet-only Tailscale Serve HTTPS exposure with no new listener, public proxy, Funnel, port forward, wildcard CORS, or cross-origin path. Access SHALL fail closed unless one explicit canonical origin is configured; trust MUST NEVER derive from `Host`/`X-Forwarded-*`, and verification SHALL exercise negative origin/non-JSON rejection through loopback.

#### Scenario: Default production leaves task access disabled
- **WHEN** production is installed or upgraded without explicit task activation
- **THEN** no task API access, task state-directory write path, or new network exposure is active

#### Scenario: Enabled same-origin tailnet request writes through Serve
- **WHEN** an operator explicitly activates tasks with a canonical HTTPS origin, an authorized tailnet client loads the same-origin dashboard over Tailscale Serve HTTPS, and it submits a valid mutation with Origin exactly matching that origin and JSON content type
- **THEN** Tailscale Serve proxies to the loopback API and the mutation is handled inside the existing private-network boundary

#### Scenario: Missing, invalid, foreign, or spoofed origin is rejected without CORS
- **WHEN** task access is enabled and a request has a missing, `null`, malformed, multiple, or mismatched Origin, or relies on `Host`/`X-Forwarded-*` values, or uses a non-JSON mutation body
- **THEN** the API rejects it before mutation, emits no permissive CORS headers, and grants no cross-origin preflight

#### Scenario: No new public exposure is introduced
- **WHEN** install, upgrade, status, or verification inspects production bind, Serve, and unit configuration
- **THEN** the API remains loopback-only, Funnel and public listeners remain absent, and task activation does not add a public origin or proxy

### Requirement: Activation confirms Tailnet policy and localized single-operator trust
Production task activation SHALL require explicit operator confirmation of a restrictive Tailnet access policy and documented localized trust assumptions for a single-operator deployment. Documentation SHALL state CSRF/Origin/Content-Type checks are not authentication and no implicit user identity or multi-user authorization exists; activation SHALL be refused until confirmation is supplied, and disablement SHALL restore disabled defaults while preserving data.

#### Scenario: Activation is refused without policy and trust confirmation
- **WHEN** an operator attempts to enable production tasks without explicit confirmation of the restrictive Tailnet policy and single-operator trust assumptions or without a canonical HTTPS origin
- **THEN** deployment refuses before changing units, environment, directory permissions, or services

#### Scenario: Documented trust boundary is explicit
- **WHEN** an operator reads the activation and verification documentation
- **THEN** it states the single-operator trust model, CSRF-is-not-authentication limitation, no multi-user identity/authorization, required restrictive Tailnet policy verification, and operator-confirmed localized trust assumptions

#### Scenario: Disablement restores the disabled boundary
- **WHEN** an operator explicitly disables production tasks
- **THEN** task access and the API task state-directory write grant are removed, task endpoints report disabled, and preserved task data and unrelated services remain unchanged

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

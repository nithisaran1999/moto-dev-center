# Spec Delta

## ADDED Requirements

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

# workspace-operations-api Specification

## Purpose

Defines the read-only API boundary for manual workspace operations: no executable workspace-operation API surface or privileges, preserved existing read-only contracts, no CSRF/auth changes, and regression coverage.

## Requirements

### Requirement: No executable workspace-operation API endpoints or executor client
The API SHALL expose no creation, plan, execute, cleanup-preview, cleanup-execute, operation-history, target, status, or executor-protocol routes, and SHALL NOT hold a workspace-operations client, socket config, state directory, protocol module, or extra privileges. Static Dashboard guidance and existing read-only endpoints SHALL be the only workspace-operation-related API/UI behavior.

#### Scenario: Removed operation routes are absent
- **WHEN** a client requests any old `/api/workspace-operations/*` path using GET/POST/etc
- **THEN** the API returns its normal unknown-API JSON 404 without contacting any executor or mutating repository/state

#### Scenario: API has no workspace-operation configuration or privileges
- **WHEN** API environment/config/source is audited
- **THEN** no `MOTO_WORKSPACE_OPERATIONS_*` config, executor socket, operations service, or repo-write/shell/sudo/Docker/tmux/SSH/agent privilege exists

### Requirement: Existing read-only API contracts remain compatible
The API SHALL preserve existing health, version, collector/projects/agents/OpenSpec/system/containers, AI usage, workspace lifecycle, and task endpoints, their provenance/freshness/availability semantics, and existing CSRF-not-authentication boundary without new CORS, authentication, or identity controls.

#### Scenario: Existing read-only endpoints continue working
- **WHEN** the API runs with the fixture collector/state
- **THEN** health/projects/workspace-lifecycle and existing endpoints retain their prior response contracts and read-only behavior

#### Scenario: No new trust or write boundary is introduced
- **WHEN** API routes and responses are inspected
- **THEN** no new origin/authentication/CORS policy or workspace-operation mutation capability is added, and lifecycle/cleanup responses remain read-only

### Requirement: API regression and fixture coverage
API/repository tests SHALL assert absence of executable workspace-operation routes/config/privileges, preserved read-only lifecycle/projects behavior, and unaffected existing test fixtures, using only in-process routers and temporary fixture state.

#### Scenario: API audit tests verify absence and compatibility
- **WHEN** repository tests run
- **THEN** tests verify no `/api/workspace-operations` route/config/client/executor code exists while existing API contracts and fixtures pass

#### Scenario: Tests require no host state
- **WHEN** API tests run
- **THEN** they use in-process routers/temp fixture sockets/state only and modify no real repositories, services, permissions, or networks

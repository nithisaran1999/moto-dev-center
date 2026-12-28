# Spec Delta

## MODIFIED Requirements

### Requirement: No executable workspace-operation API endpoints or executor client
The API SHALL expose no `/api/workspace-operations/*` creation, plan, execute, cleanup, history, target, status, or executor-protocol routes and SHALL hold no workspace-operations client, socket, state, repository write, or process privilege. Exact authenticated Jobs grant/claim/outcome routes MAY exchange bounded data and owner-reported evidence, but MUST NOT execute Git/CLI or provide a generic workspace-operation interface.

#### Scenario: Removed operation routes are absent
- **WHEN** a client requests any old `/api/workspace-operations/*` path using GET/POST/etc
- **THEN** the API returns its normal unknown-API JSON 404 without contacting any executor or mutating repository/state

#### Scenario: Jobs execution exchange remains control-plane only
- **WHEN** an authenticated grant, claim, cancellation, outcome, or reconciliation route is exercised
- **THEN** it only validates/stores bounded job and attempt data, performs no repository/filesystem/Git/shell/agent operation, and exposes no arbitrary path, argv, method, socket, or executor-protocol field

#### Scenario: API has no workspace-operation configuration or privileges
- **WHEN** API environment/config/source is audited
- **THEN** no `MOTO_WORKSPACE_OPERATIONS_*` config, executor socket, operations service, or repo-write/shell/sudo/Docker/tmux/SSH/agent privilege exists

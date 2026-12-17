# Spec Delta

## Purpose

Provides the minimal HTTP backend foundation for Moto Dev Center: a configurable, observable, gracefully stoppable Axum service exposing health and version endpoints.

## ADDED Requirements

### Requirement: Health endpoint
The API SHALL expose `GET /api/health`, returning HTTP 200 with a JSON object whose `status` field is `"ok"`.

#### Scenario: Health check succeeds
- **WHEN** a client sends `GET /api/health` to a running API server
- **THEN** the server responds with HTTP 200 and a JSON body containing `"status": "ok"`

### Requirement: Version endpoint
The API SHALL expose `GET /api/version`, returning HTTP 200 with a JSON object containing the service `name` and the application `version`.

#### Scenario: Version check succeeds
- **WHEN** a client sends `GET /api/version` to a running API server
- **THEN** the server responds with HTTP 200 and a JSON body containing `name` and `version` fields

### Requirement: Configurable bind address
The API server SHALL read its bind host and port from environment configuration and fall back to safe defaults when they are unset. Invalid values SHALL fail startup with a clear error.

#### Scenario: Default bind address
- **WHEN** the API starts without host or port environment overrides
- **THEN** it binds to the documented default host and port

#### Scenario: Overridden bind address
- **WHEN** the API starts with valid host and port environment overrides
- **THEN** it binds to the configured host and port

#### Scenario: Invalid port override
- **WHEN** the API starts with a non-numeric or out-of-range port value
- **THEN** startup fails with a clear configuration error and the process exits non-zero

### Requirement: Structured logging
The API SHALL emit structured logs using `tracing`, including startup configuration, request handling, and shutdown lifecycle events, with verbosity controllable through standard log filtering.

#### Scenario: Server lifecycle is logged
- **WHEN** the API starts, serves a request, and shuts down
- **THEN** structured log output records startup, the handled request, and shutdown events

### Requirement: Graceful shutdown
The API SHALL handle termination signals by stopping acceptance of new connections and allowing in-flight requests to complete before exiting.

#### Scenario: Termination while serving
- **WHEN** the API process receives an interrupt or termination signal
- **THEN** it stops accepting new connections, completes in-flight requests, and exits cleanly

### Requirement: Backend API tests
The backend SHALL include automated tests that exercise the health and version endpoints without requiring an external network or database.

#### Scenario: Automated endpoint tests pass
- **WHEN** the backend test suite runs
- **THEN** tests assert HTTP 200 and expected JSON fields for both `/api/health` and `/api/version`

# Spec Delta

## ADDED Requirements

### Requirement: Additive AI usage protocol method and shared contracts
The version-1 collector protocol SHALL add an additive `get_ai_usage` method, and hybrid AI usage contracts (bridge metadata/status, subscriptions, account-wide usage, local project usage, integrations, query/summary/breakdown types) SHALL live in `crates/core` and be shared by collector and API. Existing protocol methods, backward-compatible response shapes, provenance rules, and request/response size limits MUST remain unchanged.

#### Scenario: Usage method round-trips shared contracts
- **WHEN** the collector serializes an AI usage response and the API deserializes it
- **THEN** both use shared `crates/core` types and the round trip preserves scope separation, provider capability/status metadata, provenance, freshness, truncation, limits, cost, and local project fields

#### Scenario: Existing methods remain compatible
- **WHEN** clients send existing version-1 snapshot, project, agent, OpenSpec, system, container, or workspace bridge requests
- **THEN** responses remain compatible and do not require or include AI usage payloads

#### Scenario: Unsupported collector handled safely
- **WHEN** the API sends `get_ai_usage` to an older collector that does not support the method
- **THEN** the collector returns a structured unsupported-method error and API endpoints unrelated to AI usage continue serving

### Requirement: AI usage response size bounding
Oversized hybrid AI usage collector responses SHALL be deterministically trimmed to fit the version-1 protocol response limit by removing oldest non-limit history data first and setting explicit history truncation/partial flags. Trimming MUST preserve subscription limit/reset/status metadata and MUST NOT silently drop newer data or fabricate zeros.

#### Scenario: Oversized usage response is trimmed
- **WHEN** a valid dedicated usage snapshot would cause a `get_ai_usage` response to exceed `MAX_RESPONSE_BYTES`
- **THEN** the collector removes oldest usage history deterministically, marks history truncated/partial in API-visible metadata, and returns valid bounded JSON while preserving current subscription limits/statuses

#### Scenario: Minimal usage state still fits
- **WHEN** the usage metadata envelope itself exceeds a very small configured response limit
- **THEN** the collector returns a valid unavailable/truncated usage response rather than invalid JSON, an oversized response, or a panic

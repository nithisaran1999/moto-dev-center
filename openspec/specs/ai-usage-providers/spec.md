# ai-usage-providers Specification

## Purpose

Defines the official, opt-in OpenCode Go/Go Plus and ChatGPT/Codex App Server provider adapter contracts, authentication boundaries, capability limits, rate-limit/backoff behavior, and non-overlapping accounting scope semantics.

## Requirements

### Requirement: OpenCode Go/Go Plus usage meter contract
The OpenCode adapter SHALL call only the fixed documented `GET https://opencode.ai/inference/go/v1/usage` endpoint over HTTPS with a configured bearer credential, and SHALL parse the `rolling` (5-hour), `weekly`, and `monthly` meters for `status`, `percent`, and `resetsAt`. Go Plus SHALL use the same documented meters and endpoints; unsupported entitlement or invalid credentials SHALL be reported as sanitized unavailable/auth states rather than fabricated limits.

#### Scenario: Go Plus meters are parsed
- **WHEN** the OpenCode adapter polls the documented usage endpoint with a valid Go or Go Plus credential
- **THEN** it records the rolling, weekly, and monthly meter status, used percentage, and reset time with a sync timestamp

#### Scenario: Entitlement or credential failure is sanitized
- **WHEN** the usage endpoint returns HTTP 401 or 403 or an entitlement error payload
- **THEN** the adapter reports an unavailable/auth/entitlement integration state with a sanitized reason and no secret or raw response body

#### Scenario: No scraping or private endpoint fallback
- **WHEN** official usage meter data is unavailable
- **THEN** the adapter does not scrape web pages or call undocumented/private endpoints and reports limits unavailable

### Requirement: OpenCode usage export contract
The OpenCode adapter SHALL call only the fixed documented `GET https://opencode.ai/console/api/v2/usage/export` endpoint with an explicit `range` of `7d`, `30d`, or `90d`, parse the documented CSV columns into UTC daily aggregates (provider, model, requests, input/output/cache-read/cache-write tokens, and exact reported cost), and SHALL reject unsupported ranges, unexpected content types, oversized bodies, redirects, or non-200 responses safely.

#### Scenario: Supported export range is imported
- **WHEN** a workspace usage export succeeds for a supported 7d, 30d, or 90d range
- **THEN** documented CSV rows are normalized into daily per-provider/model aggregates with request counts, token counters, cache-write 5m/1h totals, and reported costs

#### Scenario: Cost representation is normalized exactly
- **WHEN** an export row provides `cost_micro_cents` and/or `cost_usd`
- **THEN** cost is converted to bounded integer nano-USD using exact decimal/integer arithmetic and marked provider-reported rather than subscription charge

#### Scenario: Unsupported export response is rejected
- **WHEN** the export returns a 400/429/503, redirects, unexpected content type, malformed CSV, or oversized body
- **THEN** the adapter records a sanitized error or rate-limit retry state without storing raw response content or partial fabricated rows

#### Scenario: Member PII is not published
- **WHEN** export rows contain member emails, names, or user identifiers
- **THEN** those identities are used only as needed for workspace aggregation/deduplication and are never written to bridge snapshots, API responses, UI, or logs

### Requirement: OpenCode permissions and rate-limit handling
The OpenCode adapter SHALL require a dedicated credential with the documented Usage Read permission (preferring a service-account key for scheduled exports) and align with documented Console API limits (300 requests/minute/account). It SHALL honor HTTP 429 `Retry-After` with bounded backoff and jitter, retry transient 503 responses within configured bounds, and never expose the bearer credential in logs, errors, snapshots, or persisted plaintext fields.

#### Scenario: Dedicated Usage Read credential is used
- **WHEN** OpenCode integration is explicitly enabled with a configured Usage Read service-account or authorized personal key
- **THEN** requests use that credential only, and collector/API/UI/bridge snapshots contain no credential material

#### Scenario: Rate limit triggers bounded backoff
- **WHEN** the OpenCode API returns HTTP 429 with Retry-After or a configured retryable error
- **THEN** the adapter schedules bounded backoff with jitter and reports the integration state without blocking other provider adapters

#### Scenario: Forbidden member key is reported clearly
- **WHEN** an OpenCode key lacks workspace Usage Read permission and receives HTTP 403
- **THEN** the integration reports an authorization/permission error requiring an authorized credential without retrying indefinitely

### Requirement: ChatGPT/Codex App Server allowlisted JSON-RPC contract
The ChatGPT adapter SHALL use only the official Codex App Server JSON-RPC interface over a bounded local stdio child connection, perform `initialize` then `initialized`, and allow only read-only methods `account/read`, `account/rateLimits/read`, and `account/usage/read`. It MUST NOT expose a generic RPC proxy/socket, start threads or turns, execute tools/bash/filesystem operations, call login/logout, consume reset credits, or call undocumented/private ChatGPT endpoints.

#### Scenario: Read-only account methods are polled
- **WHEN** the ChatGPT/Codex integration is explicitly enabled with a compatible Codex binary and isolated account auth
- **THEN** the adapter initializes the app-server connection and invokes only the allowlisted read-only account methods with bounded timeouts and response sizes

#### Scenario: Non-allowlisted method is refused
- **WHEN** any code path attempts to send a method outside the allowlist or the child emits server requests for turns/tools/approvals
- **THEN** the adapter refuses or terminates the connection safely without proxying or executing the request

#### Scenario: Platform billing and web scraping are excluded
- **WHEN** Codex account usage is unavailable through the documented app-server methods
- **THEN** the integration does not call OpenAI Platform billing APIs, scrape ChatGPT web pages, or use private backend endpoints

### Requirement: ChatGPT subscription capability parsing
The ChatGPT adapter SHALL parse `account/rateLimits/read` rate-limit buckets and `account/usage/read` nullable summary fields and daily buckets. Missing fields/capabilities SHALL be reported unavailable, never fabricated as zero; provider/model, request, cache, and cost breakdowns remain unsupported unless officially provided.

#### Scenario: Rate-limit buckets are normalized
- **WHEN** `account/rateLimits/read` returns primary/secondary or multi-bucket limits
- **THEN** the adapter stores each bucket's identifier/name, used percentage, window duration, reset time, and optional plan metadata without assuming fixed windows not returned by the service

#### Scenario: Account usage nullable fields are preserved
- **WHEN** `account/usage/read` returns summary values or daily buckets, or returns null/missing values
- **THEN** present tokens/lifetime/peak/streak values are stored and null/missing values remain explicitly unavailable

#### Scenario: Unsupported ChatGPT breakdowns are truthful
- **WHEN** ChatGPT account usage lacks provider/model, request count, cache statistics, or reported cost
- **THEN** those fields are reported unsupported/unavailable and are not synthesized or mixed with Pi local usage

### Requirement: ChatGPT authentication modes and isolated credentials
The ChatGPT adapter SHALL use supported official authentication only and MUST NOT share the user's entire Pi or Codex configuration directory with production services. It SHALL support documented ChatGPT-backed auth modes for account usage, report API-key-only or Bedrock auth as unsupported for ChatGPT account usage, and keep credentials inside the dedicated publisher's restricted credential/isolated Codex home or systemd credential boundary.

#### Scenario: ChatGPT-backed auth is required for usage
- **WHEN** the adapter detects API-key-only or Bedrock auth
- **THEN** `account/usage/read` is reported unsupported/unauthorized for subscription usage without confusing OpenAI Platform API billing with ChatGPT subscription usage

#### Scenario: Credentials stay confined
- **WHEN** the publisher launches the Codex app-server with an isolated Codex home or documented access-token credential
- **THEN** collector, API, frontend, bridge snapshots, and logs never receive tokens, auth files, cookies, or the user's shared ~/.codex or ~/.pi directory

#### Scenario: Codex version compatibility is checked
- **WHEN** the ChatGPT adapter starts or is diagnosed on a host
- **THEN** it records the detected Codex CLI version/schema compatibility check and reports unsupported/incompatible clearly if required read-only methods are absent

### Requirement: Provider accounting scopes are never summed
Provider-reported account/subscription usage and locally observed Pi project/session usage SHALL remain distinct accounting scopes identified in storage, bridge snapshots, API responses, and UI. The system MUST NOT sum overlapping account-wide and local usage into a combined total and MUST preserve provider-reported, estimated, and unavailable cost semantics separately.

#### Scenario: Account and local scopes remain separate
- **WHEN** OpenCode/ChatGPT account usage and Pi local usage both exist for the same period
- **THEN** API and UI expose them as separate account-wide and locally observed scopes with no combined total

#### Scenario: Updated daily aggregate replaces old value
- **WHEN** a provider export returns an updated row for a UTC day that was previously imported
- **THEN** the stored daily aggregate for that provider/model/scope/day is replaced/upserted idempotently rather than added to the previous value

#### Scenario: Re-import is idempotent across restarts
- **WHEN** the same provider range is polled/imported again after restart or retry
- **THEN** no tokens, requests, limits, or costs are double counted

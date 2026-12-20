# ai-usage-api Specification

## Purpose

Defines additive collector protocol consumption and read-only API delivery of hybrid AI usage: subscriptions, account-wide provider usage, local Pi project usage, and integration status with explicit accounting scopes, freshness, and truthful capability states.

## Requirements

### Requirement: Collector AI usage bridge protocol
The collector version-1 protocol SHALL support additive `get_ai_usage` reading only the validated dedicated bridge snapshot from `/run/moto-dev-center-ai-usage/` (or configured restricted directory). It MUST NOT read provider credentials, isolated Codex auth, raw provider/Pi directories, home directories, Pi sessions, or transcripts, and MUST isolate usage failures from existing project, agent, OpenSpec, system, workspace, and Docker requests.

#### Scenario: Valid usage request returns scoped metadata
- **WHEN** a client sends a version-1 `get_ai_usage` request while a valid fresh dedicated bridge snapshot exists
- **THEN** the collector returns the sanitized snapshot with preserved host/container provenance and independent per-provider/scope freshness/error/truncation metadata

#### Scenario: Existing protocol methods remain compatible
- **WHEN** existing snapshot, project, agent, OpenSpec, system, container, or workspace bridge requests are served
- **THEN** their contracts remain unchanged while the additive usage method is available

#### Scenario: Usage failure is isolated
- **WHEN** the dedicated usage snapshot is missing, unsafe, malformed, stale, or unsupported while other collector domains are healthy
- **THEN** usage reports unavailable/stale truthfully and other collector responses continue unchanged

#### Scenario: Collector never reads credentials or raw inputs
- **WHEN** the production collector serves `get_ai_usage` with the dedicated bridge configured
- **THEN** it reads only the validated bridge snapshot and has no access to provider credentials, isolated Codex home/auth, raw provider API responses, raw Pi usage/session directories, or home directories

### Requirement: Collector usage states and response bounds
Collector usage responses SHALL report disabled, available, partial, stale, and unavailable states with sanitized errors, publication timestamps, snapshot age, retention metadata, monitoring start, scope/provider coverage, unsupported capabilities, and truncation flags. Oversized responses SHALL be deterministically trimmed oldest-history-first within the existing protocol response limit and marked truncated/partial without invalid JSON or fabricated zeros.

#### Scenario: Disabled state is not unavailable or zero
- **WHEN** the dedicated bridge snapshot explicitly reports providers/local input disabled
- **THEN** the collector returns explicit disabled states with no fabricated zero limits, tokens, requests, or costs

#### Scenario: Stale snapshot remains readable
- **WHEN** a valid usage snapshot exists whose publisher age exceeds the configured stale threshold
- **THEN** the collector returns the snapshot data marked stale with age and per-provider freshness rather than discarding it

#### Scenario: Rejected snapshot is unavailable
- **WHEN** the usage snapshot is missing, symlinked, wrong mode/owner/group, oversized, malformed, or fails strict schema validation
- **THEN** the collector reports unavailable with a sanitized reason and no usage data

#### Scenario: Protocol bound trims history truthfully
- **WHEN** the validated usage snapshot would make the protocol response exceed the response size limit
- **THEN** the collector removes oldest non-limit history deterministically, marks truncation/partial state, and returns a valid bounded response

### Requirement: API usage cache and refresh
The API SHALL maintain an independent in-memory AI usage snapshot cache refreshed from the collector on the configured cadence. Successful refreshes SHALL store the snapshot, publisher/provider status, and receive time; collector failures SHALL retain cached data with connectivity false; connected collector responses reporting disabled/unavailable SHALL preserve that state without fabricating empty or zero usage.

#### Scenario: Successful refresh populates cache
- **WHEN** the collector returns a valid usage response
- **THEN** the API cache stores the snapshot and status metadata and reports collector connectivity true with cache freshness and age

#### Scenario: Collector disconnect retains snapshot
- **WHEN** the collector becomes unavailable after a previous successful usage refresh
- **THEN** the API retains cached usage with collector connectivity false, last error, and existing freshness semantics

#### Scenario: Older collector lacks usage method
- **WHEN** the collector returns an unsupported-method error for `get_ai_usage`
- **THEN** the API reports AI usage unavailable while health, system, container, workspace, agent, and OpenSpec endpoints continue serving

#### Scenario: Connected collector reports disabled or unavailable usage
- **WHEN** the collector responds successfully with disabled/unavailable usage metadata and no snapshot
- **THEN** the API reports collector connected true and the corresponding usage state rather than zero values

### Requirement: Scope-separated read-only AI usage API
`GET /api/ai-usage` SHALL return HTTP 200 with collector connectivity, cache freshness, metadata, query echo, and four separate sections: `subscriptions`, `account_usage`, `project_usage`, and `integrations`. It MUST NOT provide a combined total across account-wide and local scopes or expose credentials/PII.

#### Scenario: All four sections are present
- **WHEN** a client requests `GET /api/ai-usage` while a valid fresh snapshot is cached
- **THEN** the response contains distinct subscriptions, account_usage, project_usage, and integrations sections plus metadata and provenance

#### Scenario: No snapshot returns unavailable not zeros
- **WHEN** no valid usage snapshot is cached, the bridge is disabled, or usage is unavailable
- **THEN** unavailable/disabled sections are null or explicitly unavailable and no zero limits, tokens, requests, or costs are fabricated

#### Scenario: Private content and credentials are excluded
- **WHEN** usage responses are serialized
- **THEN** they contain only allowlisted sanitized metadata and never provider keys/tokens/cookies/auth files, raw responses, prompts, responses, summaries, tool payloads, session identifiers where unnecessary, member emails/names, or session JSONL

### Requirement: Subscription and account-usage presentation contract
Subscriptions SHALL expose provider windows with used/remaining percentage or explicit unavailable values, reset times, plan/status, and freshness. Account Usage SHALL expose daily history, requests, cache, provider/model breakdowns, and reported costs only where officially supported; unsupported fields remain explicit unavailable/unsupported rather than zero.

#### Scenario: OpenCode Go Plus limits and usage are displayed separately
- **WHEN** OpenCode Go/Go Plus meters and export aggregates are available
- **THEN** subscriptions expose rolling/weekly/monthly used percentages and reset times while account usage exposes daily request/token/cache/provider/model/cost totals from export

#### Scenario: ChatGPT capabilities are truthful
- **WHEN** ChatGPT/Codex returns rate limits and nullable daily/lifetime token activity
- **THEN** subscriptions and account usage expose limits, reset times, daily tokens, and lifetime/summary tokens when present; unavailable fields remain null/unsupported and no provider/model, request, cache, or cost data is fabricated

#### Scenario: Reported cost is labeled API cost, not subscription charge
- **WHEN** OpenCode export provides reported cost
- **THEN** it is labeled provider-reported API cost/usage estimate and not actual subscription charge, while actual subscription charges remain unavailable

### Requirement: Local project usage filtering and periods
`GET /api/ai-usage` SHALL support bounded `period` (`daily`/`weekly`/`monthly`), inclusive UTC `from`/`to`, and exact `provider`, `model`, `project`, `worktree`, and optional `session` filters for `project_usage`. Invalid/unknown parameters SHALL return HTTP 400 structured JSON errors and filters MUST NOT fabricate unsupported account data.

#### Scenario: Period selection aggregates project usage
- **WHEN** a client requests daily, weekly, or monthly periods with a valid UTC date range
- **THEN** project_usage aggregates matching published local daily buckets into the requested UTC period and summary consistently

#### Scenario: Exact filters narrow local project usage
- **WHEN** provider, model, project, worktree, or session filters are supplied
- **THEN** only matching local project rows contribute to project_usage summary/buckets/breakdowns without heuristic association or applying local project filters to unrelated account-wide rows

#### Scenario: Invalid query is rejected
- **WHEN** a client supplies an unsupported period, malformed date, reversed/out-of-bounds range, control characters, or unknown query parameters
- **THEN** the API returns HTTP 400 with structured JSON error and changes no cached state

#### Scenario: Genuine zero local range is available zero
- **WHEN** local usage monitoring is available and matching filters have no events in the selected range
- **THEN** project_usage reports available zero counters and summaries, while disabled/unavailable local monitoring remains null/unavailable

### Requirement: AI usage API compatibility and fixtures
The API SHALL preserve existing endpoints and older-collector compatibility when `get_ai_usage` is unsupported. Automated tests SHALL use fixture bridge snapshots and mock collector sockets to verify scope separation, provider capabilities/unsupported fields, filters/periods/errors, cost/limit semantics, states, provenance, and private-content exclusion.

#### Scenario: AI usage API fixture matrix is tested
- **WHEN** API and collector test suites run
- **THEN** they verify all required hybrid usage states, scope separation, filtering, compatibility, and privacy cases using temporary local fixtures

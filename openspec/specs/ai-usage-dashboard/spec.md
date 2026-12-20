# ai-usage-dashboard Specification

## Purpose

Defines the read-only four-section AI Usage dashboard (Subscriptions, Account Usage, Project Usage, Integrations) backed by real API data with scope separation, filters, progress/reset indicators, breakdowns, truthfulness, and credential/privacy boundaries.

## Requirements

### Requirement: Real API-backed four-section AI Usage page
The AI Usage page SHALL fetch `GET /api/ai-usage` using `PUBLIC_API_BASE_URL` when configured or same-origin otherwise, and MUST NOT display placeholder metrics, demo badges, mock sessions, fabricated limits, or invented costs. It SHALL expose loading, error/retry, refresh, and filter controls and present four clearly labeled sections: Subscriptions, Account Usage, Project Usage, and Integrations.

#### Scenario: Real hybrid usage data renders
- **WHEN** the AI Usage page opens while the API returns a fresh available usage snapshot
- **THEN** the page renders subscriptions, account usage, project usage, and integrations from the API without demo or placeholder content

#### Scenario: Request fails or loads initially
- **WHEN** the `/api/ai-usage` request fails/times out or the first request is pending
- **THEN** the page shows an unavailable/error with retry or a visible loading state and does not claim zero usage or limits

#### Scenario: Read-only controls only
- **WHEN** a developer views the AI Usage page
- **THEN** the only controls are navigation, refresh/retry, and non-mutating filters; there are no provider login, credential, reset-credit, agent-control, or mutation actions

### Requirement: Subscriptions section
The Subscriptions section SHALL show OpenCode Go Plus and ChatGPT Plus subscription usage limits with progress bars, used/remaining percentages, reset times/countdowns, plan/connection/freshness status, and explicit unavailable/unsupported/disabled states per provider. It MUST NOT display fabricated limits or percentages when provider data is unavailable.

#### Scenario: OpenCode Go Plus meters render
- **WHEN** the API provides OpenCode Go/Go Plus rolling 5-hour, weekly, and monthly meters
- **THEN** the Subscriptions section shows each window's used percentage progress bar, reset time/countdown, and status

#### Scenario: ChatGPT limits render returned buckets
- **WHEN** the API provides ChatGPT/Codex rate-limit buckets with used percentage, window duration, and reset time
- **THEN** the section renders those returned windows/buckets without assuming windows the provider did not return

#### Scenario: Unavailable provider limits remain truthful
- **WHEN** a provider is disabled, unauthenticated, rate-limited, unsupported, or returns missing limits
- **THEN** its subscription card shows connection/freshness/error/sanitized unavailable state and no `0%` or fabricated reset time

### Requirement: Account Usage section
The Account Usage section SHALL render provider-wide daily token history, provider/model breakdown, request counts, cache statistics, and reported costs only where officially supported by the provider, with explicit unavailable/unsupported fields otherwise. It SHALL visibly distinguish account-wide usage from locally observed project usage and MUST NOT sum them.

#### Scenario: OpenCode account usage renders
- **WHEN** the API provides OpenCode workspace daily token/request/cache/provider/model/cost aggregates
- **THEN** the Account Usage section renders daily history, token/cache/request totals, provider/model breakdown, and reported cost labeled as API usage estimate rather than subscription charge

#### Scenario: ChatGPT partial account usage renders truthfully
- **WHEN** the API provides ChatGPT daily token buckets and lifetime/summary tokens but unsupported provider/model/request/cache/cost fields
- **THEN** available token activity and lifetime values render while unsupported fields are explicitly labeled unsupported/unavailable, not zero

#### Scenario: Account usage is not combined with local usage
- **WHEN** both account-wide provider usage and local Pi usage are present
- **THEN** the page keeps their totals separate and does not show a combined total across scopes

### Requirement: Project Usage section
The Project Usage section SHALL render locally observed Pi usage by project, worktree, session, and model with date-range and period filters, token/cache/request/cost summary cards, daily/weekly/monthly chart or history views, and exact project/worktree/session associations. It SHALL label values as locally observed/limited to opted-in participating projects and keep unmatched workspaces explicit.

#### Scenario: Local project workspace breakdown renders
- **WHEN** the API returns local project usage with project/worktree/session/model dimensions
- **THEN** the section shows project and worktree groupings, session count/usage where available, model breakdown, period selector, and date-range filters derived from API values

#### Scenario: Filters apply to local project usage
- **WHEN** a developer selects period, date range, provider, model, project, worktree, or session filters
- **THEN** the page requests matching API query parameters and renders updated project usage while keeping account-wide sections clearly scoped

#### Scenario: Unmatched local workspace stays explicit
- **WHEN** local usage has no exact project/worktree match
- **THEN** the page lists it as unmatched workspace usage rather than attaching it to a nearby project

#### Scenario: Local unavailable or zero state is truthful
- **WHEN** local Pi monitoring is disabled/unavailable/empty in the selected range
- **THEN** the section distinguishes disabled/unavailable from available zero usage for participating projects and does not claim uninstrumented projects have zero usage

### Requirement: Integrations section
The Integrations section SHALL show each provider adapter and local Pi integration with enabled/disabled state, last attempted/successful synchronization, freshness, supported/unsupported/unavailable capabilities, and sanitized error messages. It MUST NOT expose credentials, auth files, raw provider responses, member identities, or controls that initiate provider login/reset/agent actions.

#### Scenario: Integration health status renders
- **WHEN** the API reports provider/local integration metadata
- **THEN** each integration displays enabled/disabled, last sync, freshness, capability availability, and sanitized error/rate-limit/backoff state

#### Scenario: Unsupported capabilities are explicit
- **WHEN** a provider does not support a capability such as ChatGPT provider/model breakdown or reported costs
- **THEN** the Integrations section lists that capability as unsupported/unavailable rather than implying it is zero or missing due to an error

#### Scenario: Credentials and private data are absent
- **WHEN** integration states are rendered
- **THEN** no provider tokens, cookies, auth file paths, raw errors/bodies, member emails, prompts, transcripts, or tool payloads appear in the DOM or client state

### Requirement: Scope, cost, provenance, and freshness labeling
The page SHALL clearly label account-wide provider usage versus locally observed project usage, estimated/provider-reported API cost versus actual subscription charges, reset countdowns/freshness timestamps, and host/container provenance. It SHALL distinguish available, available-empty, partial, stale, truncated, disabled, unavailable, unsupported, and disconnected collector states without conflating them.

#### Scenario: Cost versus subscription charge labeling is explicit
- **WHEN** monetary values are displayed
- **THEN** they are labeled as provider-reported API usage cost/estimate where supported, actual subscription charges are shown as unavailable/not collected, and unavailable cost is not displayed as `$0`

#### Scenario: Stale, partial, and disconnected states are visible
- **WHEN** the API reports stale publisher freshness, partial/truncated history, or collector disconnect with cached data
- **THEN** the affected section shows visible stale/partial/truncated/disconnected notices with age or sanitized error while retaining cached values truthfully

#### Scenario: Provenance and opt-in coverage are labeled
- **WHEN** data from host/container provenance or opted-in local projects is displayed
- **THEN** the page labels provenance and states that local project usage covers only participating opted-in projects

### Requirement: AI Usage dashboard tests
Automated frontend tests SHALL cover strict parsing of scope-separated responses, formatting of tokens/costs/percentages/reset countdowns, provider capability/unsupported rendering, filter/period query construction, four-section rendering, progress bars/charts/breakdowns, cost-versus-subscription labeling, freshness/staleness/partial/disabled/unavailable/disconnected states, provenance, read-only controls, and absence of mock/credential/PII content using deterministic fixtures.

#### Scenario: AI Usage UI state matrix is tested
- **WHEN** the frontend test suite runs
- **THEN** it verifies all required hybrid dashboard states, sections, provider fixtures, filters, labels, and privacy behavior using synthetic data

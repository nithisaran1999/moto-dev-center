//! Shared contracts for locally observed Pi AI usage metadata.

use serde::{Deserialize, Serialize};

use crate::{CollectionEnvironment, SnapshotFreshness};

/// Version of the Pi local usage event schema.
pub const AI_USAGE_SCHEMA_VERSION: u32 = 1;
/// Default retention for locally observed usage metadata in days.
pub const DEFAULT_AI_USAGE_RETENTION_DAYS: u32 = 90;
/// Minimum accepted local usage retention in days.
pub const MIN_AI_USAGE_RETENTION_DAYS: u32 = 1;
/// Maximum accepted local usage retention in days.
pub const MAX_AI_USAGE_RETENTION_DAYS: u32 = 3650;
/// Default maximum local usage event files processed per scan.
pub const DEFAULT_AI_USAGE_MAX_RECORDS: usize = 1000;
/// Hard maximum local usage event files processed per scan.
pub const MAX_AI_USAGE_MAX_RECORDS: usize = 10_000;
/// Default maximum individual local usage event file bytes.
pub const DEFAULT_AI_USAGE_MAX_EVENT_BYTES: usize = 4096;
/// Default local usage scan time budget in milliseconds.
pub const DEFAULT_AI_USAGE_TIMEOUT_MS: u64 = 250;
/// Maximum local usage scan time budget in milliseconds.
pub const MAX_AI_USAGE_TIMEOUT_MS: u64 = 5000;
/// Version of the dedicated hybrid AI usage bridge snapshot schema.
pub const AI_USAGE_BRIDGE_SCHEMA_VERSION: u32 = 1;
/// Fixed snapshot filename in the dedicated AI usage bridge directory.
pub const AI_USAGE_BRIDGE_FILE_NAME: &str = "snapshot.json";
/// Default maximum dedicated AI usage bridge snapshot bytes.
pub const DEFAULT_AI_USAGE_MAX_FILE_BYTES: usize = 262_144;
/// Hard maximum dedicated AI usage bridge snapshot bytes.
pub const MAX_AI_USAGE_MAX_FILE_BYTES: usize = 1_048_576;
/// Provider identifier for OpenCode Go / Go Plus.
pub const AI_USAGE_PROVIDER_OPENCODE: &str = "opencode_go";
/// Provider identifier for ChatGPT / Codex App Server.
pub const AI_USAGE_PROVIDER_CODEX: &str = "chatgpt_codex";
/// Integration identifier for locally observed Pi usage.
pub const AI_USAGE_INTEGRATION_LOCAL: &str = "pi_local";
/// Fixed UTC bucket marker for local usage summaries.
pub const AI_USAGE_BUCKET_TIMEZONE: &str = "utc";
/// Coverage marker for opt-in participating Pi projects.
pub const AI_USAGE_COVERAGE: &str = "opt_in_participating_projects";

const MAX_ID_LEN: usize = 128;
const MAX_PATH_LEN: usize = 4096;
const MAX_NAME_LEN: usize = 256;
const MAX_PROVIDER_LEN: usize = 128;
const MAX_MODEL_LEN: usize = 256;
const MAX_TOKEN_COUNT: u64 = 1_000_000_000_000;
const MAX_COST_NANO_USD: u64 = 1_000_000_000_000_000_000;

/// Verified Pi usage source kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsageSourceKind {
    /// Finalized assistant response.
    AssistantMessage,
    /// Tool-result nested model usage.
    ToolResult,
    /// Compaction summary model response.
    CompactionSummary,
    /// Branch summary model response.
    BranchSummary,
}

impl AiUsageSourceKind {
    /// All source kinds exposed by verified Pi extension events.
    #[must_use]
    pub fn all() -> Vec<Self> {
        vec![
            Self::AssistantMessage,
            Self::ToolResult,
            Self::CompactionSummary,
            Self::BranchSummary,
        ]
    }
}

/// Cost basis recorded for usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsageCostBasis {
    /// Catalog-derived API cost estimate.
    CatalogEstimate,
    /// Provider-reported API cost amount.
    ProviderReported,
    /// Aggregated bucket contains both catalog and provider-reported costs.
    Mixed,
    /// Cost was not available or invalid.
    Unavailable,
}

/// Availability of aggregated cost values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsageCostStatus {
    /// All matched records had valid costs.
    Available,
    /// Some matched records had valid costs and some did not.
    Partial,
    /// No matched records had valid costs.
    Unavailable,
}

/// Workspace association for usage rows.
pub use crate::collector::AgentWorkspaceMatch as AiUsageWorkspaceMatch;

/// Strict local usage event written by the opt-in Pi extension and ingested later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageEventRecord {
    /// Event schema version.
    pub schema_version: u32,
    /// Opaque deterministic deduplication identifier.
    pub event_id: String,
    /// Agent integration identifier (`pi`).
    pub agent_type: String,
    /// Verified usage source kind.
    pub source_kind: AiUsageSourceKind,
    /// Canonical workspace path.
    pub workspace_path: String,
    /// Opaque hashed session identifier for local session grouping/filtering.
    pub session_key: String,
    /// Time usage occurred in milliseconds since Unix epoch.
    pub occurred_at_unix_ms: u64,
    /// Time the extension observed/wrote the event in milliseconds since Unix epoch.
    pub observed_at_unix_ms: u64,
    /// Provider identifier when attributable.
    pub provider: Option<String>,
    /// Model identifier when attributable.
    pub model: Option<String>,
    /// Input tokens.
    pub input_tokens: u64,
    /// Output tokens (includes reasoning/image subsets).
    pub output_tokens: u64,
    /// Cache-read tokens.
    pub cache_read_tokens: u64,
    /// Cache-write tokens.
    pub cache_write_tokens: u64,
    /// Optional reasoning token subset (not added to total).
    pub reasoning_tokens: Option<u64>,
    /// Optional cost amount in nano-USD.
    pub cost_nano_usd: Option<u64>,
    /// Cost basis for the amount or unavailable.
    pub cost_basis: AiUsageCostBasis,
    /// Model request count contributed by this record (0 or 1).
    pub request_count: u64,
}

impl AiUsageEventRecord {
    /// Validate schema version, bounds, timestamps, cost consistency, and totals.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != AI_USAGE_SCHEMA_VERSION {
            return Err("unsupported usage event schema version".to_owned());
        }
        validate_identifier("event_id", &self.event_id, MAX_ID_LEN)?;
        if self.agent_type != "pi" {
            return Err("unsupported usage agent_type".to_owned());
        }
        validate_path("workspace_path", &self.workspace_path)?;
        validate_identifier("session_key", &self.session_key, MAX_ID_LEN)?;
        validate_optional_string("provider", self.provider.as_deref(), MAX_PROVIDER_LEN)?;
        validate_optional_string("model", self.model.as_deref(), MAX_MODEL_LEN)?;
        if self.occurred_at_unix_ms == 0 || self.observed_at_unix_ms == 0 {
            return Err("usage timestamps must be greater than zero".to_owned());
        }
        if self.occurred_at_unix_ms > self.observed_at_unix_ms.saturating_add(300_000) {
            return Err("usage occurred timestamp is too far in the future".to_owned());
        }
        for value in [
            self.input_tokens,
            self.output_tokens,
            self.cache_read_tokens,
            self.cache_write_tokens,
        ] {
            if value > MAX_TOKEN_COUNT {
                return Err("usage token count exceeds bound".to_owned());
            }
        }
        let _ = self
            .total_tokens_checked()
            .ok_or_else(|| "usage token total overflowed".to_owned())?;
        if let Some(reasoning) = self.reasoning_tokens {
            if reasoning > self.output_tokens {
                return Err("reasoning tokens must be a subset of output tokens".to_owned());
            }
        }
        match (self.cost_nano_usd, self.cost_basis) {
            (
                Some(amount),
                AiUsageCostBasis::CatalogEstimate | AiUsageCostBasis::ProviderReported,
            ) => {
                if amount > MAX_COST_NANO_USD {
                    return Err("usage cost exceeds bound".to_owned());
                }
            }
            (None, AiUsageCostBasis::Unavailable) => {}
            _ => return Err("usage cost amount and basis are inconsistent".to_owned()),
        }
        if self.request_count > 1 {
            return Err("usage request count must be zero or one".to_owned());
        }
        match self.source_kind {
            AiUsageSourceKind::AssistantMessage
            | AiUsageSourceKind::CompactionSummary
            | AiUsageSourceKind::BranchSummary => {
                if self.request_count != 1 {
                    return Err("assistant and summary usage must have request_count 1".to_owned());
                }
            }
            AiUsageSourceKind::ToolResult => {
                if self.request_count != 0 {
                    return Err("tool-result usage must have request_count 0".to_owned());
                }
            }
        }
        Ok(())
    }

    /// Sum of the four mutually exclusive token counters.
    #[must_use]
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }

    fn total_tokens_checked(&self) -> Option<u64> {
        self.input_tokens
            .checked_add(self.output_tokens)?
            .checked_add(self.cache_read_tokens)?
            .checked_add(self.cache_write_tokens)
    }
}

/// Aggregated UTC daily local usage row with exact project/worktree dimensions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageDailyRow {
    /// UTC calendar day (`YYYY-MM-DD`).
    pub day: String,
    /// Source kind dimension.
    pub source_kind: AiUsageSourceKind,
    /// Provider dimension.
    pub provider: Option<String>,
    /// Model dimension.
    pub model: Option<String>,
    /// Canonical workspace path for matched or unmatched rows.
    pub workspace_path: Option<String>,
    /// Opaque hashed local session identifier.
    pub session_key: Option<String>,
    /// Exact workspace association kind.
    pub workspace_match: AiUsageWorkspaceMatch,
    /// Owning project name when matched.
    pub project_name: Option<String>,
    /// Owning project main path when matched.
    pub project_path: Option<String>,
    /// Linked worktree path when matched to a worktree.
    pub worktree_path: Option<String>,
    /// Branch name when matched and not detached.
    pub branch: Option<String>,
    /// Input token total.
    pub input_tokens: u64,
    /// Output token total.
    pub output_tokens: u64,
    /// Cache-read token total.
    pub cache_read_tokens: u64,
    /// Cache-write token total.
    pub cache_write_tokens: u64,
    /// Optional reasoning token subset total.
    pub reasoning_tokens: Option<u64>,
    /// Derived total token count.
    pub total_tokens: u64,
    /// Model request total.
    pub request_count: u64,
    /// Cost total in nano-USD when any valid cost was gathered.
    pub cost_nano_usd: Option<u64>,
    /// Cost availability status.
    pub cost_status: AiUsageCostStatus,
    /// Cost basis.
    pub cost_basis: AiUsageCostBasis,
}

impl AiUsageDailyRow {
    /// Validate row bounds, day format, token totals, and cost consistency.
    pub fn validate(&self) -> Result<(), String> {
        validate_day(&self.day)?;
        validate_optional_string("provider", self.provider.as_deref(), MAX_PROVIDER_LEN)?;
        validate_optional_string("model", self.model.as_deref(), MAX_MODEL_LEN)?;
        validate_optional_string(
            "workspace_path",
            self.workspace_path.as_deref(),
            MAX_PATH_LEN,
        )?;
        validate_optional_string("project_name", self.project_name.as_deref(), MAX_NAME_LEN)?;
        validate_optional_string("project_path", self.project_path.as_deref(), MAX_PATH_LEN)?;
        validate_optional_string("worktree_path", self.worktree_path.as_deref(), MAX_PATH_LEN)?;
        validate_optional_string("branch", self.branch.as_deref(), MAX_NAME_LEN)?;
        for value in [
            self.input_tokens,
            self.output_tokens,
            self.cache_read_tokens,
            self.cache_write_tokens,
        ] {
            if value > MAX_TOKEN_COUNT {
                return Err("usage row token count exceeds bound".to_owned());
            }
        }
        let total = self
            .input_tokens
            .checked_add(self.output_tokens)
            .and_then(|value| value.checked_add(self.cache_read_tokens))
            .and_then(|value| value.checked_add(self.cache_write_tokens))
            .ok_or_else(|| "usage row token total overflowed".to_owned())?;
        if total != self.total_tokens {
            return Err("usage row total_tokens mismatch".to_owned());
        }
        if let Some(reasoning) = self.reasoning_tokens {
            if reasoning > self.output_tokens {
                return Err("usage row reasoning tokens exceed output tokens".to_owned());
            }
        }
        if self.request_count > MAX_TOKEN_COUNT {
            return Err("usage row request count exceeds bound".to_owned());
        }
        match (self.cost_nano_usd, self.cost_status) {
            (Some(amount), AiUsageCostStatus::Available | AiUsageCostStatus::Partial) => {
                if amount > MAX_COST_NANO_USD {
                    return Err("usage row cost exceeds bound".to_owned());
                }
            }
            (None, AiUsageCostStatus::Unavailable) => {}
            _ => return Err("usage row cost amount and status are inconsistent".to_owned()),
        }
        if matches!(self.cost_basis, AiUsageCostBasis::Unavailable)
            && self.cost_status != AiUsageCostStatus::Unavailable
        {
            return Err("unavailable cost basis requires unavailable cost status".to_owned());
        }
        Ok(())
    }
}

/// Aggregated cost values with explicit availability and basis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageCostSummary {
    /// Availability of cost values.
    pub status: AiUsageCostStatus,
    /// Basis of included cost values.
    pub basis: AiUsageCostBasis,
    /// Sum of valid costs in nano-USD when any valid value exists.
    pub total_nano_usd: Option<u64>,
}

impl AiUsageCostSummary {
    /// Build an unavailable cost summary.
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            status: AiUsageCostStatus::Unavailable,
            basis: AiUsageCostBasis::Unavailable,
            total_nano_usd: None,
        }
    }
}

/// Token/request/cost metric bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageMetrics {
    /// Input token total.
    pub input_tokens: u64,
    /// Output token total.
    pub output_tokens: u64,
    /// Cache-read token total.
    pub cache_read_tokens: u64,
    /// Cache-write token total.
    pub cache_write_tokens: u64,
    /// Total token sum.
    pub total_tokens: u64,
    /// Model request total.
    pub request_count: u64,
    /// Derived cache hit ratio, or null when prompt-side denominator is zero.
    pub cache_hit_ratio: Option<f64>,
    /// Estimated/provider-reported API cost summary.
    pub cost: AiUsageCostSummary,
}

/// Aggregated usage summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageSummary {
    /// Summary metric availability/status (plain marker retained for reuse).
    pub status: String,
    /// Aggregated metrics.
    #[serde(flatten)]
    pub metrics: AiUsageMetrics,
}

/// History bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageBucket {
    /// Bucket start identifier (`YYYY-MM-DD`, `YYYY-Www`, or `YYYY-MM`).
    pub bucket_start: String,
    /// Human-readable bucket label.
    pub label: String,
    /// Aggregated metrics.
    #[serde(flatten)]
    pub metrics: AiUsageMetrics,
}

/// Provider/model/project/worktree breakdown row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageBreakdown {
    /// Provider dimension.
    pub provider: Option<String>,
    /// Model dimension.
    pub model: Option<String>,
    /// Project name dimension.
    pub project_name: Option<String>,
    /// Project main path dimension.
    pub project_path: Option<String>,
    /// Linked worktree path dimension.
    pub worktree_path: Option<String>,
    /// Branch dimension.
    pub branch: Option<String>,
    /// Workspace path for matched or unmatched rows.
    pub workspace_path: Option<String>,
    /// Opaque hashed local session identifier dimension.
    pub session_key: Option<String>,
    /// Workspace association kind.
    pub workspace_match: Option<AiUsageWorkspaceMatch>,
    /// Aggregated metrics.
    #[serde(flatten)]
    pub metrics: AiUsageMetrics,
}

/// Available exact filter values from local usage rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageAvailableFilters {
    /// Provider filter values.
    pub providers: Vec<String>,
    /// Model filter values.
    pub models: Vec<String>,
    /// Project filter values.
    pub projects: Vec<String>,
    /// Worktree filter values.
    pub worktrees: Vec<String>,
    /// Local session key filter values.
    pub sessions: Vec<String>,
}

/// Source of AI usage bridge metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsageSource {
    /// Dedicated bridge not configured or disabled.
    Disabled,
    /// Dedicated restricted AI usage bridge snapshot.
    Bridge,
}

/// Availability/status of an AI usage provider, section, or integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsageAvailability {
    /// Explicitly disabled by opt-in configuration.
    Disabled,
    /// Fresh and available.
    Available,
    /// Partially available, bounded, or truncated.
    Partial,
    /// Configured capability is unavailable due to error/missing configuration.
    Unavailable,
    /// Provider does not expose the requested capability.
    Unsupported,
}

/// Subscription limit window for a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageLimitWindow {
    /// Stable window key (e.g. rolling, weekly, monthly, or returned bucket id).
    pub key: String,
    /// Human-readable window label.
    pub label: String,
    /// Provider-reported status (e.g. ok, rate-limited, unknown).
    pub status: String,
    /// Used percentage when reported.
    pub used_percent: Option<f64>,
    /// Remaining percentage when used percent is known.
    pub remaining_percent: Option<f64>,
    /// Reset time as Unix seconds when reported.
    pub resets_at_unix_sec: Option<u64>,
    /// Window duration in minutes when reported.
    pub window_duration_minutes: Option<u32>,
}

/// Provider subscription limit section entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageSubscriptionProvider {
    /// Provider identifier (`opencode_go`, `chatgpt_codex`).
    pub provider: String,
    /// Whether this provider integration is enabled.
    pub enabled: bool,
    /// Provider integration availability.
    pub availability: AiUsageAvailability,
    /// Provider snapshot freshness.
    pub freshness: SnapshotFreshness,
    /// Last successful sync timestamp.
    pub last_sync_unix_ms: Option<u64>,
    /// Optional plan identifier/label.
    pub plan: Option<String>,
    /// Limit windows.
    pub windows: Vec<AiUsageLimitWindow>,
    /// Capabilities not supported by this provider.
    pub unsupported_fields: Vec<String>,
    /// Sanitized failure/rate-limit/backoff reason.
    pub error: Option<String>,
}

/// Subscriptions section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageSubscriptionsSection {
    /// Provider subscription entries.
    pub providers: Vec<AiUsageSubscriptionProvider>,
}

/// Provider-reported account-wide daily usage row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageAccountDailyRow {
    /// UTC day (`YYYY-MM-DD`).
    pub day: String,
    /// Provider/model identifiers when the provider supports them.
    pub provider_name: Option<String>,
    /// Model identifier when the provider supports it.
    pub model: Option<String>,
    /// Request count when the provider reports it.
    pub requests: Option<u64>,
    /// Total token count when reported as a single aggregate.
    pub total_tokens: Option<u64>,
    /// Input token count when reported.
    pub input_tokens: Option<u64>,
    /// Output token count when reported.
    pub output_tokens: Option<u64>,
    /// Cache-read token count when reported.
    pub cache_read_tokens: Option<u64>,
    /// Cache-write 5-minute token count when reported.
    pub cache_write_tokens_5m: Option<u64>,
    /// Cache-write 1-hour token count when reported.
    pub cache_write_tokens_1h: Option<u64>,
    /// Combined cache-write token count when reported/derived.
    pub cache_write_tokens: Option<u64>,
    /// Reported cost in nano-USD when available.
    pub cost_nano_usd: Option<u64>,
    /// Cost availability state.
    pub cost_status: AiUsageCostStatus,
    /// Cost basis.
    pub cost_basis: AiUsageCostBasis,
}

/// Optional ChatGPT/Codex account summary metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageAccountSummary {
    /// Lifetime tokens when returned.
    pub lifetime_tokens: Option<u64>,
    /// Peak daily tokens when returned.
    pub peak_daily_tokens: Option<u64>,
    /// Longest running turn seconds when returned.
    pub longest_running_turn_sec: Option<u64>,
    /// Current streak days when returned.
    pub current_streak_days: Option<u64>,
    /// Longest streak days when returned.
    pub longest_streak_days: Option<u64>,
}

/// Provider account-wide usage entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageAccountProvider {
    /// Provider identifier.
    pub provider: String,
    /// Whether this provider integration is enabled.
    pub enabled: bool,
    /// Account usage availability.
    pub availability: AiUsageAvailability,
    /// Provider snapshot freshness.
    pub freshness: SnapshotFreshness,
    /// Last successful sync timestamp.
    pub last_sync_unix_ms: Option<u64>,
    /// Bounded account-wide daily rows.
    pub daily: Vec<AiUsageAccountDailyRow>,
    /// Optional account summary metrics.
    pub summary: Option<AiUsageAccountSummary>,
    /// Supported fields/capabilities.
    pub supported_fields: Vec<String>,
    /// Unsupported fields/capabilities.
    pub unsupported_fields: Vec<String>,
    /// Sanitized error/rate-limit reason.
    pub error: Option<String>,
}

/// Account-wide usage section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageAccountUsageSection {
    /// Provider account usage entries.
    pub providers: Vec<AiUsageAccountProvider>,
}

/// Locally observed Pi project usage section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageProjectUsageSection {
    /// Local scope availability.
    pub availability: AiUsageAvailability,
    /// Local snapshot freshness.
    pub freshness: SnapshotFreshness,
    /// Opt-in participation coverage marker.
    pub coverage: String,
    /// Local monitoring start timestamp when known.
    pub monitoring_since_unix_ms: Option<u64>,
    /// Earliest included UTC day.
    pub history_start_date: Option<String>,
    /// Latest included UTC day.
    pub history_end_date: Option<String>,
    /// Whether oldest local history rows were trimmed.
    pub history_truncated: bool,
    /// Aggregated local UTC daily rows (include session keys).
    pub daily: Vec<AiUsageDailyRow>,
    /// Whether local history is truncated by collection bounds.
    pub truncated: bool,
    /// Sanitized local input/association error.
    pub error: Option<String>,
}

/// Integration health/status entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageIntegration {
    /// Integration/provider identifier.
    pub id: String,
    /// Whether enabled by opt-in configuration.
    pub enabled: bool,
    /// Integration availability/status.
    pub status: AiUsageAvailability,
    /// Freshness of last successful data.
    pub freshness: SnapshotFreshness,
    /// Last attempt timestamp.
    pub last_attempt_unix_ms: Option<u64>,
    /// Last success timestamp.
    pub last_success_unix_ms: Option<u64>,
    /// Backoff deadline when rate-limited/failing.
    pub backoff_until_unix_ms: Option<u64>,
    /// Supported fields/capabilities.
    pub supported_fields: Vec<String>,
    /// Unsupported fields/capabilities.
    pub unsupported_fields: Vec<String>,
    /// Sanitized error/rate-limit category/message.
    pub error: Option<String>,
}

/// Strict published hybrid AI usage bridge snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageBridgeFile {
    /// Snapshot schema version.
    pub schema_version: u32,
    /// Publisher binary version.
    pub publisher_version: String,
    /// Monotonic sequence number within a publisher run.
    pub sequence: u64,
    /// Publication timestamp.
    pub published_at_unix_ms: u64,
    /// Collection timestamp.
    pub collected_at_unix_ms: u64,
    /// Host/container provenance.
    pub environment: CollectionEnvironment,
    /// Configured retention in days.
    pub retention_days: u32,
    /// Bucket timezone marker (`utc`).
    pub bucket_timezone: String,
    /// Opt-in coverage marker.
    pub coverage: String,
    /// Subscription limit section.
    pub subscriptions: AiUsageSubscriptionsSection,
    /// Account-wide usage section.
    pub account_usage: AiUsageAccountUsageSection,
    /// Local Pi project usage section.
    pub project_usage: AiUsageProjectUsageSection,
    /// Integration states.
    pub integrations: Vec<AiUsageIntegration>,
    /// Whether the published snapshot was truncated.
    pub truncated: bool,
    /// Sanitized publication error when partial/unavailable.
    pub error: Option<String>,
}

impl AiUsageBridgeFile {
    /// Validate schema version, bounds, timestamps, provider entries, rows, and capabilities.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != AI_USAGE_BRIDGE_SCHEMA_VERSION {
            return Err("unsupported AI usage bridge schema version".to_owned());
        }
        validate_required_string("publisher_version", &self.publisher_version, 128)?;
        if self.sequence == 0 {
            return Err("sequence must be greater than zero".to_owned());
        }
        if self.published_at_unix_ms == 0 || self.collected_at_unix_ms == 0 {
            return Err("timestamps must be greater than zero".to_owned());
        }
        if self.retention_days < MIN_AI_USAGE_RETENTION_DAYS
            || self.retention_days > MAX_AI_USAGE_RETENTION_DAYS
        {
            return Err("invalid retention days".to_owned());
        }
        if self.bucket_timezone != AI_USAGE_BUCKET_TIMEZONE {
            return Err("unsupported bucket timezone".to_owned());
        }
        if self.coverage != AI_USAGE_COVERAGE {
            return Err("unsupported coverage marker".to_owned());
        }
        validate_optional_string("error", self.error.as_deref(), 256)?;
        if self.subscriptions.providers.len() > 16
            || self.account_usage.providers.len() > 16
            || self.integrations.len() > 16
        {
            return Err("too many usage provider entries".to_owned());
        }
        for provider in &self.subscriptions.providers {
            validate_provider_id(&provider.provider)?;
            validate_optional_string("plan", provider.plan.as_deref(), 128)?;
            validate_optional_string("error", provider.error.as_deref(), 256)?;
            validate_string_list("unsupported_fields", &provider.unsupported_fields)?;
            if provider.windows.len() > 32 {
                return Err("too many subscription windows".to_owned());
            }
            for window in &provider.windows {
                validate_required_string("window key", &window.key, 128)?;
                validate_required_string("window label", &window.label, 128)?;
                validate_required_string("window status", &window.status, 64)?;
                if let Some(percent) = window.used_percent {
                    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
                        return Err("invalid subscription used_percent".to_owned());
                    }
                }
                if let Some(percent) = window.remaining_percent {
                    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
                        return Err("invalid subscription remaining_percent".to_owned());
                    }
                }
                if let Some(duration) = window.window_duration_minutes {
                    if duration == 0 || duration > 525_600 {
                        return Err("invalid window duration".to_owned());
                    }
                }
            }
        }
        for provider in &self.account_usage.providers {
            validate_provider_id(&provider.provider)?;
            validate_optional_string("error", provider.error.as_deref(), 256)?;
            validate_string_list("supported_fields", &provider.supported_fields)?;
            validate_string_list("unsupported_fields", &provider.unsupported_fields)?;
            if provider.daily.len() > 5000 {
                return Err("too many account daily rows".to_owned());
            }
            for row in &provider.daily {
                validate_day(&row.day)?;
                validate_optional_string("provider_name", row.provider_name.as_deref(), 128)?;
                validate_optional_string("model", row.model.as_deref(), 256)?;
                for value in [
                    row.requests,
                    row.total_tokens,
                    row.input_tokens,
                    row.output_tokens,
                    row.cache_read_tokens,
                    row.cache_write_tokens_5m,
                    row.cache_write_tokens_1h,
                    row.cache_write_tokens,
                    row.cost_nano_usd,
                ]
                .into_iter()
                .flatten()
                {
                    if value > MAX_TOKEN_COUNT {
                        return Err("account daily value exceeds bound".to_owned());
                    }
                }
                match (row.cost_nano_usd, row.cost_status) {
                    (Some(_), AiUsageCostStatus::Available | AiUsageCostStatus::Partial) => {}
                    (None, AiUsageCostStatus::Unavailable) => {}
                    _ => return Err("account daily cost/status mismatch".to_owned()),
                }
            }
            if let Some(summary) = &provider.summary {
                for value in [
                    summary.lifetime_tokens,
                    summary.peak_daily_tokens,
                    summary.longest_running_turn_sec,
                    summary.current_streak_days,
                    summary.longest_streak_days,
                ]
                .into_iter()
                .flatten()
                {
                    if value > MAX_TOKEN_COUNT {
                        return Err("account summary value exceeds bound".to_owned());
                    }
                }
            }
        }
        if self.project_usage.coverage != AI_USAGE_COVERAGE {
            return Err("invalid local project coverage marker".to_owned());
        }
        validate_optional_string("error", self.project_usage.error.as_deref(), 256)?;
        if let Some(day) = &self.project_usage.history_start_date {
            validate_day(day)?;
        }
        if let Some(day) = &self.project_usage.history_end_date {
            validate_day(day)?;
        }
        if self.project_usage.daily.len() > 10_000 {
            return Err("too many local daily rows".to_owned());
        }
        for row in &self.project_usage.daily {
            row.validate()?;
        }
        for integration in &self.integrations {
            validate_provider_id(&integration.id)?;
            validate_optional_string("error", integration.error.as_deref(), 256)?;
            validate_string_list("supported_fields", &integration.supported_fields)?;
            validate_string_list("unsupported_fields", &integration.unsupported_fields)?;
        }
        Ok(())
    }
}

/// Additive collector/API bridge metadata status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageMetadataStatus {
    /// Source of usage metadata.
    pub source: AiUsageSource,
    /// Bridge/snapshot availability.
    pub availability: AiUsageAvailability,
    /// Publisher snapshot freshness.
    pub freshness: SnapshotFreshness,
    /// Publication timestamp.
    pub published_at_unix_ms: Option<u64>,
    /// Snapshot age in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Publisher sequence.
    pub sequence: Option<u64>,
    /// Publisher version.
    pub publisher_version: Option<String>,
    /// Whether usage is partial.
    pub partial: bool,
    /// Whether snapshot is truncated.
    pub truncated: bool,
    /// Whether history was truncated.
    pub history_truncated: bool,
    /// Sanitized error.
    pub error: Option<String>,
    /// Retention days.
    pub retention_days: Option<u32>,
    /// Bucket timezone.
    pub bucket_timezone: Option<String>,
    /// Coverage marker.
    pub coverage: Option<String>,
}

impl AiUsageMetadataStatus {
    /// Build a disabled status when bridge is not configured.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            source: AiUsageSource::Disabled,
            availability: AiUsageAvailability::Disabled,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            history_truncated: false,
            error: None,
            retention_days: None,
            bucket_timezone: None,
            coverage: None,
        }
    }

    /// Build an unavailable bridge status with sanitized reason.
    #[must_use]
    pub fn bridge_unavailable(error: impl Into<String>) -> Self {
        Self {
            source: AiUsageSource::Bridge,
            availability: AiUsageAvailability::Unavailable,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            history_truncated: false,
            error: Some(crate::workspace::sanitize_reason(error.into())),
            retention_days: None,
            bucket_timezone: None,
            coverage: None,
        }
    }
}

/// API aggregation query period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiUsagePeriod {
    /// UTC calendar day.
    Daily,
    /// Monday-based ISO week.
    Weekly,
    /// UTC calendar month.
    Monthly,
}

/// Query parameters echoed in API responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiUsageQueryEcho {
    /// Selected aggregation period.
    pub period: AiUsagePeriod,
    /// Inclusive UTC start date.
    pub from: Option<String>,
    /// Inclusive UTC end date.
    pub to: Option<String>,
    /// Provider filter.
    pub provider: Option<String>,
    /// Model filter.
    pub model: Option<String>,
    /// Project filter.
    pub project: Option<String>,
    /// Worktree filter.
    pub worktree: Option<String>,
    /// Local session key filter.
    pub session: Option<String>,
}

/// Local project usage API section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageProjectUsageResponse {
    /// Local usage availability.
    pub availability: AiUsageAvailability,
    /// Local coverage marker.
    pub coverage: String,
    /// Nullable summary when unavailable/disabled.
    pub summary: Option<AiUsageSummary>,
    /// Requested period buckets.
    pub buckets: Vec<AiUsageBucket>,
    /// Provider/model breakdown.
    pub models: Vec<AiUsageBreakdown>,
    /// Project breakdown.
    pub projects: Vec<AiUsageBreakdown>,
    /// Worktree breakdown.
    pub worktrees: Vec<AiUsageBreakdown>,
    /// Session breakdown.
    pub sessions: Vec<AiUsageBreakdown>,
    /// Available exact filters.
    pub available_filters: AiUsageAvailableFilters,
}

/// Explicit subscription-charge status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiUsageSubscriptionCharges {
    /// Always unavailable because no billing API is accessed.
    pub status: String,
    /// Human-readable reason.
    pub reason: String,
}

impl AiUsageSubscriptionCharges {
    /// Build standard unavailable subscription-charge status.
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            status: "unavailable".to_owned(),
            reason: "no billing API access; actual subscription charges are not collected"
                .to_owned(),
        }
    }
}

/// Response body for `GET /api/ai-usage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiUsageStatusResponse {
    /// Collector connectivity state.
    pub collector: crate::CollectorConnectivity,
    /// Freshness of cached usage snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of cached snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Bridge/publisher metadata.
    pub metadata: AiUsageMetadataStatus,
    /// Query parameters echoed back.
    pub query: AiUsageQueryEcho,
    /// Scope-separated subscription limits.
    pub subscriptions: AiUsageSubscriptionsSection,
    /// Scope-separated account-wide provider usage.
    pub account_usage: AiUsageAccountUsageSection,
    /// Scope-separated local Pi project usage.
    pub project_usage: AiUsageProjectUsageResponse,
    /// Integration states.
    pub integrations: Vec<AiUsageIntegration>,
    /// Explicit subscription-charge status.
    pub subscription_charges: AiUsageSubscriptionCharges,
    /// Truthful coverage/history warnings.
    pub warnings: Vec<String>,
}

fn validate_provider_id(id: &str) -> Result<(), String> {
    validate_required_string("provider id", id, 64)
}

fn validate_required_string(name: &str, value: &str, max_len: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > max_len || value.chars().any(char::is_control) {
        return Err(format!("invalid {name}"));
    }
    Ok(())
}

fn validate_string_list(name: &str, values: &[String]) -> Result<(), String> {
    if values.len() > 64 {
        return Err(format!("too many {name}"));
    }
    for value in values {
        validate_required_string(name, value, 128)?;
    }
    Ok(())
}

fn validate_identifier(name: &str, value: &str, max_len: usize) -> Result<(), String> {
    if value.is_empty()
        || value.len() > max_len
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(format!("invalid {name}"));
    }
    Ok(())
}

fn validate_path(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_PATH_LEN
        || !value.starts_with('/')
        || value.chars().any(char::is_control)
    {
        return Err(format!("invalid {name}"));
    }
    Ok(())
}

fn validate_optional_string(name: &str, value: Option<&str>, max_len: usize) -> Result<(), String> {
    if let Some(value) = value {
        if value.is_empty() || value.len() > max_len || value.chars().any(char::is_control) {
            return Err(format!("invalid {name}"));
        }
    }
    Ok(())
}

/// Validate a `YYYY-MM-DD` UTC day string.
pub fn validate_day(day: &str) -> Result<(), String> {
    if day.len() != 10 || day.as_bytes()[4] != b'-' || day.as_bytes()[7] != b'-' {
        return Err("invalid usage day".to_owned());
    }
    if !day
        .bytes()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return Err("invalid usage day".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> AiUsageEventRecord {
        AiUsageEventRecord {
            schema_version: 1,
            event_id: "a".repeat(64),
            agent_type: "pi".to_owned(),
            source_kind: AiUsageSourceKind::AssistantMessage,
            workspace_path: "/tmp/work".to_owned(),
            session_key: "s".repeat(32),
            occurred_at_unix_ms: 1_700_000_000_000,
            observed_at_unix_ms: 1_700_000_000_100,
            provider: Some("anthropic".to_owned()),
            model: Some("claude-sonnet-4-5".to_owned()),
            input_tokens: 1000,
            output_tokens: 200,
            cache_read_tokens: 500,
            cache_write_tokens: 100,
            reasoning_tokens: Some(50),
            cost_nano_usd: Some(1_234_500),
            cost_basis: AiUsageCostBasis::CatalogEstimate,
            request_count: 1,
        }
    }

    #[test]
    fn usage_event_validates_tokens_cost_and_request_rules() {
        assert!(event().validate().is_ok());
        let mut bad = event();
        bad.reasoning_tokens = Some(201);
        assert!(bad.validate().is_err());
        let mut bad = event();
        bad.cost_nano_usd = None;
        assert!(bad.validate().is_err());
        let mut tool = event();
        tool.source_kind = AiUsageSourceKind::ToolResult;
        tool.request_count = 0;
        assert!(tool.validate().is_ok());
        let mut conflict = event();
        conflict.cost_nano_usd = Some(5);
        conflict.cost_basis = AiUsageCostBasis::Unavailable;
        assert!(conflict.validate().is_err());
    }

    #[test]
    fn usage_event_rejects_unknown_fields_and_agent_type() {
        let mut value = serde_json::to_value(event()).expect("serialize");
        value["prompt"] = serde_json::json!("secret");
        assert!(serde_json::from_value::<AiUsageEventRecord>(value).is_err());
        let mut event = event();
        event.agent_type = "other".to_owned();
        assert!(event.validate().is_err());
    }
}

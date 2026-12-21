export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';
export type AiUsageAvailability =
	'disabled' | 'available' | 'partial' | 'unavailable' | 'unsupported';
export type AiUsagePeriod = 'daily' | 'weekly' | 'monthly';
export type AiUsageCostBasis = 'catalog_estimate' | 'provider_reported' | 'mixed' | 'unavailable';
export type AiUsageCostStatus = 'available' | 'partial' | 'unavailable';
export type AiUsageWorkspaceMatch = 'project' | 'worktree' | 'unmatched';

export interface AiUsageMetadataStatus {
	source: 'disabled' | 'bridge';
	availability: AiUsageAvailability;
	freshness: SnapshotFreshness;
	published_at_unix_ms: number | null;
	snapshot_age_seconds: number | null;
	sequence: number | null;
	publisher_version: string | null;
	partial: boolean;
	truncated: boolean;
	history_truncated: boolean;
	error: string | null;
	retention_days: number | null;
	bucket_timezone: string | null;
	coverage: string | null;
}

export interface AiUsageLimitWindow {
	key: string;
	label: string;
	status: string;
	used_percent: number | null;
	remaining_percent: number | null;
	resets_at_unix_sec: number | null;
	window_duration_minutes: number | null;
}

export interface AiUsageSubscriptionProvider {
	provider: string;
	enabled: boolean;
	availability: AiUsageAvailability;
	freshness: SnapshotFreshness;
	last_sync_unix_ms: number | null;
	plan: string | null;
	windows: AiUsageLimitWindow[];
	unsupported_fields: string[];
	error: string | null;
}

export interface AiUsageAccountDailyRow {
	day: string;
	provider_name: string | null;
	model: string | null;
	requests: number | null;
	total_tokens: number | null;
	input_tokens: number | null;
	output_tokens: number | null;
	cache_read_tokens: number | null;
	cache_write_tokens_5m: number | null;
	cache_write_tokens_1h: number | null;
	cache_write_tokens: number | null;
	cost_nano_usd: number | null;
	cost_status: AiUsageCostStatus;
	cost_basis: AiUsageCostBasis;
}

export interface AiUsageAccountSummary {
	lifetime_tokens: number | null;
	peak_daily_tokens: number | null;
	longest_running_turn_sec: number | null;
	current_streak_days: number | null;
	longest_streak_days: number | null;
}

export interface AiUsageAccountProvider {
	provider: string;
	enabled: boolean;
	availability: AiUsageAvailability;
	freshness: SnapshotFreshness;
	last_sync_unix_ms: number | null;
	daily: AiUsageAccountDailyRow[];
	summary: AiUsageAccountSummary | null;
	supported_fields: string[];
	unsupported_fields: string[];
	error: string | null;
}

export interface AiUsageCostSummary {
	status: AiUsageCostStatus;
	basis: AiUsageCostBasis;
	total_nano_usd: number | null;
}

export interface AiUsageMetrics {
	input_tokens: number;
	output_tokens: number;
	cache_read_tokens: number;
	cache_write_tokens: number;
	total_tokens: number;
	request_count: number;
	cache_hit_ratio: number | null;
	cost: AiUsageCostSummary;
}

export interface AiUsageSummary extends AiUsageMetrics {
	status: string;
}

export interface AiUsageBucket extends AiUsageMetrics {
	bucket_start: string;
	label: string;
}

export interface AiUsageBreakdown extends AiUsageMetrics {
	provider: string | null;
	model: string | null;
	project_name: string | null;
	project_path: string | null;
	worktree_path: string | null;
	branch: string | null;
	workspace_path: string | null;
	session_key: string | null;
	workspace_match: AiUsageWorkspaceMatch | null;
}

export interface AiUsageProjectUsage {
	availability: AiUsageAvailability;
	coverage: string;
	summary: AiUsageSummary | null;
	buckets: AiUsageBucket[];
	models: AiUsageBreakdown[];
	projects: AiUsageBreakdown[];
	worktrees: AiUsageBreakdown[];
	sessions: AiUsageBreakdown[];
	available_filters: {
		providers: string[];
		models: string[];
		projects: string[];
		worktrees: string[];
		sessions: string[];
	};
}

export interface AiUsageIntegration {
	id: string;
	enabled: boolean;
	status: AiUsageAvailability;
	freshness: SnapshotFreshness;
	last_attempt_unix_ms: number | null;
	last_success_unix_ms: number | null;
	backoff_until_unix_ms: number | null;
	supported_fields: string[];
	unsupported_fields: string[];
	error: string | null;
}

export interface AiUsageStatusResponse {
	collector: {
		connected: boolean;
		last_attempt_unix_ms: number | null;
		last_success_unix_ms: number | null;
		last_error: string | null;
	};
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	metadata: AiUsageMetadataStatus;
	query: {
		period: AiUsagePeriod;
		from: string | null;
		to: string | null;
		provider: string | null;
		model: string | null;
		project: string | null;
		worktree: string | null;
		session: string | null;
	};
	subscriptions: { providers: AiUsageSubscriptionProvider[] };
	account_usage: { providers: AiUsageAccountProvider[] };
	project_usage: AiUsageProjectUsage;
	integrations: AiUsageIntegration[];
	subscription_charges: { status: string; reason: string };
	warnings: string[];
}

export interface AiUsageQueryParams {
	period: AiUsagePeriod;
	from: string;
	to: string;
	provider: string;
	model: string;
	project: string;
	worktree: string;
	session: string;
}

export function defaultAiUsageQuery(): AiUsageQueryParams {
	return {
		period: 'daily',
		from: '',
		to: '',
		provider: '',
		model: '',
		project: '',
		worktree: '',
		session: ''
	};
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}
function isNum(value: unknown): value is number {
	return typeof value === 'number' && Number.isFinite(value);
}
function nullableNum(value: unknown): value is number | null {
	return value === null || isNum(value);
}
function nullableStr(value: unknown): value is string | null {
	return value === null || typeof value === 'string';
}
function strArray(value: unknown): value is string[] {
	return Array.isArray(value) && value.every((item) => typeof item === 'string');
}
const AVAILABILITIES: AiUsageAvailability[] = [
	'disabled',
	'available',
	'partial',
	'unavailable',
	'unsupported'
];
const FRESHNESS: SnapshotFreshness[] = ['fresh', 'stale', 'unavailable'];
const COST_BASIS: AiUsageCostBasis[] = [
	'catalog_estimate',
	'provider_reported',
	'mixed',
	'unavailable'
];
const COST_STATUS: AiUsageCostStatus[] = ['available', 'partial', 'unavailable'];

function isAvailability(value: unknown): value is AiUsageAvailability {
	return typeof value === 'string' && AVAILABILITIES.includes(value as AiUsageAvailability);
}
function isFreshness(value: unknown): value is SnapshotFreshness {
	return typeof value === 'string' && FRESHNESS.includes(value as SnapshotFreshness);
}
function isCost(value: unknown): boolean {
	return (
		isRecord(value) &&
		COST_STATUS.includes(value.status as AiUsageCostStatus) &&
		COST_BASIS.includes(value.basis as AiUsageCostBasis) &&
		nullableNum(value.total_nano_usd)
	);
}
function isMetrics(value: unknown): boolean {
	return (
		isRecord(value) &&
		isNum(value.input_tokens) &&
		isNum(value.output_tokens) &&
		isNum(value.cache_read_tokens) &&
		isNum(value.cache_write_tokens) &&
		isNum(value.total_tokens) &&
		isNum(value.request_count) &&
		(value.cache_hit_ratio === null || isNum(value.cache_hit_ratio)) &&
		isCost(value.cost)
	);
}
function isLimitWindow(value: unknown): boolean {
	return (
		isRecord(value) &&
		typeof value.key === 'string' &&
		typeof value.label === 'string' &&
		typeof value.status === 'string' &&
		nullableNum(value.used_percent) &&
		nullableNum(value.remaining_percent) &&
		nullableNum(value.resets_at_unix_sec) &&
		nullableNum(value.window_duration_minutes)
	);
}
function isSubscriptionProvider(value: unknown): boolean {
	return (
		isRecord(value) &&
		typeof value.provider === 'string' &&
		typeof value.enabled === 'boolean' &&
		isAvailability(value.availability) &&
		isFreshness(value.freshness) &&
		nullableNum(value.last_sync_unix_ms) &&
		nullableStr(value.plan) &&
		Array.isArray(value.windows) &&
		value.windows.every(isLimitWindow) &&
		strArray(value.unsupported_fields) &&
		nullableStr(value.error)
	);
}
function isAccountRow(value: unknown): boolean {
	if (!isRecord(value) || typeof value.day !== 'string') return false;
	for (const key of ['provider_name', 'model'] as const) {
		if (!nullableStr(value[key])) return false;
	}
	for (const key of [
		'requests',
		'total_tokens',
		'input_tokens',
		'output_tokens',
		'cache_read_tokens',
		'cache_write_tokens_5m',
		'cache_write_tokens_1h',
		'cache_write_tokens',
		'cost_nano_usd'
	] as const) {
		if (!nullableNum(value[key])) return false;
	}
	return (
		COST_STATUS.includes(value.cost_status as AiUsageCostStatus) &&
		COST_BASIS.includes(value.cost_basis as AiUsageCostBasis)
	);
}
function isAccountProvider(value: unknown): boolean {
	if (!isRecord(value)) return false;
	if (
		typeof value.provider !== 'string' ||
		typeof value.enabled !== 'boolean' ||
		!isAvailability(value.availability) ||
		!isFreshness(value.freshness) ||
		!nullableNum(value.last_sync_unix_ms) ||
		!Array.isArray(value.daily) ||
		!value.daily.every(isAccountRow) ||
		!strArray(value.supported_fields) ||
		!strArray(value.unsupported_fields) ||
		!nullableStr(value.error)
	) {
		return false;
	}
	const summary = value.summary;
	if (summary === null) return true;
	return (
		isRecord(summary) &&
		nullableNum(summary.lifetime_tokens) &&
		nullableNum(summary.peak_daily_tokens) &&
		nullableNum(summary.longest_running_turn_sec) &&
		nullableNum(summary.current_streak_days) &&
		nullableNum(summary.longest_streak_days)
	);
}
function isBreakdown(value: unknown): boolean {
	return (
		isRecord(value) &&
		isMetrics(value) &&
		[
			'provider',
			'model',
			'project_name',
			'project_path',
			'worktree_path',
			'branch',
			'workspace_path',
			'session_key'
		].every((key) => nullableStr(value[key])) &&
		(value.workspace_match === null ||
			(typeof value.workspace_match === 'string' &&
				['project', 'worktree', 'unmatched'].includes(value.workspace_match)))
	);
}
function isIntegration(value: unknown): boolean {
	return (
		isRecord(value) &&
		typeof value.id === 'string' &&
		typeof value.enabled === 'boolean' &&
		isAvailability(value.status) &&
		isFreshness(value.freshness) &&
		nullableNum(value.last_attempt_unix_ms) &&
		nullableNum(value.last_success_unix_ms) &&
		nullableNum(value.backoff_until_unix_ms) &&
		strArray(value.supported_fields) &&
		strArray(value.unsupported_fields) &&
		nullableStr(value.error)
	);
}

export function parseAiUsageResponse(value: unknown): AiUsageStatusResponse | null {
	if (!isRecord(value)) return null;
	if (!isRecord(value.collector) || typeof value.collector.connected !== 'boolean') return null;
	if (
		!nullableNum(value.collector.last_attempt_unix_ms) ||
		!nullableNum(value.collector.last_success_unix_ms) ||
		!nullableStr(value.collector.last_error) ||
		!isFreshness(value.freshness) ||
		!nullableNum(value.snapshot_age_seconds) ||
		!isRecord(value.metadata) ||
		!['disabled', 'bridge'].includes(String(value.metadata.source)) ||
		!isAvailability(value.metadata.availability) ||
		!isFreshness(value.metadata.freshness) ||
		!nullableNum(value.metadata.published_at_unix_ms) ||
		!nullableNum(value.metadata.snapshot_age_seconds) ||
		!nullableNum(value.metadata.sequence) ||
		!nullableStr(value.metadata.publisher_version) ||
		typeof value.metadata.partial !== 'boolean' ||
		typeof value.metadata.truncated !== 'boolean' ||
		typeof value.metadata.history_truncated !== 'boolean' ||
		!nullableStr(value.metadata.error) ||
		!nullableNum(value.metadata.retention_days) ||
		!nullableStr(value.metadata.bucket_timezone) ||
		!nullableStr(value.metadata.coverage)
	) {
		return null;
	}
	if (
		!isRecord(value.query) ||
		!['daily', 'weekly', 'monthly'].includes(String(value.query.period))
	) {
		return null;
	}
	for (const key of [
		'from',
		'to',
		'provider',
		'model',
		'project',
		'worktree',
		'session'
	] as const) {
		if (!nullableStr(value.query[key])) return null;
	}
	if (
		!isRecord(value.subscriptions) ||
		!Array.isArray(value.subscriptions.providers) ||
		!value.subscriptions.providers.every(isSubscriptionProvider) ||
		!isRecord(value.account_usage) ||
		!Array.isArray(value.account_usage.providers) ||
		!value.account_usage.providers.every(isAccountProvider)
	) {
		return null;
	}
	const project = value.project_usage;
	if (
		!isRecord(project) ||
		!isAvailability(project.availability) ||
		typeof project.coverage !== 'string' ||
		(project.summary !== null &&
			(!isRecord(project.summary) ||
				typeof project.summary.status !== 'string' ||
				!isMetrics(project.summary))) ||
		!Array.isArray(project.buckets) ||
		!project.buckets.every(
			(item) =>
				isRecord(item) &&
				typeof item.bucket_start === 'string' &&
				typeof item.label === 'string' &&
				isMetrics(item)
		) ||
		!Array.isArray(project.models) ||
		!project.models.every(isBreakdown) ||
		!Array.isArray(project.projects) ||
		!project.projects.every(isBreakdown) ||
		!Array.isArray(project.worktrees) ||
		!project.worktrees.every(isBreakdown) ||
		!Array.isArray(project.sessions) ||
		!project.sessions.every(isBreakdown) ||
		!isRecord(project.available_filters) ||
		!['providers', 'models', 'projects', 'worktrees', 'sessions'].every((key) =>
			strArray((project.available_filters as Record<string, unknown>)[key])
		)
	) {
		return null;
	}
	if (
		!Array.isArray(value.integrations) ||
		!value.integrations.every(isIntegration) ||
		!isRecord(value.subscription_charges) ||
		typeof value.subscription_charges.status !== 'string' ||
		typeof value.subscription_charges.reason !== 'string' ||
		!strArray(value.warnings)
	) {
		return null;
	}
	return value as unknown as AiUsageStatusResponse;
}

export function buildAiUsageQueryString(query: AiUsageQueryParams): string {
	const params = new URLSearchParams();
	params.set('period', query.period);
	for (const key of [
		'from',
		'to',
		'provider',
		'model',
		'project',
		'worktree',
		'session'
	] as const) {
		const value = query[key].trim();
		if (value.length > 0) params.set(key, value);
	}
	return params.toString();
}

export function formatTokenCount(value: number | null): string {
	if (value === null || !Number.isFinite(value) || value < 0) return 'Unavailable';
	if (value >= 1_000_000_000) return `${(value / 1_000_000_000).toFixed(2)}B`;
	if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(2)}M`;
	if (value >= 1_000) return `${(value / 1_000).toFixed(1)}k`;
	return value.toLocaleString('en-US');
}
export function formatInteger(value: number | null): string {
	if (value === null || !Number.isFinite(value) || value < 0) return 'Unavailable';
	return Math.trunc(value).toLocaleString('en-US');
}
export function formatPercent(value: number | null): string {
	if (value === null || !Number.isFinite(value)) return 'Unavailable';
	return `${value.toFixed(0)}%`;
}
export function formatCacheHitRatio(value: number | null): string {
	if (value === null || !Number.isFinite(value)) return 'Unavailable';
	return `${(value * 100).toFixed(1)}%`;
}
export function formatNanoUsd(value: number | null): string {
	if (value === null || !Number.isFinite(value) || value < 0) return 'Unavailable';
	const usd = value / 1_000_000_000;
	if (usd === 0) return '$0.00';
	if (usd >= 0.01) return `$${usd.toFixed(4)}`;
	return `$${usd.toFixed(6)}`;
}
export function costBasisLabel(basis: AiUsageCostBasis): string {
	switch (basis) {
		case 'catalog_estimate':
			return 'Catalog estimate';
		case 'provider_reported':
			return 'Provider-reported';
		case 'mixed':
			return 'Mixed estimate/reported';
		default:
			return 'Unavailable';
	}
}
export function availabilityLabel(value: AiUsageAvailability): string {
	switch (value) {
		case 'disabled':
			return 'Disabled';
		case 'available':
			return 'Available';
		case 'partial':
			return 'Partial';
		case 'unavailable':
			return 'Unavailable';
		case 'unsupported':
			return 'Unsupported';
	}
}
export function providerLabel(provider: string): string {
	switch (provider) {
		case 'opencode_go':
			return 'OpenCode Go Plus';
		case 'chatgpt_codex':
			return 'ChatGPT Plus / Codex';
		case 'pi_local':
			return 'Pi local usage';
		default:
			return provider;
	}
}
export function formatResetCountdown(resetsAtUnixSec: number | null, nowMs: number): string {
	if (resetsAtUnixSec === null || !Number.isFinite(resetsAtUnixSec)) return 'Reset unavailable';
	const deltaMs = resetsAtUnixSec * 1000 - nowMs;
	if (deltaMs <= 0) return 'Reset due';
	const minutes = Math.ceil(deltaMs / 60_000);
	const days = Math.floor(minutes / 1440);
	const hours = Math.floor((minutes % 1440) / 60);
	const mins = minutes % 60;
	if (days > 0) return `Resets in ${days}d ${hours}h`;
	if (hours > 0) return `Resets in ${hours}h ${mins}m`;
	return `Resets in ${mins}m`;
}
export function formatTimestamp(unixMs: number | null): string {
	if (unixMs === null || !Number.isFinite(unixMs)) return 'Never';
	return new Date(unixMs).toLocaleString();
}
export function formatDurationSec(seconds: number | null): string {
	if (seconds === null || !Number.isFinite(seconds)) return 'Unavailable';
	if (seconds < 60) return `${seconds}s`;
	const minutes = Math.floor(seconds / 60);
	const hours = Math.floor(minutes / 60);
	if (hours > 0) return `${hours}h ${minutes % 60}m`;
	return `${minutes}m`;
}

export type AiUsageUiState =
	'disabled' | 'unavailable' | 'unsupported' | 'stale' | 'partial' | 'empty' | 'available';
export function aiUsageUiState(response: AiUsageStatusResponse | null): AiUsageUiState {
	if (!response) return 'unavailable';
	if (response.metadata.availability === 'disabled') return 'disabled';
	if (
		response.metadata.availability === 'unavailable' ||
		(response.metadata.source === 'disabled' && response.subscriptions.providers.length === 0)
	) {
		return 'unavailable';
	}
	if (response.metadata.freshness === 'stale') return 'stale';
	if (
		response.metadata.availability === 'unsupported' ||
		response.metadata.partial ||
		response.metadata.truncated ||
		response.metadata.history_truncated
	) {
		return 'partial';
	}
	const hasLocal =
		response.project_usage.summary !== null &&
		(response.project_usage.summary.total_tokens > 0 || response.project_usage.buckets.length > 0);
	const hasAccount = response.account_usage.providers.some((provider) => provider.daily.length > 0);
	const hasLimits = response.subscriptions.providers.some(
		(provider) => provider.windows.length > 0
	);
	if (!hasLocal && !hasAccount && !hasLimits) return 'empty';
	return 'available';
}
export function aiUsageStateLabel(state: AiUsageUiState): string {
	switch (state) {
		case 'disabled':
			return 'Disabled';
		case 'unavailable':
			return 'Unavailable';
		case 'unsupported':
			return 'Unsupported';
		case 'stale':
			return 'Stale';
		case 'partial':
			return 'Partial';
		case 'empty':
			return 'No usage in range';
		case 'available':
			return 'Available';
	}
}
export function aiUsageStateMessage(response: AiUsageStatusResponse | null): string {
	if (!response) return 'No AI usage snapshot is available.';
	switch (aiUsageUiState(response)) {
		case 'disabled':
			return 'AI usage provider integrations and local usage are disabled by opt-in configuration. No usage is being collected.';
		case 'unavailable':
			return response.metadata.error
				? `AI usage metadata is unavailable: ${response.metadata.error}`
				: 'AI usage metadata is unavailable. Values are not zero usage.';
		case 'stale':
			return `AI usage snapshot is stale${response.metadata.snapshot_age_seconds !== null ? ` (${response.metadata.snapshot_age_seconds}s old)` : ''}. Cached values are shown.`;
		case 'partial':
			return 'AI usage data is partial or truncated; some providers/capabilities are unavailable or unsupported.';
		case 'empty':
			return 'No AI usage was recorded in the selected range or available provider data.';
		default:
			return '';
	}
}

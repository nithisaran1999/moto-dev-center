import {
	aiUsageStateLabel,
	aiUsageStateMessage,
	aiUsageUiState,
	availabilityLabel,
	formatInteger,
	formatNanoUsd,
	formatPercent as formatAiPercent,
	formatResetCountdown,
	formatTokenCount,
	providerLabel,
	type AiUsageAvailability,
	type AiUsageLimitWindow,
	type AiUsageStatusResponse,
	type AiUsageSubscriptionProvider,
	type AiUsageUiState
} from './ai-usage';
import type { AvailabilityKind } from './dashboard';

const OVERVIEW_PROVIDERS = ['opencode_go', 'chatgpt_codex'] as const;

export interface AiUsageSourceState {
	status: AiUsageStatusResponse | null;
	error: string | null;
	loading: boolean;
	lastUpdatedAt?: Date | null;
}

export interface AiUsageLimitWindowView {
	key: string;
	label: string;
	status: string;
	usedPercent: number | null;
	remainingPercent: number | null;
	usedLabel: string;
	remainingLabel: string;
	resetsAtUnixSec: number | null;
	resetCountdown: string;
	windowDurationMinutes: number | null;
	ariaLabel: string;
}

export interface AiUsageProviderView {
	provider: string;
	label: string;
	enabled: boolean;
	availability: AvailabilityKind;
	availabilityLabel: string;
	freshness: string;
	plan: string | null;
	lastSyncUnixMs: number | null;
	error: string | null;
	unsupportedFields: string[];
	windows: AiUsageLimitWindowView[];
	detail: string;
}

export interface AiUsageLocalScopeView {
	availability: AvailabilityKind;
	stateLabel: string;
	detail: string;
	coverage: string;
	summary: {
		totalTokens: number | null;
		totalTokensLabel: string;
		requestCount: number | null;
		requestCountLabel: string;
		costLabel: string;
	} | null;
}

export interface AiUsageView {
	availability: AvailabilityKind;
	loading: boolean;
	error: string | null;
	state: AiUsageUiState;
	stateLabel: string;
	stateMessage: string;
	metadataSource: string | null;
	freshness: string;
	snapshotAgeSeconds: number | null;
	providers: AiUsageProviderView[];
	accountWideLabel: string;
	localScope: AiUsageLocalScopeView;
	href: string;
	lastUpdatedAt: Date | null;
	canRetry: boolean;
}

function mapAvailability(value: AiUsageAvailability): AvailabilityKind {
	switch (value) {
		case 'disabled':
			return 'disabled';
		case 'available':
			return 'available';
		case 'partial':
			return 'partial';
		case 'unsupported':
			return 'unsupported';
		default:
			return 'unavailable';
	}
}

function mapUiState(state: AiUsageUiState): AvailabilityKind {
	switch (state) {
		case 'disabled':
			return 'disabled';
		case 'unavailable':
			return 'unavailable';
		case 'unsupported':
			return 'unsupported';
		case 'stale':
			return 'stale';
		case 'partial':
			return 'partial';
		case 'empty':
			return 'empty';
		default:
			return 'available';
	}
}

function windowView(
	provider: AiUsageSubscriptionProvider,
	window: AiUsageLimitWindow,
	nowMs: number
): AiUsageLimitWindowView {
	return {
		key: window.key,
		label: window.label,
		status: window.status,
		usedPercent: window.used_percent,
		remainingPercent: window.remaining_percent,
		usedLabel:
			window.used_percent === null
				? 'Usage unavailable'
				: `${formatAiPercent(window.used_percent)} used`,
		remainingLabel:
			window.remaining_percent === null
				? 'Remaining unavailable'
				: `${formatAiPercent(window.remaining_percent)} remaining`,
		resetsAtUnixSec: window.resets_at_unix_sec,
		resetCountdown: formatResetCountdown(window.resets_at_unix_sec, nowMs),
		windowDurationMinutes: window.window_duration_minutes,
		ariaLabel: `${providerLabel(provider.provider)} ${window.label}`
	};
}

function providerView(provider: AiUsageSubscriptionProvider, nowMs: number): AiUsageProviderView {
	const availability = mapAvailability(provider.availability);
	const detailParts = [
		provider.plan ? `Plan ${provider.plan}` : null,
		`Freshness ${provider.freshness}`,
		provider.enabled ? 'Enabled' : 'Disabled'
	].filter((part): part is string => part !== null);
	return {
		provider: provider.provider,
		label: providerLabel(provider.provider),
		enabled: provider.enabled,
		availability,
		availabilityLabel: availabilityLabel(provider.availability),
		freshness: provider.freshness,
		plan: provider.plan,
		lastSyncUnixMs: provider.last_sync_unix_ms,
		error: provider.error,
		unsupportedFields: provider.unsupported_fields,
		windows: provider.windows.map((window) => windowView(provider, window, nowMs)),
		detail: detailParts.join(' · ')
	};
}

function missingProviderView(
	provider: string,
	response: AiUsageStatusResponse
): AiUsageProviderView {
	const disabled = response.metadata.availability === 'disabled';
	const availability: AvailabilityKind = disabled ? 'disabled' : 'unavailable';
	return {
		provider,
		label: providerLabel(provider),
		enabled: false,
		availability,
		availabilityLabel: disabled ? 'Disabled' : 'Unavailable',
		freshness: response.metadata.freshness,
		plan: null,
		lastSyncUnixMs: null,
		error: null,
		unsupportedFields: [],
		windows: [],
		detail: disabled
			? 'AI usage monitoring disabled.'
			: 'No subscription limit data reported for this provider.'
	};
}

function localScopeView(response: AiUsageStatusResponse | null): AiUsageLocalScopeView {
	if (response === null) {
		return {
			availability: 'unavailable',
			stateLabel: 'Unavailable',
			detail: 'Local observed usage is unavailable.',
			coverage: 'opt_in_participating_projects',
			summary: null
		};
	}
	const project = response.project_usage;
	const availability = mapAvailability(project.availability);
	const summary = project.summary;
	if (summary === null) {
		return {
			availability,
			stateLabel: availabilityLabel(project.availability),
			detail:
				project.availability === 'available'
					? 'No local usage summary is available for the selected scope.'
					: `Local usage is ${availabilityLabel(project.availability).toLowerCase()}; this is not zero usage.`,
			coverage: project.coverage,
			summary: null
		};
	}
	const costLabel =
		summary.cost.status === 'unavailable' || summary.cost.total_nano_usd === null
			? 'Unavailable'
			: formatNanoUsd(summary.cost.total_nano_usd);
	return {
		availability,
		stateLabel: availabilityLabel(project.availability),
		detail: `Locally observed usage for opted-in participating projects (${project.coverage}).`,
		coverage: project.coverage,
		summary: {
			totalTokens: summary.total_tokens,
			totalTokensLabel: formatTokenCount(summary.total_tokens),
			requestCount: summary.request_count,
			requestCountLabel: formatInteger(summary.request_count),
			costLabel
		}
	};
}

export function buildAiUsageView(
	input: AiUsageSourceState | undefined,
	nowMs: number = Date.now()
): AiUsageView {
	const source = input ?? { status: null, error: null, loading: false };
	const response = source.status;
	const lastUpdatedAt = source.lastUpdatedAt ?? null;

	if (response === null) {
		const state: AiUsageUiState = 'unavailable';
		return {
			availability: 'unavailable',
			loading: source.loading,
			error: source.error,
			state,
			stateLabel: aiUsageStateLabel(state),
			stateMessage: source.error ?? aiUsageStateMessage(null),
			metadataSource: null,
			freshness: 'unavailable',
			snapshotAgeSeconds: null,
			providers: OVERVIEW_PROVIDERS.map((provider) => ({
				provider,
				label: providerLabel(provider),
				enabled: false,
				availability: 'unavailable',
				availabilityLabel: 'Unavailable',
				freshness: 'unavailable',
				plan: null,
				lastSyncUnixMs: null,
				error: null,
				unsupportedFields: [],
				windows: [],
				detail: source.error ?? 'AI usage unavailable.'
			})),
			accountWideLabel: 'Account-wide provider limits',
			localScope: localScopeView(null),
			href: '/ai-usage',
			lastUpdatedAt,
			canRetry: !source.loading
		};
	}

	const state = aiUsageUiState(response);
	const providers = response.subscriptions.providers;
	const providerRows = OVERVIEW_PROVIDERS.map((provider) => {
		const found = providers.find((entry) => entry.provider === provider);
		return found ? providerView(found, nowMs) : missingProviderView(provider, response);
	});
	const localScope = localScopeView(response);
	const metadataSource = response.metadata.source === 'bridge' ? 'AI usage bridge' : 'Disabled';
	return {
		availability: mapUiState(state),
		loading: source.loading,
		error: source.error,
		state,
		stateLabel: aiUsageStateLabel(state),
		stateMessage: aiUsageStateMessage(response),
		metadataSource,
		freshness: response.freshness,
		snapshotAgeSeconds: response.snapshot_age_seconds,
		providers: providerRows,
		accountWideLabel: 'Account-wide provider limits',
		localScope,
		href: '/ai-usage',
		lastUpdatedAt,
		canRetry: !source.loading && (source.error !== null || state === 'unavailable')
	};
}

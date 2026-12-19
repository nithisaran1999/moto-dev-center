import type { SnapshotFreshness } from './infrastructure';

export type WorkspaceMetadataSource = 'disabled' | 'direct_development' | 'bridge';
export type WorkspaceDomainName = 'projects' | 'openspec' | 'agents';
export type WorkspaceDomainStatus = 'available' | 'partial' | 'unavailable';
export type WorkspaceUiState =
	'disabled' | 'unavailable' | 'stale' | 'partial' | 'empty' | 'available' | 'legacy';

export interface WorkspaceDomainState {
	domain: WorkspaceDomainName;
	status: WorkspaceDomainStatus;
	truncated: boolean;
	error: string | null;
}

export interface WorkspaceMetadataStatus {
	source: WorkspaceMetadataSource;
	freshness: SnapshotFreshness;
	published_at_unix_ms: number | null;
	snapshot_age_seconds: number | null;
	sequence: number | null;
	publisher_version: string | null;
	partial: boolean;
	truncated: boolean;
	error: string | null;
	domains: WorkspaceDomainState[];
}

const SOURCES: readonly WorkspaceMetadataSource[] = ['disabled', 'direct_development', 'bridge'];
const FRESHNESS: readonly SnapshotFreshness[] = ['fresh', 'stale', 'unavailable'];
const DOMAINS: readonly WorkspaceDomainName[] = ['projects', 'openspec', 'agents'];
const DOMAIN_STATUSES: readonly WorkspaceDomainStatus[] = ['available', 'partial', 'unavailable'];

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}

function nullableNumber(value: unknown): value is number | null {
	return value === null || (typeof value === 'number' && Number.isFinite(value));
}

function nullableString(value: unknown): value is string | null {
	return value === null || typeof value === 'string';
}

export function parseWorkspaceMetadata(value: unknown): WorkspaceMetadataStatus | null {
	if (!isRecord(value)) return null;
	if (
		typeof value.source !== 'string' ||
		!SOURCES.includes(value.source as WorkspaceMetadataSource)
	) {
		return null;
	}
	if (
		typeof value.freshness !== 'string' ||
		!FRESHNESS.includes(value.freshness as SnapshotFreshness)
	) {
		return null;
	}
	if (!nullableNumber(value.published_at_unix_ms) || !nullableNumber(value.snapshot_age_seconds)) {
		return null;
	}
	if (!nullableNumber(value.sequence) || !nullableString(value.publisher_version)) return null;
	if (typeof value.partial !== 'boolean' || typeof value.truncated !== 'boolean') return null;
	if (!nullableString(value.error)) return null;
	if (!Array.isArray(value.domains)) return null;
	const domains: WorkspaceDomainState[] = [];
	for (const domain of value.domains) {
		if (!isRecord(domain)) return null;
		if (
			typeof domain.domain !== 'string' ||
			!DOMAINS.includes(domain.domain as WorkspaceDomainName) ||
			typeof domain.status !== 'string' ||
			!DOMAIN_STATUSES.includes(domain.status as WorkspaceDomainStatus) ||
			typeof domain.truncated !== 'boolean' ||
			!nullableString(domain.error)
		) {
			return null;
		}
		domains.push({
			domain: domain.domain as WorkspaceDomainName,
			status: domain.status as WorkspaceDomainStatus,
			truncated: domain.truncated,
			error: domain.error
		});
	}
	return {
		source: value.source as WorkspaceMetadataSource,
		freshness: value.freshness as SnapshotFreshness,
		published_at_unix_ms: value.published_at_unix_ms,
		snapshot_age_seconds: value.snapshot_age_seconds,
		sequence: value.sequence,
		publisher_version: value.publisher_version,
		partial: value.partial,
		truncated: value.truncated,
		error: value.error,
		domains
	};
}

export function workspaceDomainState(
	status: WorkspaceMetadataStatus | null | undefined,
	domain: WorkspaceDomainName
): WorkspaceDomainState | null {
	return status?.domains.find((entry) => entry.domain === domain) ?? null;
}

export function workspaceUiState(
	status: WorkspaceMetadataStatus | null | undefined,
	hasSnapshot: boolean,
	itemCount: number,
	snapshotTruncated = false,
	domain?: WorkspaceDomainName
): WorkspaceUiState {
	if (!status) {
		if (!hasSnapshot) return 'unavailable';
		return snapshotTruncated ? 'partial' : 'legacy';
	}
	if (status.source === 'disabled') return 'disabled';
	if (status.freshness === 'unavailable') return 'unavailable';
	if (staleState(status, hasSnapshot)) return 'stale';
	const domainState = domain ? workspaceDomainState(status, domain) : null;
	const partial = domainState
		? domainState.status === 'partial' || domainState.truncated || snapshotTruncated
		: status.partial || status.truncated || snapshotTruncated;
	if (partial) return 'partial';
	if (!hasSnapshot) return 'unavailable';
	return itemCount === 0 ? 'empty' : 'available';
}

function staleState(status: WorkspaceMetadataStatus, hasSnapshot: boolean): boolean {
	if (status.freshness !== 'stale') return false;
	// Stale dbridge data without a snapshot is already unavailable; with a
	// snapshot it remains explicitly stale.
	return hasSnapshot || status.source === 'direct_development';
}

export function workspaceStateLabel(state: WorkspaceUiState | null): string {
	switch (state) {
		case 'disabled':
			return 'Bridge disabled';
		case 'unavailable':
			return 'Publisher unavailable';
		case 'stale':
			return 'Stale';
		case 'partial':
			return 'Partial';
		case 'empty':
		case 'available':
			return 'Publisher active';
		default:
			return '';
	}
}

export function workspaceStateMessage(
	state: WorkspaceUiState | null,
	status: WorkspaceMetadataStatus | null | undefined
): string {
	switch (state) {
		case 'disabled':
			return 'Workspace metadata bridge is not configured. Published project, worktree, agent, and OpenSpec data is not being collected.';
		case 'unavailable':
			return status?.error
				? `Workspace publisher metadata is unavailable: ${status.error}`
				: 'Workspace publisher metadata is unavailable. This is not an empty result.';
		case 'stale':
			return `Publisher snapshot is stale${
				status?.snapshot_age_seconds !== null && status?.snapshot_age_seconds !== undefined
					? ` (${status.snapshot_age_seconds}s old)`
					: ''
			}. Cached metadata is shown but is not fresh.`;
		case 'partial':
			return `Published workspace metadata is partial${
				status?.error ? `: ${status.error}` : ''
			}. Not all results may be shown.`;
		default:
			return '';
	}
}

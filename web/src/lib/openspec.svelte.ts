import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { parseWorkspaceMetadata, type WorkspaceMetadataStatus } from './workspace-metadata';

export type CollectionEnvironment = 'host' | 'container';
export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';
export type OpenSpecChangeState = 'planning' | 'implementation' | 'tasks_complete' | 'archived';
export type OpenSpecWorkspaceKind = 'main_worktree' | 'linked_worktree';

export interface OpenSpecArtifactAvailability {
	proposal: boolean;
	design: boolean;
	specs: boolean;
	tasks: boolean;
}

export interface OpenSpecWorkspaceAssociation {
	project_name: string;
	project_path: string;
	workspace_path: string;
	workspace_kind: OpenSpecWorkspaceKind;
	branch: string | null;
	detached_head: boolean;
}

export interface OpenSpecChange {
	name: string;
	state: OpenSpecChangeState;
	artifacts: OpenSpecArtifactAvailability;
	total_tasks: number;
	completed_tasks: number;
	progress_percent: number;
	workspace: OpenSpecWorkspaceAssociation;
}

export interface OpenSpecSnapshot {
	collected_at_unix_ms: number;
	environment: CollectionEnvironment;
	changes: OpenSpecChange[];
	truncated: boolean;
}

export interface CollectorConnectivity {
	connected: boolean;
	last_attempt_unix_ms: number | null;
	last_success_unix_ms: number | null;
	last_error: string | null;
}

export interface OpenSpecStatusResponse {
	collector: CollectorConnectivity;
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: OpenSpecSnapshot | null;
	workspace_metadata?: WorkspaceMetadataStatus | null;
}

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

const FRESHNESS_VALUES: readonly SnapshotFreshness[] = ['fresh', 'stale', 'unavailable'];
const CHANGE_STATES: readonly OpenSpecChangeState[] = [
	'planning',
	'implementation',
	'tasks_complete',
	'archived'
];
const WORKSPACE_KINDS: readonly OpenSpecWorkspaceKind[] = ['main_worktree', 'linked_worktree'];

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}

function isNullableNumber(value: unknown): value is number | null {
	return value === null || typeof value === 'number';
}

function isNullableString(value: unknown): value is string | null {
	return value === null || typeof value === 'string';
}

function isCollectorConnectivity(value: unknown): value is CollectorConnectivity {
	return (
		isRecord(value) &&
		typeof value.connected === 'boolean' &&
		isNullableNumber(value.last_attempt_unix_ms) &&
		isNullableNumber(value.last_success_unix_ms) &&
		isNullableString(value.last_error)
	);
}

function isArtifactAvailability(value: unknown): value is OpenSpecArtifactAvailability {
	return (
		isRecord(value) &&
		typeof value.proposal === 'boolean' &&
		typeof value.design === 'boolean' &&
		typeof value.specs === 'boolean' &&
		typeof value.tasks === 'boolean'
	);
}

function isWorkspaceAssociation(value: unknown): value is OpenSpecWorkspaceAssociation {
	return (
		isRecord(value) &&
		typeof value.project_name === 'string' &&
		typeof value.project_path === 'string' &&
		typeof value.workspace_path === 'string' &&
		typeof value.workspace_kind === 'string' &&
		WORKSPACE_KINDS.includes(value.workspace_kind as OpenSpecWorkspaceKind) &&
		isNullableString(value.branch) &&
		typeof value.detached_head === 'boolean'
	);
}

function isOpenSpecChange(value: unknown): value is OpenSpecChange {
	return (
		isRecord(value) &&
		typeof value.name === 'string' &&
		typeof value.state === 'string' &&
		CHANGE_STATES.includes(value.state as OpenSpecChangeState) &&
		isArtifactAvailability(value.artifacts) &&
		typeof value.total_tasks === 'number' &&
		typeof value.completed_tasks === 'number' &&
		typeof value.progress_percent === 'number' &&
		isWorkspaceAssociation(value.workspace)
	);
}

function isOpenSpecSnapshot(value: unknown): value is OpenSpecSnapshot {
	return (
		isRecord(value) &&
		typeof value.collected_at_unix_ms === 'number' &&
		(value.environment === 'host' || value.environment === 'container') &&
		Array.isArray(value.changes) &&
		value.changes.every(isOpenSpecChange) &&
		typeof value.truncated === 'boolean'
	);
}

function sanitizeArtifacts(value: OpenSpecArtifactAvailability): OpenSpecArtifactAvailability {
	return {
		proposal: value.proposal,
		design: value.design,
		specs: value.specs,
		tasks: value.tasks
	};
}

function sanitizeWorkspace(value: OpenSpecWorkspaceAssociation): OpenSpecWorkspaceAssociation {
	return {
		project_name: value.project_name,
		project_path: value.project_path,
		workspace_path: value.workspace_path,
		workspace_kind: value.workspace_kind,
		branch: value.branch,
		detached_head: value.detached_head
	};
}

function sanitizeChange(value: OpenSpecChange): OpenSpecChange {
	return {
		name: value.name,
		state: value.state,
		artifacts: sanitizeArtifacts(value.artifacts),
		total_tasks: value.total_tasks,
		completed_tasks: value.completed_tasks,
		progress_percent: value.progress_percent,
		workspace: sanitizeWorkspace(value.workspace)
	};
}

function sanitizeSnapshot(value: OpenSpecSnapshot): OpenSpecSnapshot {
	return {
		collected_at_unix_ms: value.collected_at_unix_ms,
		environment: value.environment,
		changes: value.changes.map(sanitizeChange),
		truncated: value.truncated
	};
}

function parseOpenSpecStatusResponse(value: unknown): OpenSpecStatusResponse | null {
	if (!isRecord(value)) {
		return null;
	}
	if (
		typeof value.freshness !== 'string' ||
		!FRESHNESS_VALUES.includes(value.freshness as SnapshotFreshness)
	) {
		return null;
	}
	if (!isCollectorConnectivity(value.collector) || !isNullableNumber(value.snapshot_age_seconds)) {
		return null;
	}
	if (value.snapshot !== null && !isOpenSpecSnapshot(value.snapshot)) {
		return null;
	}

	const collector: CollectorConnectivity = {
		connected: value.collector.connected,
		last_attempt_unix_ms: value.collector.last_attempt_unix_ms,
		last_success_unix_ms: value.collector.last_success_unix_ms,
		last_error: value.collector.last_error
	};

	return {
		collector,
		freshness: value.freshness as SnapshotFreshness,
		snapshot_age_seconds: value.snapshot_age_seconds,
		snapshot: value.snapshot === null ? null : sanitizeSnapshot(value.snapshot),
		workspace_metadata: parseWorkspaceMetadata(value.workspace_metadata)
	};
}

class OpenSpecStore {
	status = $state<OpenSpecStatusResponse | null>(null);
	error = $state<string | null>(null);
	loading = $state(true);
	lastUpdatedAt = $state<Date | null>(null);
	#timer: ReturnType<typeof setInterval> | undefined;
	#inFlight = false;

	async refresh(): Promise<void> {
		if (this.#inFlight) {
			return;
		}
		this.#inFlight = true;
		this.loading = true;

		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);

		try {
			const response = await fetch(`${apiBaseUrl()}/api/openspec`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});

			if (!response.ok) {
				throw new Error(`API returned HTTP ${response.status}`);
			}

			const body: unknown = await response.json();
			const parsed = parseOpenSpecStatusResponse(body);
			if (parsed === null) {
				throw new Error('Invalid OpenSpec response');
			}

			this.status = parsed;
			this.error = null;
		} catch (error) {
			this.error =
				error instanceof Error && error.name === 'AbortError'
					? 'Request timed out while loading OpenSpec changes.'
					: error instanceof Error
						? `Unable to load OpenSpec changes: ${error.message}.`
						: 'Unable to load OpenSpec changes from the API.';
		} finally {
			clearTimeout(timeout);
			this.lastUpdatedAt = new Date();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	start(): void {
		if (this.#timer !== undefined) {
			return;
		}
		void this.refresh();
		this.#timer = setInterval(() => {
			void this.refresh();
		}, POLL_INTERVAL_MS);
	}

	stop(): void {
		if (this.#timer !== undefined) {
			clearInterval(this.#timer);
			this.#timer = undefined;
		}
	}
}

export const openspec = new OpenSpecStore();

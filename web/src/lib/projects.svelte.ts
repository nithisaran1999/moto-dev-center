import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { parseWorkspaceMetadata, type WorkspaceMetadataStatus } from './workspace-metadata';

export type CollectionEnvironment = 'host' | 'container';
export type RemoteProvider = 'github' | 'gitlab' | 'other' | 'unknown';
export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';

export interface WorkingTreeStatus {
	clean: boolean;
	staged: number;
	unstaged: number;
	untracked: number;
	conflicted: number;
	has_conflicts: boolean;
}

export interface RemoteInfo {
	provider: RemoteProvider;
	sanitized_url: string | null;
}

export interface ProjectWorktree {
	path: string;
	branch: string | null;
	detached_head: boolean;
	head_commit: string | null;
	working_tree: WorkingTreeStatus;
}

export interface DiscoveredProject {
	name: string;
	path: string;
	branch: string | null;
	detached_head: boolean;
	head_commit: string;
	working_tree: WorkingTreeStatus;
	remote: RemoteInfo;
	worktrees: ProjectWorktree[];
}

export interface ProjectDiscoverySnapshot {
	collected_at_unix_ms: number;
	environment: CollectionEnvironment;
	projects: DiscoveredProject[];
	truncated: boolean;
}

export interface CollectorConnectivity {
	connected: boolean;
	last_attempt_unix_ms: number | null;
	last_success_unix_ms: number | null;
	last_error: string | null;
}

export interface ProjectsStatusResponse {
	collector: CollectorConnectivity;
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: ProjectDiscoverySnapshot | null;
	workspace_metadata?: WorkspaceMetadataStatus | null;
}

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}

function isProjectsStatusResponse(value: unknown): value is ProjectsStatusResponse {
	if (!isRecord(value)) {
		return false;
	}
	if (!['fresh', 'stale', 'unavailable'].includes(String(value.freshness))) {
		return false;
	}
	if (!isRecord(value.collector) || typeof value.collector.connected !== 'boolean') {
		return false;
	}
	if (value.snapshot === null) {
		return true;
	}
	if (!isRecord(value.snapshot)) {
		return false;
	}
	if (!Array.isArray(value.snapshot.projects)) {
		return false;
	}
	return ['host', 'container'].includes(String(value.snapshot.environment));
}

class ProjectsStore {
	status = $state<ProjectsStatusResponse | null>(null);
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
			const response = await fetch(`${apiBaseUrl()}/api/projects`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});

			if (!response.ok) {
				throw new Error(`API returned HTTP ${response.status}`);
			}

			const body: unknown = await response.json();
			if (!isProjectsStatusResponse(body)) {
				throw new Error('Invalid projects response');
			}

			this.status = {
				...body,
				workspace_metadata: parseWorkspaceMetadata(
					(body as unknown as Record<string, unknown>).workspace_metadata
				)
			};
			this.error = null;
		} catch (error) {
			this.error =
				error instanceof Error && error.name === 'AbortError'
					? 'Request timed out while loading projects.'
					: error instanceof Error
						? `Unable to load projects: ${error.message}.`
						: 'Unable to load projects from the API.';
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

export const projects = new ProjectsStore();

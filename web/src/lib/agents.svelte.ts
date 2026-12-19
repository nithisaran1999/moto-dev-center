import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { parseWorkspaceMetadata, type WorkspaceMetadataStatus } from './workspace-metadata';

export type CollectionEnvironment = 'host' | 'container';
export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';
export type AgentState =
	'working' | 'idle' | 'waiting' | 'completed' | 'error' | 'stale' | 'unknown';
export type AgentIntegrationKind = 'pi_project_status_bridge' | 'workmux_native_status';
export type AgentIntegrationStatus = 'active' | 'disabled' | 'unavailable' | 'unsupported';
export type AgentWorkspaceMatch = 'project' | 'worktree' | 'unmatched';

export interface AgentIntegration {
	kind: AgentIntegrationKind;
	status: AgentIntegrationStatus;
}

export interface AgentWorkspaceAssociation {
	workspace_path: string;
	match_kind: AgentWorkspaceMatch;
	project_name: string | null;
	project_path: string | null;
	worktree_path: string | null;
	branch: string | null;
}

export interface AgentRecord {
	agent_type: string;
	session_id: string;
	reported_state: AgentState;
	state: AgentState;
	status_updated_at_unix_ms: number;
	heartbeat_unix_ms: number;
	workspace: AgentWorkspaceAssociation;
}

export interface AgentMonitoringSnapshot {
	collected_at_unix_ms: number;
	environment: CollectionEnvironment;
	stale_after_seconds: number;
	retention_seconds: number;
	integrations: AgentIntegration[];
	agents: AgentRecord[];
	truncated: boolean;
}

export interface CollectorConnectivity {
	connected: boolean;
	last_attempt_unix_ms: number | null;
	last_success_unix_ms: number | null;
	last_error: string | null;
}

export interface AgentsStatusResponse {
	collector: CollectorConnectivity;
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: AgentMonitoringSnapshot | null;
	workspace_metadata?: WorkspaceMetadataStatus | null;
}

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

const AGENT_STATES: readonly AgentState[] = [
	'working',
	'idle',
	'waiting',
	'completed',
	'error',
	'stale',
	'unknown'
];
const INTEGRATION_KINDS: readonly AgentIntegrationKind[] = [
	'pi_project_status_bridge',
	'workmux_native_status'
];
const INTEGRATION_STATUSES: readonly AgentIntegrationStatus[] = [
	'active',
	'disabled',
	'unavailable',
	'unsupported'
];
const WORKSPACE_MATCHES: readonly AgentWorkspaceMatch[] = ['project', 'worktree', 'unmatched'];

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null;
}

function isAgentState(value: unknown): value is AgentState {
	return typeof value === 'string' && AGENT_STATES.includes(value as AgentState);
}

function isIntegration(value: unknown): value is AgentIntegration {
	return (
		isRecord(value) &&
		typeof value.kind === 'string' &&
		INTEGRATION_KINDS.includes(value.kind as AgentIntegrationKind) &&
		typeof value.status === 'string' &&
		INTEGRATION_STATUSES.includes(value.status as AgentIntegrationStatus)
	);
}

function isWorkspace(value: unknown): value is AgentWorkspaceAssociation {
	if (!isRecord(value)) {
		return false;
	}
	if (typeof value.workspace_path !== 'string') {
		return false;
	}
	if (
		typeof value.match_kind !== 'string' ||
		!WORKSPACE_MATCHES.includes(value.match_kind as AgentWorkspaceMatch)
	) {
		return false;
	}
	for (const key of ['project_name', 'project_path', 'worktree_path', 'branch'] as const) {
		if (value[key] !== null && typeof value[key] !== 'string') {
			return false;
		}
	}
	return true;
}

function isAgent(value: unknown): value is AgentRecord {
	if (!isRecord(value)) {
		return false;
	}
	return (
		typeof value.agent_type === 'string' &&
		typeof value.session_id === 'string' &&
		isAgentState(value.reported_state) &&
		isAgentState(value.state) &&
		typeof value.status_updated_at_unix_ms === 'number' &&
		typeof value.heartbeat_unix_ms === 'number' &&
		isWorkspace(value.workspace)
	);
}

function isAgentsStatusResponse(value: unknown): value is AgentsStatusResponse {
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
	if (!['host', 'container'].includes(String(value.snapshot.environment))) {
		return false;
	}
	if (!Array.isArray(value.snapshot.agents) || !value.snapshot.agents.every(isAgent)) {
		return false;
	}
	if (
		!Array.isArray(value.snapshot.integrations) ||
		!value.snapshot.integrations.every(isIntegration)
	) {
		return false;
	}
	return true;
}

class AgentsStore {
	status = $state<AgentsStatusResponse | null>(null);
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
			const response = await fetch(`${apiBaseUrl()}/api/agents`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});

			if (!response.ok) {
				throw new Error(`API returned HTTP ${response.status}`);
			}

			const body: unknown = await response.json();
			if (!isAgentsStatusResponse(body)) {
				throw new Error('Invalid agents response');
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
					? 'Request timed out while loading agents.'
					: error instanceof Error
						? `Unable to load agents: ${error.message}.`
						: 'Unable to load agents from the API.';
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

export const agents = new AgentsStore();

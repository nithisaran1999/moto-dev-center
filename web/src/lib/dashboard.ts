import type { AgentsStatusResponse, AgentState, AgentWorkspaceMatch } from './agents.svelte';
import {
	cacheWarning,
	environmentLabel,
	formatBytes,
	formatDuration,
	formatPercent,
	metricStatusLabel,
	type CollectionEnvironment,
	type ContainersStatusResponse,
	type DiskUsage,
	type DockerMetadataSource,
	type DockerMetadataStatus,
	type DockerStatus,
	type LoadAverages,
	type MemoryUsage,
	type MetricStatus,
	type MetricValue,
	type SnapshotFreshness,
	type SwapUsage,
	type SystemStatusResponse
} from './infrastructure';
import type {
	OpenSpecChange,
	OpenSpecChangeState,
	OpenSpecStatusResponse,
	OpenSpecWorkspaceKind
} from './openspec.svelte';
import type { ProjectsStatusResponse } from './projects.svelte';
import {
	buildDailyFocus,
	type DailyFocusSourceState,
	type DailyFocusView
} from './dashboard-focus';
import { buildAiUsageView, type AiUsageSourceState, type AiUsageView } from './dashboard-ai';

export type {
	DailyFocusGroup,
	DailyFocusGroupKey,
	DailyFocusSourceState,
	DailyFocusTaskItem,
	DailyFocusView
} from './dashboard-focus';
export type {
	AiUsageLimitWindowView,
	AiUsageLocalScopeView,
	AiUsageProviderView,
	AiUsageSourceState,
	AiUsageView
} from './dashboard-ai';
import {
	workspaceDomainState,
	workspaceUiState,
	type WorkspaceMetadataStatus,
	type WorkspaceUiState
} from './workspace-metadata';

export type HealthState = 'checking' | 'connected' | 'unavailable';

export type AvailabilityKind =
	| 'available'
	| 'empty'
	| 'partial'
	| 'stale'
	| 'unavailable'
	| 'disabled'
	| 'unsupported'
	| 'not_applicable';

export interface SourceState<T> {
	status: T | null;
	error: string | null;
	loading: boolean;
}

export interface DashboardInput {
	healthState: HealthState;
	system: SourceState<SystemStatusResponse>;
	containers: SourceState<ContainersStatusResponse>;
	projects: SourceState<ProjectsStatusResponse>;
	agents: SourceState<AgentsStatusResponse>;
	openspec: SourceState<OpenSpecStatusResponse>;
	tasks?: DailyFocusSourceState;
	aiUsage?: AiUsageSourceState;
}

export const DASHBOARD_LINKS = {
	projects: '/projects',
	agents: '/agents',
	openspec: '/openspec',
	worktrees: '/worktrees',
	server: '/server',
	containers: '/containers',
	tasks: '/tasks',
	aiUsage: '/ai-usage'
} as const;

export const DASHBOARD_LINK_TARGETS = Object.values(DASHBOARD_LINKS);

interface SnapshotLike {
	environment: CollectionEnvironment;
	truncated: boolean;
}

interface StatusLike<S extends SnapshotLike> {
	collector: {
		connected: boolean;
		last_error: string | null;
	};
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	snapshot: S | null;
	workspace_metadata?: WorkspaceMetadataStatus | null;
	docker_metadata?: DockerMetadataStatus | null;
}

export type SourceKey = 'system' | 'containers' | 'projects' | 'agents' | 'openspec';

export interface SourceStatus {
	key: SourceKey;
	label: string;
	href: string;
	loading: boolean;
	error: string | null;
	hasStatus: boolean;
	connected: boolean | null;
	freshness: SnapshotFreshness;
	snapshotAgeSeconds: number | null;
	collectorError: string | null;
	provenance: CollectionEnvironment | null;
	truncated: boolean;
	hasSnapshot: boolean;
	workspaceState: WorkspaceUiState | null;
	workspaceError: string | null;
	workspaceAgeSeconds: number | null;
}

export interface ProjectSummary {
	availability: AvailabilityKind;
	loading: boolean;
	projects: number | null;
	linkedWorktrees: number | null;
	dirtyWorktrees: number | null;
	dirtyProjects: number | null;
	truncated: boolean;
	detail: string;
	provenance: CollectionEnvironment | null;
}

export type AgentMonitoringStatus =
	'active' | 'disabled' | 'unavailable' | 'unsupported' | 'missing';

export interface AgentSummary {
	availability: AvailabilityKind;
	loading: boolean;
	working: number | null;
	idle: number | null;
	stale: number | null;
	total: number | null;
	monitoring: AgentMonitoringStatus;
	truncated: boolean;
	detail: string;
	provenance: CollectionEnvironment | null;
}

export interface OpenSpecSummary {
	availability: AvailabilityKind;
	loading: boolean;
	activeChanges: number | null;
	workspaceCount: number | null;
	workspaceOccurrences: number | null;
	divergentProgressCount: number | null;
	completedTasks: number | null;
	totalTasks: number | null;
	progressPercent: number | null;
	truncated: boolean;
	detail: string;
	provenance: CollectionEnvironment | null;
}

export interface ContainerSummary {
	availability: AvailabilityKind;
	loading: boolean;
	running: number | null;
	stopped: number | null;
	unhealthy: number | null;
	total: number | null;
	dockerStatus: DockerStatus | null;
	dockerMetadataSource: DockerMetadataSource | null;
	dockerMetadataFreshness: SnapshotFreshness | null;
	dockerMetadataPartial: boolean;
	truncated: boolean;
	detail: string;
	provenance: CollectionEnvironment | null;
}

export interface SummaryCard {
	key: 'projects' | 'worktrees' | 'agents' | 'openspec' | 'containers';
	label: string;
	value: string;
	detail: string;
	availability: AvailabilityKind;
	loading: boolean;
	truncated: boolean;
	provenance: CollectionEnvironment | null;
	href: string;
	canRetry: boolean;
}

export const ACTIVE_DEVELOPMENT_PREVIEW_LIMIT = 5;

export function previewItems<T>(items: readonly T[]): T[] {
	return items.slice(0, ACTIVE_DEVELOPMENT_PREVIEW_LIMIT);
}

export interface ListState<T> {
	items: T[];
	availability: AvailabilityKind;
	loading: boolean;
	error: string | null;
	detail: string;
	truncated: boolean;
	provenance: CollectionEnvironment | null;
}

export interface DirtyWorkItem {
	kind: 'project' | 'worktree';
	projectName: string;
	path: string;
	branch: string | null;
	detachedHead: boolean;
	hasConflicts: boolean;
	conflicted: number;
	staged: number;
	unstaged: number;
	untracked: number;
}

export interface ActiveAgentItem {
	agentType: string;
	sessionId: string;
	state: AgentState;
	reportedState: AgentState;
	workspacePath: string;
	matchKind: AgentWorkspaceMatch;
	projectName: string | null;
	projectPath: string | null;
	worktreePath: string | null;
	branch: string | null;
}

export interface OpenSpecWorkspaceItem {
	workspaceQualifiedId: string;
	projectName: string;
	projectPath: string;
	workspacePath: string;
	workspaceKind: OpenSpecWorkspaceKind;
	branch: string | null;
	detachedHead: boolean;
	state: OpenSpecChangeState;
	completedTasks: number;
	totalTasks: number;
	progressPercent: number;
}

export interface OpenSpecChangeItem {
	name: string;
	state: OpenSpecChangeState;
	completedTasks: number;
	totalTasks: number;
	progressPercent: number;
	projectName: string;
	projectPath: string;
	workspacePath: string;
	workspaceKind: OpenSpecWorkspaceKind;
	branch: string | null;
	detachedHead: boolean;
	workspaceQualifiedId: string;
	workspaces: OpenSpecWorkspaceItem[];
	divergentProgress: boolean;
	minProgressPercent: number;
	maxProgressPercent: number;
	taskSummaryLabel: string;
	progressSummaryLabel: string;
}

export interface WorktreeBranchItem {
	kind: 'project' | 'worktree';
	projectName: string;
	path: string;
	branch: string | null;
	detachedHead: boolean;
	dirty: boolean;
	hasConflicts: boolean;
	conflicted: number;
	activeAgents: number;
}

export interface ActiveDevelopmentView {
	dirty: ListState<DirtyWorkItem>;
	branches: ListState<WorktreeBranchItem>;
	agents: ListState<ActiveAgentItem> & { monitoring: AgentMonitoringStatus };
	openspec: ListState<OpenSpecChangeItem>;
}

export interface MetricView<T> {
	value: T | null;
	status: MetricStatus;
	statusLabel: string;
	reason: string | null;
	formatted: string | null;
}

export interface MountView {
	path: string;
	usage: MetricView<DiskUsage>;
}

export interface SystemMetricSnapshot {
	hostname: string;
	osName: string;
	osVersion: string | null;
	uptimeSeconds: number;
	uptimeFormatted: string;
	collectedAtUnixMs: number;
	sampleStartedAtUnixMs: number;
	sampleCompletedAtUnixMs: number;
	cpuModel: string | null;
	logicalCores: MetricView<number>;
	cpuUsagePercent: MetricView<number>;
	loadAverages: MetricView<LoadAverages>;
	temperatureCelsius: MetricView<number>;
	memory: MetricView<MemoryUsage>;
	swap: MetricView<SwapUsage> & { notConfigured: boolean };
	mounts: MountView[];
	mountsAvailability: AvailabilityKind;
}

export interface SystemInfrastructure {
	availability: AvailabilityKind;
	loading: boolean;
	error: string | null;
	connected: boolean | null;
	freshness: SnapshotFreshness;
	snapshotAgeSeconds: number | null;
	collectorError: string | null;
	provenance: CollectionEnvironment | null;
	truncated: boolean;
	snapshot: SystemMetricSnapshot | null;
	cacheWarning: 'disconnected' | 'stale' | null;
}

export interface BackendStatus {
	state: HealthState;
	label: string;
	availability: AvailabilityKind;
}

export interface ServiceHealthItem {
	key: 'backend' | 'collector' | 'docker';
	label: string;
	availability: AvailabilityKind;
	statusLabel: string;
	detail: string;
	href: string | null;
}

export interface ServiceHealthView {
	items: ServiceHealthItem[];
}

export interface InfrastructureView {
	system: SystemInfrastructure;
	sources: SourceStatus[];
	backend: BackendStatus;
	serviceHealth: ServiceHealthView;
}

export type AttentionKind =
	| 'backend_unavailable'
	| 'disconnected'
	| 'stale'
	| 'unavailable'
	| 'source_error'
	| 'conflict'
	| 'stale_agent'
	| 'unhealthy_container'
	| 'container_health_unavailable'
	| 'truncated'
	| 'task_error'
	| 'ai_usage_error';

export interface AttentionItem {
	kind: AttentionKind;
	severity: 'warning' | 'destructive' | 'info';
	title: string;
	detail: string;
	href: string | null;
}

export interface AttentionView {
	items: AttentionItem[];
	informational: AttentionItem[];
	complete: boolean;
}

export interface ProvenanceView {
	system: CollectionEnvironment | null;
	containers: CollectionEnvironment | null;
	projects: CollectionEnvironment | null;
	agents: CollectionEnvironment | null;
	openspec: CollectionEnvironment | null;
	containsContainerData: boolean;
	hasMixedProvenance: boolean;
}

export interface DashboardView {
	backend: BackendStatus;
	dailyFocus: DailyFocusView;
	aiUsage: AiUsageView;
	summary: {
		projects: ProjectSummary;
		agents: AgentSummary;
		openspec: OpenSpecSummary;
		containers: ContainerSummary;
		cards: SummaryCard[];
	};
	activeDevelopment: ActiveDevelopmentView;
	infrastructure: InfrastructureView;
	attention: AttentionView;
	provenance: ProvenanceView;
	anyLoading: boolean;
}

const SOURCE_LABELS: Record<SourceKey, string> = {
	system: 'System',
	containers: 'Containers',
	projects: 'Projects',
	agents: 'Agents',
	openspec: 'OpenSpec'
};

const SOURCE_HREFS: Record<SourceKey, string> = {
	system: DASHBOARD_LINKS.server,
	containers: DASHBOARD_LINKS.containers,
	projects: DASHBOARD_LINKS.projects,
	agents: DASHBOARD_LINKS.agents,
	openspec: DASHBOARD_LINKS.openspec
};

function metricView<T>(metric: MetricValue<T>, format: (value: T) => string): MetricView<T> {
	return {
		value: metric.value,
		status: metric.status,
		statusLabel: metricStatusLabel(metric.status),
		reason: metric.reason,
		formatted: metric.status === 'available' && metric.value !== null ? format(metric.value) : null
	};
}

function memoryFormat(memory: MemoryUsage): string {
	return `${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)} (${formatPercent(memory.used_percent)})`;
}

function diskFormat(disk: DiskUsage): string {
	return `${formatBytes(disk.used_bytes)} of ${formatBytes(disk.total_bytes)} (${formatPercent(disk.used_percent)})`;
}

function sourceStatus<S extends SnapshotLike, T extends StatusLike<S>>(
	key: SourceKey,
	source: SourceState<T>
): SourceStatus {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	const workspace = status?.workspace_metadata ?? null;
	const workspaceState = workspace
		? workspaceUiState(
				workspace,
				snapshot !== null,
				snapshot ? 1 : 0,
				snapshot?.truncated ?? false,
				key === 'projects'
					? 'projects'
					: key === 'agents'
						? 'agents'
						: key === 'openspec'
							? 'openspec'
							: undefined
			)
		: null;
	return {
		key,
		label: SOURCE_LABELS[key],
		href: SOURCE_HREFS[key],
		loading: source.loading,
		error: source.error,
		hasStatus: status !== null,
		connected: status ? status.collector.connected : null,
		freshness: status ? status.freshness : 'unavailable',
		snapshotAgeSeconds: status ? status.snapshot_age_seconds : null,
		collectorError: status ? status.collector.last_error : null,
		provenance: snapshot ? snapshot.environment : null,
		truncated: snapshot ? snapshot.truncated : false,
		hasSnapshot: snapshot !== null,
		workspaceState,
		workspaceError: workspace?.error ?? null,
		workspaceAgeSeconds: workspace?.snapshot_age_seconds ?? null
	};
}

function buildProjectSummary(source: SourceState<ProjectsStatusResponse>): ProjectSummary {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	const workspace = status?.workspace_metadata ?? null;
	const workspaceState = workspace
		? workspaceUiState(
				workspace,
				snapshot !== null,
				snapshot ? 1 : 0,
				snapshot?.truncated ?? false,
				'projects'
			)
		: null;
	if (snapshot === null) {
		const availability: AvailabilityKind =
			workspaceState === 'disabled'
				? 'disabled'
				: workspaceState === 'unavailable'
					? 'unavailable'
					: 'unavailable';
		return {
			availability,
			loading: source.loading,
			projects: null,
			linkedWorktrees: null,
			dirtyWorktrees: null,
			dirtyProjects: null,
			truncated: false,
			detail:
				workspaceState === 'disabled'
					? 'Workspace metadata bridge disabled.'
					: (workspace?.error ??
						source.error ??
						status?.collector.last_error ??
						'Projects unavailable.'),
			provenance: null
		};
	}

	const projects = snapshot.projects.length;
	let linkedWorktrees = 0;
	let dirtyWorktrees = 0;
	let dirtyProjects = 0;
	for (const project of snapshot.projects) {
		if (!project.working_tree.clean) {
			dirtyProjects += 1;
		}
		for (const worktree of project.worktrees) {
			linkedWorktrees += 1;
			if (!worktree.working_tree.clean) {
				dirtyWorktrees += 1;
			}
		}
	}
	const truncated = snapshot.truncated;
	const domainState = workspaceDomainState(workspace, 'projects');
	const summaryTruncated =
		truncated || domainState?.status === 'partial' || domainState?.truncated || false;
	const stale = workspaceState === 'stale';
	return {
		availability: stale ? 'stale' : summaryTruncated ? 'partial' : 'available',
		loading: source.loading,
		projects,
		linkedWorktrees,
		dirtyWorktrees,
		dirtyProjects,
		truncated: summaryTruncated,
		detail: `${stale ? `Stale publisher snapshot (${workspace?.snapshot_age_seconds ?? 'unknown'}s old). ` : ''}${projects} ${projects === 1 ? 'project' : 'projects'}, ${dirtyProjects} dirty · ${linkedWorktrees} linked ${linkedWorktrees === 1 ? 'worktree' : 'worktrees'}, ${dirtyWorktrees} dirty${summaryTruncated ? ' (partial)' : ''}`,
		provenance: snapshot.environment
	};
}

function agentMonitoringFromSnapshot(
	snapshot: AgentsStatusResponse['snapshot']
): AgentMonitoringStatus {
	if (snapshot === null) {
		return 'missing';
	}
	const bridge = snapshot.integrations.find(
		(integration) => integration.kind === 'pi_project_status_bridge'
	);
	if (!bridge) {
		return 'missing';
	}
	switch (bridge.status) {
		case 'active':
			return 'active';
		case 'disabled':
			return 'disabled';
		case 'unavailable':
			return 'unavailable';
		default:
			return 'unsupported';
	}
}

function buildAgentSummary(source: SourceState<AgentsStatusResponse>): AgentSummary {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	const workspace = status?.workspace_metadata ?? null;
	const workspaceState = workspace
		? workspaceUiState(
				workspace,
				snapshot !== null,
				snapshot ? 1 : 0,
				snapshot?.truncated ?? false,
				'agents'
			)
		: null;
	if (snapshot === null) {
		return {
			availability: workspaceState === 'disabled' ? 'disabled' : 'unavailable',
			loading: source.loading,
			working: null,
			idle: null,
			stale: null,
			total: null,
			monitoring: workspaceState === 'disabled' ? 'disabled' : 'missing',
			truncated: false,
			detail:
				workspaceState === 'disabled'
					? 'Workspace metadata bridge disabled; Pi agent visibility is unavailable.'
					: (workspace?.error ??
						source.error ??
						status?.collector.last_error ??
						'Agents unavailable.'),
			provenance: null
		};
	}

	const monitoring = agentMonitoringFromSnapshot(snapshot);
	const base = {
		loading: source.loading,
		monitoring,
		truncated: snapshot.truncated,
		provenance: snapshot.environment
	};

	if (monitoring !== 'active') {
		const detail =
			monitoring === 'disabled'
				? 'Agent monitoring disabled.'
				: monitoring === 'unavailable'
					? 'Agent monitoring unavailable.'
					: monitoring === 'unsupported'
						? 'Agent monitoring unsupported.'
						: 'Pi status bridge not reported.';
		const availability: AvailabilityKind =
			monitoring === 'disabled'
				? 'disabled'
				: monitoring === 'unsupported'
					? 'unsupported'
					: 'unavailable';
		return {
			...base,
			availability,
			working: null,
			idle: null,
			stale: null,
			total: null,
			detail
		};
	}

	let working = 0;
	let idle = 0;
	let stale = 0;
	for (const agent of snapshot.agents) {
		if (agent.state === 'working') working += 1;
		else if (agent.state === 'idle') idle += 1;
		else if (agent.state === 'stale') stale += 1;
	}
	const total = snapshot.agents.length;
	const domainState = workspaceDomainState(workspace, 'agents');
	const partial =
		snapshot.truncated || domainState?.status === 'partial' || domainState?.truncated || false;
	const stalePublisher = workspaceState === 'stale';
	return {
		...base,
		availability: stalePublisher ? 'stale' : partial ? 'partial' : 'available',
		working,
		idle,
		stale,
		total,
		detail: `${stalePublisher ? `Stale publisher snapshot (${workspace?.snapshot_age_seconds ?? 'unknown'}s old). ` : ''}${working} working of ${total} total, ${idle} idle, ${stale} stale${partial ? ' (partial)' : ''}`
	};
}

function activeOpenSpecChanges(source: SourceState<OpenSpecStatusResponse>) {
	const snapshot = source.status?.snapshot ?? null;
	return snapshot ? snapshot.changes.filter((change) => change.state !== 'archived') : [];
}

function openSpecStateRank(state: OpenSpecChangeState): number {
	switch (state) {
		case 'planning':
			return 0;
		case 'implementation':
			return 1;
		case 'tasks_complete':
			return 2;
		default:
			return 3;
	}
}

function clampPercent(value: number): number {
	if (!Number.isFinite(value)) return 0;
	return Math.min(100, Math.max(0, Math.round(value)));
}

function groupOpenSpecChanges(changes: OpenSpecChange[]): OpenSpecChangeItem[] {
	const grouped = new Map<
		string,
		{ name: string; projectPath: string; workspaces: OpenSpecWorkspaceItem[] }
	>();
	for (const change of changes) {
		const workspaceItem: OpenSpecWorkspaceItem = {
			workspaceQualifiedId: `${change.workspace.workspace_path}:${change.name}`,
			projectName: change.workspace.project_name,
			projectPath: change.workspace.project_path,
			workspacePath: change.workspace.workspace_path,
			workspaceKind: change.workspace.workspace_kind,
			branch: change.workspace.branch,
			detachedHead: change.workspace.detached_head,
			state: change.state,
			completedTasks: change.completed_tasks,
			totalTasks: change.total_tasks,
			progressPercent: clampPercent(change.progress_percent)
		};
		const key = `${change.workspace.project_path}:${change.name}`;
		const existing = grouped.get(key);
		if (existing) {
			existing.workspaces.push(workspaceItem);
		} else {
			grouped.set(key, {
				name: change.name,
				projectPath: change.workspace.project_path,
				workspaces: [workspaceItem]
			});
		}
	}

	const groups: OpenSpecChangeItem[] = [];
	for (const { name, workspaces } of grouped.values()) {
		workspaces.sort((left, right) => {
			const stateDifference = openSpecStateRank(left.state) - openSpecStateRank(right.state);
			if (stateDifference !== 0) return stateDifference;
			const progressDifference = right.progressPercent - left.progressPercent;
			if (progressDifference !== 0) return progressDifference;
			const branchDifference = (left.branch ?? '').localeCompare(right.branch ?? '');
			if (branchDifference !== 0) return branchDifference;
			return left.workspacePath.localeCompare(right.workspacePath);
		});
		const representative = workspaces[0];
		const progressValues = workspaces.map((workspace) => workspace.progressPercent);
		const minProgressPercent = Math.min(...progressValues);
		const maxProgressPercent = Math.max(...progressValues);
		const completedValues = workspaces.map((workspace) => workspace.completedTasks);
		const minCompletedTasks = Math.min(...completedValues);
		const maxCompletedTasks = Math.max(...completedValues);
		const allTotalsEqual = workspaces.every(
			(workspace) => workspace.totalTasks === representative.totalTasks
		);
		const divergentProgress =
			workspaces.length > 1 &&
			workspaces.some(
				(workspace) =>
					workspace.completedTasks !== representative.completedTasks ||
					workspace.totalTasks !== representative.totalTasks ||
					workspace.progressPercent !== representative.progressPercent
			);
		const taskSummaryLabel = divergentProgress
			? allTotalsEqual
				? `${minCompletedTasks}–${maxCompletedTasks} / ${representative.totalTasks} tasks`
				: `${minCompletedTasks}–${maxCompletedTasks} tasks (totals vary)`
			: `${representative.completedTasks} / ${representative.totalTasks} tasks`;
		const progressSummaryLabel = divergentProgress
			? `${minProgressPercent}%–${maxProgressPercent}%`
			: `${representative.progressPercent}%`;
		groups.push({
			name,
			state: representative.state,
			completedTasks: representative.completedTasks,
			totalTasks: representative.totalTasks,
			progressPercent: representative.progressPercent,
			projectName: representative.projectName,
			projectPath: representative.projectPath,
			workspacePath: representative.workspacePath,
			workspaceKind: representative.workspaceKind,
			branch: representative.branch,
			detachedHead: representative.detachedHead,
			workspaceQualifiedId: representative.workspaceQualifiedId,
			workspaces,
			divergentProgress,
			minProgressPercent,
			maxProgressPercent,
			taskSummaryLabel,
			progressSummaryLabel
		});
	}
	groups.sort((left, right) => {
		const stateDifference = openSpecStateRank(left.state) - openSpecStateRank(right.state);
		if (stateDifference !== 0) return stateDifference;
		const projectDifference = left.projectPath.localeCompare(right.projectPath);
		if (projectDifference !== 0) return projectDifference;
		return left.name.localeCompare(right.name);
	});
	return groups;
}

function buildOpenSpecSummary(source: SourceState<OpenSpecStatusResponse>): OpenSpecSummary {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	const workspace = status?.workspace_metadata ?? null;
	const workspaceState = workspace
		? workspaceUiState(
				workspace,
				snapshot !== null,
				snapshot ? 1 : 0,
				snapshot?.truncated ?? false,
				'openspec'
			)
		: null;
	if (snapshot === null) {
		return {
			availability: workspaceState === 'disabled' ? 'disabled' : 'unavailable',
			loading: source.loading,
			activeChanges: null,
			workspaceCount: null,
			workspaceOccurrences: null,
			divergentProgressCount: null,
			completedTasks: null,
			totalTasks: null,
			progressPercent: null,
			truncated: false,
			detail:
				workspaceState === 'disabled'
					? 'Workspace metadata bridge disabled.'
					: (workspace?.error ??
						source.error ??
						status?.collector.last_error ??
						'OpenSpec unavailable.'),
			provenance: null
		};
	}

	const active = activeOpenSpecChanges(source);
	const groups = groupOpenSpecChanges(active);
	const uniqueWorkspaces = new Set(active.map((change) => change.workspace.workspace_path)).size;
	const divergentProgressCount = groups.filter((group) => group.divergentProgress).length;
	let completedTasks = 0;
	let totalTasks = 0;
	for (const group of groups) {
		completedTasks += group.completedTasks;
		totalTasks += group.totalTasks;
	}
	const progressPercent = totalTasks > 0 ? Math.round((completedTasks / totalTasks) * 100) : 0;
	const truncated = snapshot.truncated;
	const domainState = workspaceDomainState(workspace, 'openspec');
	const summaryTruncated =
		truncated || domainState?.status === 'partial' || domainState?.truncated || false;
	const stalePublisher = workspaceState === 'stale';
	const occurrenceDetail =
		active.length > 1 || uniqueWorkspaces > 1
			? ` · ${active.length} ${active.length === 1 ? 'occurrence' : 'occurrences'} across ${uniqueWorkspaces} ${uniqueWorkspaces === 1 ? 'workspace' : 'workspaces'}`
			: '';
	const divergenceDetail =
		divergentProgressCount > 0
			? ` · ${divergentProgressCount} with differing worktree progress`
			: '';
	const baseDetail = `${stalePublisher ? `Stale publisher snapshot (${workspace?.snapshot_age_seconds ?? 'unknown'}s old). ` : ''}${groups.length} active ${groups.length === 1 ? 'change' : 'changes'}${occurrenceDetail}${divergenceDetail}`;
	const detail =
		totalTasks > 0
			? `${baseDetail} · ${completedTasks} / ${totalTasks} tasks (${progressPercent}%)${summaryTruncated ? ' (partial)' : ''}`
			: `${baseDetail} · no tasks${summaryTruncated ? ' (partial)' : ''}`;
	return {
		availability: stalePublisher ? 'stale' : summaryTruncated ? 'partial' : 'available',
		loading: source.loading,
		activeChanges: groups.length,
		workspaceCount: uniqueWorkspaces,
		workspaceOccurrences: active.length,
		divergentProgressCount,
		completedTasks,
		totalTasks,
		progressPercent,
		truncated: summaryTruncated,
		detail,
		provenance: snapshot.environment
	};
}

function buildContainerSummary(source: SourceState<ContainersStatusResponse>): ContainerSummary {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	const metadata = status?.docker_metadata ?? null;
	if (snapshot === null) {
		return {
			availability: 'unavailable',
			loading: source.loading,
			running: null,
			stopped: null,
			unhealthy: null,
			total: null,
			dockerStatus: null,
			dockerMetadataSource: metadata?.source ?? null,
			dockerMetadataFreshness: metadata?.freshness ?? null,
			dockerMetadataPartial: metadata?.partial ?? false,
			truncated: false,
			detail: source.error ?? status?.collector.last_error ?? 'Container inventory unavailable.',
			provenance: null
		};
	}

	const docker = snapshot.docker;
	if (docker.status !== 'available') {
		const availability: AvailabilityKind =
			docker.status === 'disabled'
				? 'disabled'
				: docker.status === 'unsupported'
					? 'unsupported'
					: 'unavailable';
		const label =
			docker.status === 'disabled'
				? 'Docker disabled'
				: docker.status === 'unsupported'
					? 'Docker unsupported'
					: 'Docker unavailable';
		return {
			availability,
			loading: source.loading,
			running: null,
			stopped: null,
			unhealthy: null,
			total: null,
			dockerStatus: docker.status,
			dockerMetadataSource: metadata?.source ?? null,
			dockerMetadataFreshness: metadata?.freshness ?? null,
			dockerMetadataPartial: metadata?.partial ?? false,
			truncated: snapshot.truncated,
			detail: docker.reason ? `${label}: ${docker.reason}` : `${label}.`,
			provenance: snapshot.environment
		};
	}

	let derivedRunning = 0;
	let unhealthy = 0;
	for (const container of snapshot.containers) {
		if (container.state === 'running') derivedRunning += 1;
		if (container.health === 'unhealthy') unhealthy += 1;
	}
	const running = snapshot.running_count ?? derivedRunning;
	const stopped =
		snapshot.stopped_count ?? Math.max(0, snapshot.containers.length - derivedRunning);
	const metadataStale = metadata?.source === 'bridge' && metadata.freshness === 'stale';
	const metadataPartial = metadata?.partial ?? false;
	const truncated = snapshot.truncated;
	const availability: AvailabilityKind = metadataStale
		? 'stale'
		: truncated || metadataPartial
			? 'partial'
			: 'available';
	const staleLabel = metadataStale
		? ` · Docker metadata stale (${metadata?.snapshot_age_seconds ?? 'unknown'}s)`
		: '';
	const partialLabel = metadataPartial ? ' · Docker metadata partial' : '';
	return {
		availability,
		loading: source.loading,
		running,
		stopped,
		unhealthy,
		total: snapshot.containers.length,
		dockerStatus: docker.status,
		dockerMetadataSource: metadata?.source ?? null,
		dockerMetadataFreshness: metadata?.freshness ?? null,
		dockerMetadataPartial: metadataPartial,
		truncated,
		detail: `${running} running, ${stopped} stopped, ${unhealthy} unhealthy${truncated || metadataPartial ? ' (partial)' : ''}${staleLabel}${partialLabel}`,
		provenance: snapshot.environment
	};
}

function buildSummaryCards(
	projects: ProjectSummary,
	agents: AgentSummary,
	openspec: OpenSpecSummary,
	containers: ContainerSummary
): SummaryCard[] {
	const projectValue =
		projects.projects !== null
			? String(projects.projects)
			: projects.loading
				? 'Loading…'
				: 'Unavailable';
	const worktreeValue =
		projects.linkedWorktrees !== null
			? String(projects.linkedWorktrees)
			: projects.loading
				? 'Loading…'
				: 'Unavailable';
	const agentValue =
		agents.working !== null
			? String(agents.working)
			: agents.monitoring === 'disabled'
				? 'Monitoring disabled'
				: agents.monitoring === 'unsupported'
					? 'Monitoring unsupported'
					: agents.monitoring === 'unavailable'
						? 'Monitoring unavailable'
						: agents.loading
							? 'Loading…'
							: 'Unavailable';
	const openspecValue =
		openspec.activeChanges !== null
			? String(openspec.activeChanges)
			: openspec.loading
				? 'Loading…'
				: 'Unavailable';
	const containerValue =
		containers.running !== null
			? String(containers.running)
			: containers.dockerStatus === 'disabled'
				? 'Docker disabled'
				: containers.dockerStatus === 'unsupported'
					? 'Docker unsupported'
					: containers.dockerStatus === 'unavailable'
						? 'Docker unavailable'
						: containers.loading
							? 'Loading…'
							: 'Unavailable';
	return [
		{
			key: 'projects',
			label: 'Projects',
			value: projectValue,
			detail: projects.detail,
			availability: projects.availability,
			loading: projects.loading,
			truncated: projects.truncated,
			provenance: projects.provenance,
			href: DASHBOARD_LINKS.projects,
			canRetry: projects.projects === null && !projects.loading
		},
		{
			key: 'worktrees',
			label: 'Linked worktrees',
			value: worktreeValue,
			detail:
				projects.linkedWorktrees !== null
					? `${projects.dirtyWorktrees ?? 0} dirty${projects.truncated ? ' (partial)' : ''}`
					: projects.detail,
			availability: projects.availability,
			loading: projects.loading,
			truncated: projects.truncated,
			provenance: projects.provenance,
			href: DASHBOARD_LINKS.worktrees,
			canRetry: projects.projects === null && !projects.loading
		},
		{
			key: 'agents',
			label: 'Working agents',
			value: agentValue,
			detail:
				agents.working !== null
					? `Total: ${agents.total ?? 0} · Idle: ${agents.idle ?? 0} · Stale: ${agents.stale ?? 0}${agents.truncated ? ' (partial)' : ''}`
					: agents.detail,
			availability: agents.availability,
			loading: agents.loading,
			truncated: agents.truncated,
			provenance: agents.provenance,
			href: DASHBOARD_LINKS.agents,
			canRetry:
				agents.working === null &&
				!agents.loading &&
				(agents.monitoring === 'missing' || agents.availability === 'unavailable')
		},
		{
			key: 'openspec',
			label: 'Active OpenSpec changes',
			value: openspecValue,
			detail: openspec.detail,
			availability: openspec.availability,
			loading: openspec.loading,
			truncated: openspec.truncated,
			provenance: openspec.provenance,
			href: DASHBOARD_LINKS.openspec,
			canRetry: openspec.activeChanges === null && !openspec.loading
		},
		{
			key: 'containers',
			label: 'Running containers',
			value: containerValue,
			detail:
				containers.running !== null
					? `${containers.stopped ?? 0} stopped · ${containers.unhealthy ?? 0} unhealthy${containers.truncated ? ' (partial)' : ''}${containers.dockerMetadataFreshness === 'stale' ? ' · stale metadata' : ''}`
					: containers.detail,
			availability: containers.availability,
			loading: containers.loading,
			truncated: containers.truncated,
			provenance: containers.provenance,
			href: DASHBOARD_LINKS.containers,
			canRetry: containers.running === null && !containers.loading
		}
	];
}

function unavailableList<T>(loading: boolean, error: string | null, detail: string): ListState<T> {
	return {
		items: [],
		availability: 'unavailable',
		loading,
		error,
		detail: error ?? detail,
		truncated: false,
		provenance: null
	};
}

function buildDirtyList(source: SourceState<ProjectsStatusResponse>): ListState<DirtyWorkItem> {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	if (snapshot === null) {
		return unavailableList(
			source.loading,
			source.error,
			status?.collector.last_error ?? 'Projects unavailable.'
		);
	}

	const items: DirtyWorkItem[] = [];
	for (const project of snapshot.projects) {
		if (!project.working_tree.clean) {
			items.push({
				kind: 'project',
				projectName: project.name,
				path: project.path,
				branch: project.branch,
				detachedHead: project.detached_head,
				hasConflicts: project.working_tree.has_conflicts,
				conflicted: project.working_tree.conflicted,
				staged: project.working_tree.staged,
				unstaged: project.working_tree.unstaged,
				untracked: project.working_tree.untracked
			});
		}
		for (const worktree of project.worktrees) {
			if (!worktree.working_tree.clean) {
				items.push({
					kind: 'worktree',
					projectName: project.name,
					path: worktree.path,
					branch: worktree.branch,
					detachedHead: worktree.detached_head,
					hasConflicts: worktree.working_tree.has_conflicts,
					conflicted: worktree.working_tree.conflicted,
					staged: worktree.working_tree.staged,
					unstaged: worktree.working_tree.unstaged,
					untracked: worktree.working_tree.untracked
				});
			}
		}
	}

	const truncated = snapshot.truncated;
	return {
		items,
		availability: truncated ? 'partial' : items.length === 0 ? 'empty' : 'available',
		loading: source.loading,
		error: source.error,
		detail:
			items.length === 0
				? truncated
					? 'No dirty projects or worktrees shown; discovery was truncated.'
					: 'No uncommitted changes reported.'
				: `${items.length} ${items.length === 1 ? 'item' : 'items'} with uncommitted changes${truncated ? ' (partial)' : ''}`,
		truncated,
		provenance: snapshot.environment
	};
}

function buildBranchesList(
	projectsSource: SourceState<ProjectsStatusResponse>,
	agentsSource: SourceState<AgentsStatusResponse>
): ListState<WorktreeBranchItem> {
	const status = projectsSource.status;
	const snapshot = status?.snapshot ?? null;
	if (snapshot === null) {
		return unavailableList(
			projectsSource.loading,
			projectsSource.error,
			status?.collector.last_error ?? 'Projects unavailable.'
		);
	}

	const activeAgentPaths = new Map<string, number>();
	const agentSnapshot = agentsSource.status?.snapshot ?? null;
	if (agentSnapshot) {
		for (const agent of agentSnapshot.agents) {
			if (agent.state !== 'working' && agent.state !== 'waiting' && agent.state !== 'idle') {
				continue;
			}
			const path = agent.workspace.workspace_path;
			activeAgentPaths.set(path, (activeAgentPaths.get(path) ?? 0) + 1);
		}
	}

	const items: WorktreeBranchItem[] = [];
	for (const project of snapshot.projects) {
		items.push({
			kind: 'project',
			projectName: project.name,
			path: project.path,
			branch: project.branch,
			detachedHead: project.detached_head,
			dirty: !project.working_tree.clean,
			hasConflicts: project.working_tree.has_conflicts,
			conflicted: project.working_tree.conflicted,
			activeAgents: activeAgentPaths.get(project.path) ?? 0
		});
		for (const worktree of project.worktrees) {
			items.push({
				kind: 'worktree',
				projectName: project.name,
				path: worktree.path,
				branch: worktree.branch,
				detachedHead: worktree.detached_head,
				dirty: !worktree.working_tree.clean,
				hasConflicts: worktree.working_tree.has_conflicts,
				conflicted: worktree.working_tree.conflicted,
				activeAgents: activeAgentPaths.get(worktree.path) ?? 0
			});
		}
	}
	items.sort((left, right) => {
		const leftConflict = left.hasConflicts || left.conflicted > 0 ? 1 : 0;
		const rightConflict = right.hasConflicts || right.conflicted > 0 ? 1 : 0;
		if (leftConflict !== rightConflict) return rightConflict - leftConflict;
		const leftDirty = left.dirty ? 1 : 0;
		const rightDirty = right.dirty ? 1 : 0;
		if (leftDirty !== rightDirty) return rightDirty - leftDirty;
		const leftActive = left.activeAgents > 0 ? 1 : 0;
		const rightActive = right.activeAgents > 0 ? 1 : 0;
		if (leftActive !== rightActive) return rightActive - leftActive;
		if (left.kind !== right.kind) return left.kind === 'worktree' ? -1 : 1;
		const branchDifference = (left.branch ?? '').localeCompare(right.branch ?? '');
		if (branchDifference !== 0) return branchDifference;
		return left.path.localeCompare(right.path);
	});

	const truncated = snapshot.truncated;
	const dirtyCount = items.filter((item) => item.dirty).length;
	const conflictedCount = items.filter((item) => item.hasConflicts || item.conflicted > 0).length;
	const activeCount = items.filter((item) => item.activeAgents > 0).length;
	return {
		items,
		availability: truncated ? 'partial' : items.length === 0 ? 'empty' : 'available',
		loading: projectsSource.loading,
		error: projectsSource.error,
		detail:
			items.length === 0
				? truncated
					? 'No project or worktree branches shown; discovery was truncated.'
					: 'No projects or worktrees discovered.'
				: `${items.length} ${items.length === 1 ? 'branch' : 'branches'} · ${dirtyCount} dirty · ${activeCount} active${conflictedCount > 0 ? ` · ${conflictedCount} conflicted` : ''}${truncated ? ' (partial)' : ''}`,
		truncated,
		provenance: snapshot.environment
	};
}

function buildActiveAgentsList(
	source: SourceState<AgentsStatusResponse>
): ListState<ActiveAgentItem> & { monitoring: AgentMonitoringStatus } {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	if (snapshot === null) {
		return {
			...unavailableList(
				source.loading,
				source.error,
				status?.collector.last_error ?? 'Agents unavailable.'
			),
			monitoring: 'missing'
		};
	}

	const monitoring = agentMonitoringFromSnapshot(snapshot);
	if (monitoring !== 'active') {
		const availability: AvailabilityKind =
			monitoring === 'disabled'
				? 'disabled'
				: monitoring === 'unsupported'
					? 'unsupported'
					: 'unavailable';
		const detail =
			monitoring === 'disabled'
				? 'Agent monitoring is disabled; active agents cannot be determined.'
				: monitoring === 'unavailable'
					? 'Agent monitoring is unavailable; active agents cannot be determined.'
					: monitoring === 'unsupported'
						? 'Agent monitoring is unsupported; active agents cannot be determined.'
						: 'Pi status bridge was not reported; active agents cannot be determined.';
		return {
			items: [],
			availability,
			loading: source.loading,
			error: source.error,
			detail,
			truncated: snapshot.truncated,
			provenance: snapshot.environment,
			monitoring
		};
	}

	const items: ActiveAgentItem[] = [];
	for (const agent of snapshot.agents) {
		if (
			agent.state !== 'working' &&
			agent.state !== 'waiting' &&
			agent.state !== 'idle' &&
			agent.state !== 'stale'
		) {
			continue;
		}
		items.push({
			agentType: agent.agent_type,
			sessionId: agent.session_id,
			state: agent.state,
			reportedState: agent.reported_state,
			workspacePath: agent.workspace.workspace_path,
			matchKind: agent.workspace.match_kind,
			projectName: agent.workspace.project_name,
			projectPath: agent.workspace.project_path,
			worktreePath: agent.workspace.worktree_path,
			branch: agent.workspace.branch
		});
	}
	const stateRank: Record<AgentState, number> = {
		working: 0,
		waiting: 1,
		idle: 2,
		stale: 3,
		completed: 4,
		error: 5,
		unknown: 6
	};
	items.sort((left, right) => {
		const rank = stateRank[left.state] - stateRank[right.state];
		if (rank !== 0) return rank;
		const branch = (left.branch ?? '').localeCompare(right.branch ?? '');
		if (branch !== 0) return branch;
		return left.workspacePath.localeCompare(right.workspacePath);
	});

	const truncated = snapshot.truncated;
	return {
		items,
		availability: truncated ? 'partial' : items.length === 0 ? 'empty' : 'available',
		loading: source.loading,
		error: source.error,
		detail:
			items.length === 0
				? truncated
					? 'No active agents shown; results were truncated.'
					: 'No active agents reported.'
				: `${items.length} active ${items.length === 1 ? 'agent' : 'agents'}${truncated ? ' (partial)' : ''}`,
		truncated,
		provenance: snapshot.environment,
		monitoring
	};
}

function buildOpenSpecList(
	source: SourceState<OpenSpecStatusResponse>
): ListState<OpenSpecChangeItem> {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	if (snapshot === null) {
		return unavailableList(
			source.loading,
			source.error,
			status?.collector.last_error ?? 'OpenSpec unavailable.'
		);
	}

	const active = activeOpenSpecChanges(source);
	const items = groupOpenSpecChanges(active);
	const uniqueWorkspaces = new Set(active.map((change) => change.workspace.workspace_path)).size;
	const truncated = snapshot.truncated;
	const occurrenceDetail =
		active.length > 1 || uniqueWorkspaces > 1
			? ` · ${active.length} ${active.length === 1 ? 'occurrence' : 'occurrences'} across ${uniqueWorkspaces} ${uniqueWorkspaces === 1 ? 'workspace' : 'workspaces'}`
			: '';
	return {
		items,
		availability: truncated ? 'partial' : items.length === 0 ? 'empty' : 'available',
		loading: source.loading,
		error: source.error,
		detail:
			items.length === 0
				? truncated
					? 'No active OpenSpec changes shown; results were truncated.'
					: 'No active OpenSpec changes.'
				: `${items.length} active ${items.length === 1 ? 'change' : 'changes'}${occurrenceDetail}${truncated ? ' (partial)' : ''}`,
		truncated,
		provenance: snapshot.environment
	};
}

function buildSystemInfrastructure(
	source: SourceState<SystemStatusResponse>
): SystemInfrastructure {
	const status = source.status;
	const snapshot = status?.snapshot ?? null;
	if (snapshot === null) {
		return {
			availability: 'unavailable',
			loading: source.loading,
			error: source.error,
			connected: status ? status.collector.connected : null,
			freshness: status ? status.freshness : 'unavailable',
			snapshotAgeSeconds: status ? status.snapshot_age_seconds : null,
			collectorError: status ? status.collector.last_error : null,
			provenance: null,
			truncated: false,
			snapshot: null,
			cacheWarning: null
		};
	}

	const connected = status?.collector.connected ?? false;
	const freshness = status?.freshness ?? 'unavailable';
	const swapValue = snapshot.swap.value;
	const swapNotConfigured = swapValue !== null && swapValue.total_bytes === 0;
	const swapUsage = swapValue?.used_percent ?? null;
	const swapStatus =
		snapshot.swap.status === 'available' && swapUsage !== null
			? swapUsage.status
			: snapshot.swap.status;
	const swapReason = snapshot.swap.reason ?? (swapUsage ? swapUsage.reason : null);
	const swapMetric = metricView(snapshot.swap, (swap) =>
		swap.used_percent.value !== null && swap.used_percent.status === 'available'
			? `${formatBytes(swap.used_bytes)} of ${formatBytes(swap.total_bytes)} (${formatPercent(swap.used_percent.value)})`
			: 'No swap configured'
	);
	const swap = {
		...swapMetric,
		status: swapStatus,
		statusLabel: metricStatusLabel(swapStatus),
		reason: swapReason,
		formatted: swapNotConfigured ? 'No swap configured' : swapMetric.formatted,
		notConfigured: swapNotConfigured
	};
	const truncated = snapshot.truncated;
	return {
		availability: truncated ? 'partial' : 'available',
		loading: source.loading,
		error: source.error,
		connected,
		freshness,
		snapshotAgeSeconds: status?.snapshot_age_seconds ?? null,
		collectorError: status?.collector.last_error ?? null,
		provenance: snapshot.environment,
		truncated,
		cacheWarning: cacheWarning(connected, freshness),
		snapshot: {
			hostname: snapshot.hostname,
			osName: snapshot.os_name,
			osVersion: snapshot.os_version,
			uptimeSeconds: snapshot.uptime_seconds,
			uptimeFormatted: formatDuration(snapshot.uptime_seconds),
			collectedAtUnixMs: snapshot.collected_at_unix_ms,
			sampleStartedAtUnixMs: snapshot.sample_started_at_unix_ms,
			sampleCompletedAtUnixMs: snapshot.sample_completed_at_unix_ms,
			cpuModel: snapshot.cpu.model,
			logicalCores: metricView(snapshot.cpu.logical_cores, (value) => String(value)),
			cpuUsagePercent: metricView(snapshot.cpu.usage_percent, formatPercent),
			loadAverages: metricView(
				snapshot.cpu.load_averages,
				(value) => `${value.one} / ${value.five} / ${value.fifteen}`
			),
			temperatureCelsius: metricView(
				snapshot.temperature_celsius,
				(value) => `${value.toFixed(1)} °C`
			),
			memory: metricView(snapshot.memory, memoryFormat),
			swap,
			mounts: snapshot.mounts.map((mount) => ({
				path: mount.path,
				usage: metricView(mount.usage, diskFormat)
			})),
			mountsAvailability:
				snapshot.mounts.length === 0 ? 'empty' : truncated ? 'partial' : 'available'
		}
	};
}

function buildServiceHealth(
	sources: SourceStatus[],
	backend: BackendStatus,
	containers: ContainerSummary
): ServiceHealthView {
	const backendItem: ServiceHealthItem = {
		key: 'backend',
		label: 'Backend API',
		availability: backend.availability,
		statusLabel: backend.label,
		detail:
			backend.state === 'connected'
				? 'Health endpoint reports ok.'
				: backend.state === 'checking'
					? 'Health check pending.'
					: 'Health endpoint unavailable.',
		href: null
	};

	const withStatus = sources.filter((source) => source.hasStatus);
	const disconnected = withStatus.filter((source) => source.connected === false);
	const stale = withStatus.filter((source) => source.freshness === 'stale');
	const missing = sources.filter((source) => !source.hasSnapshot);
	let collectorAvailability: AvailabilityKind = 'available';
	let collectorLabel = 'Connected';
	let collectorDetail = `${withStatus.length} collector ${withStatus.length === 1 ? 'domain' : 'domains'} reported.`;
	if (withStatus.length === 0) {
		collectorAvailability = 'unavailable';
		collectorLabel = 'Unknown';
		collectorDetail = 'No collector status has been received.';
	} else if (disconnected.length > 0) {
		collectorAvailability = 'unavailable';
		collectorLabel = 'Disconnected';
		collectorDetail = `${disconnected.map((source) => source.label).join(', ')} disconnected.`;
	} else if (stale.length > 0) {
		collectorAvailability = 'stale';
		collectorLabel = 'Stale';
		collectorDetail = `${stale.map((source) => source.label).join(', ')} stale.`;
	} else if (missing.length > 0) {
		collectorAvailability = 'unavailable';
		collectorLabel = 'Partial';
		collectorDetail = `${missing.map((source) => source.label).join(', ')} have no snapshot.`;
	}

	const dockerStatus = containers.dockerStatus;
	const dockerLabel =
		dockerStatus === 'disabled'
			? 'Disabled'
			: dockerStatus === 'unsupported'
				? 'Unsupported'
				: dockerStatus === 'unavailable'
					? 'Unavailable'
					: dockerStatus === 'available'
						? containers.availability === 'partial'
							? 'Available (partial)'
							: containers.availability === 'stale'
								? 'Available (stale)'
								: 'Available'
						: 'Unknown';
	const dockerItem: ServiceHealthItem = {
		key: 'docker',
		label: 'Docker',
		availability: containers.availability,
		statusLabel: dockerLabel,
		detail: containers.detail,
		href: DASHBOARD_LINKS.containers
	};

	return {
		items: [
			backendItem,
			{
				key: 'collector',
				label: 'Collector',
				availability: collectorAvailability,
				statusLabel: collectorLabel,
				detail: collectorDetail,
				href: null
			},
			dockerItem
		]
	};
}

function buildBackendStatus(state: HealthState): BackendStatus {
	switch (state) {
		case 'connected':
			return { state, label: 'Backend connected', availability: 'available' };
		case 'checking':
			return { state, label: 'Checking backend…', availability: 'unavailable' };
		default:
			return { state, label: 'Backend unavailable', availability: 'unavailable' };
	}
}

function collectConflicts(
	projectsStatus: ProjectsStatusResponse | null,
	items: AttentionItem[]
): void {
	const snapshot = projectsStatus?.snapshot ?? null;
	if (snapshot === null) return;
	for (const project of snapshot.projects) {
		if (project.working_tree.has_conflicts || project.working_tree.conflicted > 0) {
			items.push({
				kind: 'conflict',
				severity: 'destructive',
				title: `Git conflicts in ${project.name}`,
				detail: `${project.path} · ${project.working_tree.conflicted} conflicted`,
				href: DASHBOARD_LINKS.projects
			});
		}
		for (const worktree of project.worktrees) {
			if (worktree.working_tree.has_conflicts || worktree.working_tree.conflicted > 0) {
				items.push({
					kind: 'conflict',
					severity: 'destructive',
					title: `Git conflicts in ${project.name} worktree`,
					detail: `${worktree.path} · ${worktree.working_tree.conflicted} conflicted`,
					href: DASHBOARD_LINKS.worktrees
				});
			}
		}
	}
}

function collectStaleAgents(
	agentsStatus: AgentsStatusResponse | null,
	items: AttentionItem[]
): void {
	const snapshot = agentsStatus?.snapshot ?? null;
	if (snapshot === null) return;
	for (const agent of snapshot.agents) {
		if (agent.state !== 'stale') continue;
		items.push({
			kind: 'stale_agent',
			severity: 'warning',
			title: `Stale ${agent.agent_type} agent`,
			detail: `Session ${agent.session_id} · reported ${agent.reported_state} · workspace ${agent.workspace.workspace_path}`,
			href: DASHBOARD_LINKS.agents
		});
	}
}

function collectUnhealthyContainers(
	source: SourceState<ContainersStatusResponse>,
	items: AttentionItem[],
	informational: AttentionItem[]
): void {
	const snapshot = source.status?.snapshot ?? null;
	if (snapshot === null) {
		if (source.loading && source.status === null) {
			return;
		}
		items.push({
			kind: 'container_health_unavailable',
			severity: 'warning',
			title: 'Container health cannot be evaluated',
			detail:
				source.error ??
				source.status?.collector.last_error ??
				'No container snapshot is available from the collector.',
			href: DASHBOARD_LINKS.containers
		});
		return;
	}

	const metadata = source.status?.docker_metadata ?? null;
	if (metadata?.source === 'bridge' && metadata.freshness === 'stale') {
		items.push({
			kind: 'stale',
			severity: 'warning',
			title: 'Docker metadata stale',
			detail: `Docker metadata snapshot is ${metadata.snapshot_age_seconds ?? 'unknown'} seconds old; inventory is not live Docker data.`,
			href: DASHBOARD_LINKS.containers
		});
	}
	if (metadata?.partial) {
		items.push({
			kind: 'truncated',
			severity: 'warning',
			title: 'Docker metadata partial',
			detail: 'Optional Docker collection work did not complete for all containers or metrics.',
			href: DASHBOARD_LINKS.containers
		});
	}
	if (snapshot.docker.status !== 'available') {
		const reason = snapshot.docker.reason ? `: ${snapshot.docker.reason}` : '.';
		if (snapshot.docker.status === 'disabled' || snapshot.docker.status === 'unsupported') {
			informational.push({
				kind: 'container_health_unavailable',
				severity: 'info',
				title:
					snapshot.docker.status === 'disabled'
						? 'Docker monitoring disabled'
						: 'Docker monitoring unsupported',
				detail: `Docker is ${snapshot.docker.status}${reason}`,
				href: DASHBOARD_LINKS.containers
			});
		} else {
			items.push({
				kind: 'container_health_unavailable',
				severity: 'warning',
				title: 'Container health cannot be evaluated',
				detail: `Docker is ${snapshot.docker.status}${reason}`,
				href: DASHBOARD_LINKS.containers
			});
		}
		return;
	}

	for (const container of snapshot.containers) {
		if (container.health !== 'unhealthy') continue;
		items.push({
			kind: 'unhealthy_container',
			severity: 'destructive',
			title: `Unhealthy container ${container.name}`,
			detail: `Health unhealthy · state ${container.state}`,
			href: DASHBOARD_LINKS.containers
		});
	}
	if (snapshot.truncated) {
		items.push({
			kind: 'truncated',
			severity: 'warning',
			title: 'Container inventory truncated',
			detail: 'Container health findings are partial; not all containers may be shown.',
			href: DASHBOARD_LINKS.containers
		});
	}
}

function buildAttention(input: DashboardInput, sources: SourceStatus[]): AttentionView {
	const items: AttentionItem[] = [];
	const informational: AttentionItem[] = [];

	if (input.healthState === 'unavailable') {
		items.push({
			kind: 'backend_unavailable',
			severity: 'destructive',
			title: 'Backend API unavailable',
			detail: 'The health check did not report a connected backend.',
			href: null
		});
	}

	for (const source of sources) {
		if (source.hasStatus) {
			if (source.connected === false) {
				items.push({
					kind: 'disconnected',
					severity: 'warning',
					title: `${source.label} collector disconnected`,
					detail: source.collectorError ?? 'The latest collector refresh failed.',
					href: source.href
				});
			}
			if (source.freshness === 'stale') {
				items.push({
					kind: 'stale',
					severity: 'warning',
					title: `${source.label} snapshot stale`,
					detail: `Snapshot is ${source.snapshotAgeSeconds ?? 'an unknown number of'} seconds old beyond the stale threshold.`,
					href: source.href
				});
			}
			if (source.freshness === 'unavailable' && !source.hasSnapshot) {
				if (source.key === 'containers') {
					// Containers adds a dedicated container-health item below.
				} else {
					items.push({
						kind: 'unavailable',
						severity: 'warning',
						title: `${source.label} snapshot unavailable`,
						detail: source.collectorError ?? 'No cached snapshot is available.',
						href: source.href
					});
				}
			}
		} else if (!source.loading && !source.error) {
			if (source.key !== 'containers') {
				items.push({
					kind: 'unavailable',
					severity: 'warning',
					title: `${source.label} unavailable`,
					detail: 'No response has been received from the API.',
					href: source.href
				});
			}
		}

		if (
			source.workspaceState &&
			source.workspaceState !== 'available' &&
			source.workspaceState !== 'empty' &&
			source.workspaceState !== 'legacy'
		) {
			if (source.workspaceState === 'disabled') {
				informational.push({
					kind: 'unavailable',
					severity: 'info',
					title: `${source.label} workspace publisher disabled`,
					detail:
						'Workspace metadata bridge is not configured; published metadata is not being collected.',
					href: source.href
				});
			} else if (source.workspaceState === 'unavailable') {
				items.push({
					kind: 'unavailable',
					severity: 'warning',
					title: `${source.label} workspace publisher unavailable`,
					detail: source.workspaceError ?? 'The publisher snapshot is unavailable.',
					href: source.href
				});
			} else if (source.workspaceState === 'stale') {
				items.push({
					kind: 'stale',
					severity: 'warning',
					title: `${source.label} publisher snapshot stale`,
					detail: `Publisher snapshot age is ${source.workspaceAgeSeconds ?? 'unknown'} seconds beyond the stale threshold.`,
					href: source.href
				});
			} else if (source.workspaceState === 'partial' && !source.truncated) {
				items.push({
					kind: 'truncated',
					severity: 'warning',
					title: `${source.label} published metadata partial`,
					detail: source.workspaceError ?? 'Published results are partial.',
					href: source.href
				});
			}
		}

		if (source.error) {
			items.push({
				kind: 'source_error',
				severity: 'destructive',
				title: source.hasStatus
					? `${source.label} refresh failed`
					: `${source.label} request failed`,
				detail: source.error,
				href: source.href
			});
		}

		if (source.truncated && source.key !== 'containers') {
			items.push({
				kind: 'truncated',
				severity: 'warning',
				title: `${source.label} results truncated`,
				detail: `Not all ${source.label.toLowerCase()} data may be shown.`,
				href: source.href
			});
		}
	}

	collectConflicts(input.projects.status, items);
	collectStaleAgents(input.agents.status, items);
	collectUnhealthyContainers(input.containers, items, informational);

	const agentSnapshot = input.agents.status?.snapshot;
	const piBridge = agentSnapshot?.integrations.find(
		(integration) => integration.kind === 'pi_project_status_bridge'
	);
	if (piBridge && (piBridge.status === 'disabled' || piBridge.status === 'unsupported')) {
		informational.push({
			kind: 'unavailable',
			severity: 'info',
			title:
				piBridge.status === 'disabled'
					? 'Agent monitoring disabled'
					: 'Agent monitoring unsupported',
			detail: 'Pi agent lifecycle metadata is not being collected.',
			href: DASHBOARD_LINKS.agents
		});
	}

	if (input.tasks?.featureError) {
		const disabled = input.tasks.featureError.code === 'tasks_disabled';
		const target = disabled ? informational : items;
		target.push({
			kind: 'task_error',
			severity: disabled ? 'info' : 'warning',
			title: disabled ? 'Task management disabled' : 'Tasks unavailable',
			detail: input.tasks.featureError.message,
			href: DASHBOARD_LINKS.tasks
		});
	} else if (input.tasks?.error) {
		items.push({
			kind: 'task_error',
			severity: 'destructive',
			title: 'Tasks request failed',
			detail: input.tasks.error,
			href: DASHBOARD_LINKS.tasks
		});
	}
	if (input.aiUsage?.error) {
		items.push({
			kind: 'ai_usage_error',
			severity: 'destructive',
			title: 'AI usage request failed',
			detail: input.aiUsage.error,
			href: DASHBOARD_LINKS.aiUsage
		});
	} else if (input.aiUsage?.status?.metadata.availability === 'disabled') {
		informational.push({
			kind: 'ai_usage_error',
			severity: 'info',
			title: 'AI usage disabled',
			detail: 'AI usage monitoring is disabled by opt-in configuration.',
			href: DASHBOARD_LINKS.aiUsage
		});
	}

	const complete =
		input.healthState === 'connected' &&
		sources.every(
			(source) =>
				source.hasStatus &&
				source.connected === true &&
				source.freshness === 'fresh' &&
				source.error === null &&
				source.collectorError === null &&
				source.hasSnapshot &&
				!source.truncated &&
				(source.workspaceState === null ||
					source.workspaceState === 'available' ||
					source.workspaceState === 'empty' ||
					source.workspaceState === 'legacy')
		) &&
		items.length === 0 &&
		informational.length === 0;

	return { items, informational, complete };
}

function buildProvenance(input: DashboardInput): ProvenanceView {
	const system = input.system.status?.snapshot?.environment ?? null;
	const containers = input.containers.status?.snapshot?.environment ?? null;
	const projects = input.projects.status?.snapshot?.environment ?? null;
	const agents = input.agents.status?.snapshot?.environment ?? null;
	const openspec = input.openspec.status?.snapshot?.environment ?? null;
	const environments = [system, containers, projects, agents, openspec].filter(
		(environment): environment is CollectionEnvironment => environment !== null
	);
	const hasContainer = environments.includes('container');
	const hasHost = environments.includes('host');
	return {
		system,
		containers,
		projects,
		agents,
		openspec,
		containsContainerData: hasContainer,
		hasMixedProvenance: hasContainer && hasHost
	};
}

export function environmentLabelFor(environment: CollectionEnvironment | null): string | null {
	return environment ? environmentLabel(environment) : null;
}

export function buildDashboardView(input: DashboardInput, now: Date = new Date()): DashboardView {
	const system = buildSystemInfrastructure(input.system);
	const sources: SourceStatus[] = [
		sourceStatus('system', input.system),
		sourceStatus('containers', input.containers),
		sourceStatus('projects', input.projects),
		sourceStatus('agents', input.agents),
		sourceStatus('openspec', input.openspec)
	];
	const backend = buildBackendStatus(input.healthState);
	const projects = buildProjectSummary(input.projects);
	const agents = buildAgentSummary(input.agents);
	const openspec = buildOpenSpecSummary(input.openspec);
	const containers = buildContainerSummary(input.containers);
	const dailyFocus = buildDailyFocus(input.tasks, now);
	const aiUsage = buildAiUsageView(input.aiUsage, now.getTime());
	const anyLoading =
		system.loading ||
		input.containers.loading ||
		input.projects.loading ||
		input.agents.loading ||
		input.openspec.loading ||
		(input.tasks?.loading ?? false) ||
		(input.aiUsage?.loading ?? false);
	return {
		backend,
		dailyFocus,
		aiUsage,
		summary: {
			projects,
			agents,
			openspec,
			containers,
			cards: buildSummaryCards(projects, agents, openspec, containers)
		},
		activeDevelopment: {
			dirty: buildDirtyList(input.projects),
			branches: buildBranchesList(input.projects, input.agents),
			agents: buildActiveAgentsList(input.agents),
			openspec: buildOpenSpecList(input.openspec)
		},
		infrastructure: {
			system,
			sources,
			backend,
			serviceHealth: buildServiceHealth(sources, backend, containers)
		},
		attention: buildAttention(input, sources),
		provenance: buildProvenance(input),
		anyLoading
	};
}

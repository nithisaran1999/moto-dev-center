import type { AgentIntegration, AgentState, AgentWorkspaceAssociation } from './agents.svelte';
import type { CollectionEnvironment, WorkingTreeStatus } from './projects.svelte';
import type { TaskStatus } from './tasks';
import { parseWorkspaceMetadata, type WorkspaceMetadataStatus } from './workspace-metadata';

export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';
export type IntegrationBranchSource =
	| 'explicit_override'
	| 'workmux_base_branch'
	| 'origin_head'
	| 'main_worktree_branch'
	| 'unresolved';
export type WorktreeMergeState = 'merged' | 'unmerged' | 'unknown';
export type WorktreeUnpushedState = 'none' | 'some' | 'unknown';
export type WorktreeGitState = 'clean' | 'dirty' | 'conflicted' | 'unknown';
export type WorktreeActivityState = 'active' | 'inactive' | 'potentially_abandoned' | 'unknown';
export type CleanupReadinessState = 'ready' | 'blocked' | 'unknown' | 'not_applicable';
export type TaskContextAvailability = 'available' | 'disabled' | 'unavailable' | 'incompatible';
export type LifecycleWorkspaceKind = 'main_worktree' | 'linked_worktree';

export const AGENT_LIFECYCLE_STATES: readonly AgentState[] = [
	'working',
	'idle',
	'waiting',
	'completed',
	'error',
	'stale',
	'unknown'
];
export const GIT_STATES: readonly WorktreeGitState[] = ['clean', 'dirty', 'conflicted', 'unknown'];
export const MERGE_STATES: readonly WorktreeMergeState[] = ['merged', 'unmerged', 'unknown'];
export const UNPUSHED_STATES: readonly WorktreeUnpushedState[] = ['none', 'some', 'unknown'];
export const ACTIVITY_STATES: readonly WorktreeActivityState[] = [
	'active',
	'inactive',
	'potentially_abandoned',
	'unknown'
];
export const CLEANUP_STATES: readonly CleanupReadinessState[] = [
	'ready',
	'blocked',
	'unknown',
	'not_applicable'
];

export type LifecycleReasonCode =
	| 'main_worktree_only'
	| 'uncommitted_changes'
	| 'untracked_files'
	| 'merge_conflicts'
	| 'unmerged_branch'
	| 'merge_status_unknown'
	| 'integration_branch_unresolved'
	| 'unpushed_commits'
	| 'unpushed_status_unknown'
	| 'detached_head'
	| 'missing_lifecycle_metadata'
	| 'associated_task'
	| 'working_agent'
	| 'waiting_agent'
	| 'idle_agent'
	| 'stale_agent'
	| 'unknown_agent'
	| 'project_context_unavailable'
	| 'project_context_stale'
	| 'project_context_disconnected'
	| 'project_context_truncated'
	| 'workspace_metadata_unavailable'
	| 'agent_context_disabled'
	| 'agent_context_unavailable'
	| 'agent_context_unsupported'
	| 'agent_context_stale'
	| 'agent_context_truncated'
	| 'agent_context_disconnected'
	| 'task_context_disabled'
	| 'task_context_unavailable'
	| 'task_context_incompatible'
	| 'task_context_truncated'
	| 'read_only_cleanup_candidate'
	| 'active_agent_signal'
	| 'active_task_signal'
	| 'recent_activity'
	| 'inactive_beyond_window'
	| 'abandoned_threshold_exceeded'
	| 'activity_unknown'
	| 'terminal_agent_context';

export interface WorktreeLifecycle {
	integration_branch: string | null;
	integration_branch_source: IntegrationBranchSource;
	integration_branch_reason: string | null;
	merge_state: WorktreeMergeState;
	merge_reason: string | null;
	unpushed_state: WorktreeUnpushedState;
	unpushed_commits: number | null;
	unpushed_commits_truncated: boolean;
	upstream_ref: string | null;
	unpushed_reason: string | null;
	last_observed_activity_unix_ms: number | null;
	activity_reason: string | null;
}

export interface LifecycleReason {
	code: LifecycleReasonCode;
	message: string;
}

export interface CleanupReadiness {
	state: CleanupReadinessState;
	reasons: LifecycleReason[];
}

export interface LifecycleTaskReference {
	id: string;
	status: TaskStatus;
	archived: boolean;
}

export interface WorktreeLifecycleAssessment {
	kind: LifecycleWorkspaceKind;
	project_name: string;
	project_path: string;
	worktree_path: string;
	branch: string | null;
	detached_head: boolean;
	head_commit: string | null;
	working_tree: WorkingTreeStatus;
	environment: CollectionEnvironment;
	lifecycle: WorktreeLifecycle | null;
	git_state: WorktreeGitState;
	merge_state: WorktreeMergeState;
	unpushed_state: WorktreeUnpushedState;
	activity_state: WorktreeActivityState;
	activity_reasons: LifecycleReason[];
	cleanup: CleanupReadiness;
	associated_tasks: LifecycleTaskReference[];
	associated_agents: string[];
}

export interface AgentCleanupImpact {
	blocks_cleanup: boolean;
	reason: string | null;
}

export interface AgentLifecycleAssessment {
	agent_type: string;
	session_id: string;
	reported_state: AgentState;
	state: AgentState;
	status_updated_at_unix_ms: number;
	heartbeat_unix_ms: number;
	workspace: AgentWorkspaceAssociation;
	cleanup: AgentCleanupImpact;
}

export interface LifecycleSourceContext {
	freshness: SnapshotFreshness;
	snapshot_age_seconds: number | null;
	connected: boolean;
	last_error: string | null;
	environment: CollectionEnvironment | null;
	collected_at_unix_ms: number | null;
	truncated: boolean;
	workspace_metadata: WorkspaceMetadataStatus | null;
}

export interface LifecycleAgentContext extends LifecycleSourceContext {
	integrations: AgentIntegration[];
	stale_after_seconds: number | null;
}

export interface LifecycleTaskContext {
	availability: TaskContextAvailability;
	reason: string | null;
	truncated: boolean;
}

export interface WorkspaceLifecycleContext {
	projects: LifecycleSourceContext;
	agents: LifecycleAgentContext;
	tasks: LifecycleTaskContext;
}

export interface WorkspaceLifecycleResponse {
	generated_at_unix_ms: number;
	context: WorkspaceLifecycleContext;
	worktrees: WorktreeLifecycleAssessment[];
	agents: AgentLifecycleAssessment[];
}

const FRESHNESS = ['fresh', 'stale', 'unavailable'] as const;
const ENVIRONMENTS = ['host', 'container'] as const;
const INTEGRATION_SOURCES = [
	'explicit_override',
	'workmux_base_branch',
	'origin_head',
	'main_worktree_branch',
	'unresolved'
] as const;
const TASK_AVAILABILITY = ['available', 'disabled', 'unavailable', 'incompatible'] as const;
const TASK_STATUSES = ['backlog', 'todo', 'in_progress', 'review', 'done'] as const;
const WORKSPACE_KINDS = ['main_worktree', 'linked_worktree'] as const;
const WORKSPACE_MATCHES = ['project', 'worktree', 'unmatched'] as const;
const INTEGRATION_KINDS = ['pi_project_status_bridge', 'workmux_native_status'] as const;
const INTEGRATION_STATUSES = ['active', 'disabled', 'unavailable', 'unsupported'] as const;
const REASON_CODES: readonly LifecycleReasonCode[] = [
	'main_worktree_only',
	'uncommitted_changes',
	'untracked_files',
	'merge_conflicts',
	'unmerged_branch',
	'merge_status_unknown',
	'integration_branch_unresolved',
	'unpushed_commits',
	'unpushed_status_unknown',
	'detached_head',
	'missing_lifecycle_metadata',
	'associated_task',
	'working_agent',
	'waiting_agent',
	'idle_agent',
	'stale_agent',
	'unknown_agent',
	'project_context_unavailable',
	'project_context_stale',
	'project_context_disconnected',
	'project_context_truncated',
	'workspace_metadata_unavailable',
	'agent_context_disabled',
	'agent_context_unavailable',
	'agent_context_unsupported',
	'agent_context_stale',
	'agent_context_truncated',
	'agent_context_disconnected',
	'task_context_disabled',
	'task_context_unavailable',
	'task_context_incompatible',
	'task_context_truncated',
	'read_only_cleanup_candidate',
	'active_agent_signal',
	'active_task_signal',
	'recent_activity',
	'inactive_beyond_window',
	'abandoned_threshold_exceeded',
	'activity_unknown',
	'terminal_agent_context'
];

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function hasExactKeys(value: Record<string, unknown>, keys: readonly string[]): boolean {
	const actual = Object.keys(value);
	return actual.length === keys.length && keys.every((key) => key in value);
}

function isEnum<T extends string>(value: unknown, values: readonly T[]): value is T {
	return typeof value === 'string' && values.includes(value as T);
}

function isBoolean(value: unknown): value is boolean {
	return typeof value === 'boolean';
}

function isUnsigned(value: unknown): value is number {
	return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

function isPositive(value: unknown): value is number {
	return isUnsigned(value) && value > 0;
}

function nullableUnsigned(value: unknown): value is number | null {
	return value === null || isUnsigned(value);
}

function safeString(value: unknown, max = 4096, allowEmpty = false): value is string {
	return (
		typeof value === 'string' &&
		(allowEmpty || value.length > 0) &&
		value.length <= max &&
		!Array.from(value).some((character) => {
			const code = character.charCodeAt(0);
			return code < 32 || code === 127;
		})
	);
}

function nullableString(value: unknown, max = 4096): value is string | null {
	return value === null || safeString(value, max);
}

function safeRef(value: unknown): value is string {
	return (
		safeString(value, 255) &&
		!/\s|\.\.|@\{|~|\^|:|\?|\*|\[|\\/.test(value) &&
		!value.startsWith('/') &&
		!value.endsWith('/') &&
		!value.endsWith('.') &&
		!value.endsWith('.lock') &&
		!value.includes('//')
	);
}

function safePath(value: unknown): value is string {
	return safeString(value) && value.startsWith('/');
}

function safeReason(value: unknown): value is string {
	return safeString(value, 256) && value.trim().length > 0;
}

function parseWorkingTree(value: unknown): WorkingTreeStatus | null {
	if (
		!isRecord(value) ||
		!hasExactKeys(value, [
			'clean',
			'staged',
			'unstaged',
			'untracked',
			'conflicted',
			'has_conflicts'
		]) ||
		!isBoolean(value.clean) ||
		!isBoolean(value.has_conflicts)
	) {
		return null;
	}
	for (const key of ['staged', 'unstaged', 'untracked', 'conflicted']) {
		if (!isUnsigned(value[key])) return null;
	}
	return {
		clean: value.clean,
		staged: value.staged as number,
		unstaged: value.unstaged as number,
		untracked: value.untracked as number,
		conflicted: value.conflicted as number,
		has_conflicts: value.has_conflicts
	};
}

function parseLifecycle(value: unknown): WorktreeLifecycle | null {
	if (!isRecord(value)) return null;
	const keys = [
		'integration_branch',
		'integration_branch_source',
		'integration_branch_reason',
		'merge_state',
		'merge_reason',
		'unpushed_state',
		'unpushed_commits',
		'unpushed_commits_truncated',
		'upstream_ref',
		'unpushed_reason',
		'last_observed_activity_unix_ms',
		'activity_reason'
	];
	if (!hasExactKeys(value, keys)) return null;
	if (
		!(value.integration_branch === null || safeRef(value.integration_branch)) ||
		!isEnum(value.integration_branch_source, INTEGRATION_SOURCES) ||
		!(value.integration_branch_reason === null || safeReason(value.integration_branch_reason)) ||
		!isEnum(value.merge_state, MERGE_STATES) ||
		!(value.merge_reason === null || safeReason(value.merge_reason)) ||
		!isEnum(value.unpushed_state, UNPUSHED_STATES) ||
		!nullableUnsigned(value.unpushed_commits) ||
		!isBoolean(value.unpushed_commits_truncated) ||
		!(value.upstream_ref === null || safeRef(value.upstream_ref)) ||
		!(value.unpushed_reason === null || safeReason(value.unpushed_reason)) ||
		!nullableUnsigned(value.last_observed_activity_unix_ms) ||
		!(value.activity_reason === null || safeReason(value.activity_reason))
	) {
		return null;
	}
	if (
		(value.integration_branch_source === 'unresolved') !== (value.integration_branch === null) ||
		(value.merge_state !== 'unknown' && value.integration_branch === null) ||
		(value.unpushed_state === 'some' &&
			(!isPositive(value.unpushed_commits) || value.unpushed_commits > 500)) ||
		(value.unpushed_state !== 'some' && value.unpushed_commits !== null) ||
		value.last_observed_activity_unix_ms === 0
	) {
		return null;
	}
	return {
		integration_branch: value.integration_branch,
		integration_branch_source: value.integration_branch_source,
		integration_branch_reason: value.integration_branch_reason,
		merge_state: value.merge_state,
		merge_reason: value.merge_reason,
		unpushed_state: value.unpushed_state,
		unpushed_commits: value.unpushed_commits,
		unpushed_commits_truncated: value.unpushed_commits_truncated,
		upstream_ref: value.upstream_ref,
		unpushed_reason: value.unpushed_reason,
		last_observed_activity_unix_ms: value.last_observed_activity_unix_ms,
		activity_reason: value.activity_reason
	};
}

function parseReason(value: unknown): LifecycleReason | null {
	if (
		!isRecord(value) ||
		!hasExactKeys(value, ['code', 'message']) ||
		!isEnum(value.code, REASON_CODES) ||
		!safeReason(value.message)
	) {
		return null;
	}
	return { code: value.code, message: value.message };
}

function parseReasons(value: unknown): LifecycleReason[] | null {
	if (!Array.isArray(value)) return null;
	const reasons: LifecycleReason[] = [];
	for (const item of value) {
		const parsed = parseReason(item);
		if (!parsed) return null;
		reasons.push(parsed);
	}
	return reasons;
}

function parseCleanup(value: unknown): CleanupReadiness | null {
	if (!isRecord(value) || !hasExactKeys(value, ['state', 'reasons'])) return null;
	if (!isEnum(value.state, CLEANUP_STATES)) return null;
	const reasons = parseReasons(value.reasons);
	return reasons ? { state: value.state, reasons } : null;
}

function parseTaskReference(value: unknown): LifecycleTaskReference | null {
	if (
		!isRecord(value) ||
		!hasExactKeys(value, ['id', 'status', 'archived']) ||
		!safeString(value.id, 128) ||
		!isEnum(value.status, TASK_STATUSES) ||
		!isBoolean(value.archived)
	) {
		return null;
	}
	return { id: value.id, status: value.status, archived: value.archived };
}

function parseWorktree(value: unknown): WorktreeLifecycleAssessment | null {
	if (!isRecord(value)) return null;
	const keys = [
		'kind',
		'project_name',
		'project_path',
		'worktree_path',
		'branch',
		'detached_head',
		'head_commit',
		'working_tree',
		'environment',
		'lifecycle',
		'git_state',
		'merge_state',
		'unpushed_state',
		'activity_state',
		'activity_reasons',
		'cleanup',
		'associated_tasks',
		'associated_agents'
	];
	if (!hasExactKeys(value, keys)) return null;
	const workingTree = parseWorkingTree(value.working_tree);
	const lifecycle = value.lifecycle === null ? null : parseLifecycle(value.lifecycle);
	const activityReasons = parseReasons(value.activity_reasons);
	const cleanup = parseCleanup(value.cleanup);
	if (
		!isEnum(value.kind, WORKSPACE_KINDS) ||
		!safeString(value.project_name, 256) ||
		!safePath(value.project_path) ||
		!safePath(value.worktree_path) ||
		!nullableString(value.branch, 255) ||
		!isBoolean(value.detached_head) ||
		!nullableString(value.head_commit, 128) ||
		!workingTree ||
		!isEnum(value.environment, ENVIRONMENTS) ||
		(value.lifecycle !== null && !lifecycle) ||
		!isEnum(value.git_state, GIT_STATES) ||
		!isEnum(value.merge_state, MERGE_STATES) ||
		!isEnum(value.unpushed_state, UNPUSHED_STATES) ||
		!isEnum(value.activity_state, ACTIVITY_STATES) ||
		!activityReasons ||
		!cleanup ||
		!Array.isArray(value.associated_tasks) ||
		!Array.isArray(value.associated_agents) ||
		!value.associated_agents.every((agent) => safeString(agent, 512))
	) {
		return null;
	}
	const tasks: LifecycleTaskReference[] = [];
	for (const item of value.associated_tasks) {
		const task = parseTaskReference(item);
		if (!task) return null;
		tasks.push(task);
	}
	return {
		kind: value.kind,
		project_name: value.project_name,
		project_path: value.project_path,
		worktree_path: value.worktree_path,
		branch: value.branch,
		detached_head: value.detached_head,
		head_commit: value.head_commit,
		working_tree: workingTree,
		environment: value.environment,
		lifecycle,
		git_state: value.git_state,
		merge_state: value.merge_state,
		unpushed_state: value.unpushed_state,
		activity_state: value.activity_state,
		activity_reasons: activityReasons,
		cleanup,
		associated_tasks: tasks,
		associated_agents: value.associated_agents
	};
}

function parseWorkspace(value: unknown): AgentWorkspaceAssociation | null {
	if (
		!isRecord(value) ||
		!hasExactKeys(value, [
			'workspace_path',
			'match_kind',
			'project_name',
			'project_path',
			'worktree_path',
			'branch'
		]) ||
		!safePath(value.workspace_path) ||
		!isEnum(value.match_kind, WORKSPACE_MATCHES) ||
		!nullableString(value.project_name, 256) ||
		!(value.project_path === null || safePath(value.project_path)) ||
		!(value.worktree_path === null || safePath(value.worktree_path)) ||
		!nullableString(value.branch, 255)
	) {
		return null;
	}
	return {
		workspace_path: value.workspace_path,
		match_kind: value.match_kind,
		project_name: value.project_name,
		project_path: value.project_path,
		worktree_path: value.worktree_path,
		branch: value.branch
	};
}

function parseAgent(value: unknown): AgentLifecycleAssessment | null {
	if (!isRecord(value)) return null;
	const keys = [
		'agent_type',
		'session_id',
		'reported_state',
		'state',
		'status_updated_at_unix_ms',
		'heartbeat_unix_ms',
		'workspace',
		'cleanup'
	];
	const workspace = isRecord(value) ? parseWorkspace(value.workspace) : null;
	if (
		!hasExactKeys(value, keys) ||
		!safeString(value.agent_type, 64) ||
		!safeString(value.session_id, 256) ||
		!isEnum(value.reported_state, AGENT_LIFECYCLE_STATES) ||
		!isEnum(value.state, AGENT_LIFECYCLE_STATES) ||
		!isPositive(value.status_updated_at_unix_ms) ||
		!isPositive(value.heartbeat_unix_ms) ||
		!workspace ||
		!isRecord(value.cleanup) ||
		!hasExactKeys(value.cleanup, ['blocks_cleanup', 'reason']) ||
		!isBoolean(value.cleanup.blocks_cleanup) ||
		!nullableString(value.cleanup.reason, 256)
	) {
		return null;
	}
	return {
		agent_type: value.agent_type,
		session_id: value.session_id,
		reported_state: value.reported_state,
		state: value.state,
		status_updated_at_unix_ms: value.status_updated_at_unix_ms,
		heartbeat_unix_ms: value.heartbeat_unix_ms,
		workspace,
		cleanup: {
			blocks_cleanup: value.cleanup.blocks_cleanup,
			reason: value.cleanup.reason
		}
	};
}

function parseIntegrations(value: unknown): AgentIntegration[] | null {
	if (!Array.isArray(value)) return null;
	const integrations: AgentIntegration[] = [];
	for (const item of value) {
		if (
			!isRecord(item) ||
			!hasExactKeys(item, ['kind', 'status']) ||
			!isEnum(item.kind, INTEGRATION_KINDS) ||
			!isEnum(item.status, INTEGRATION_STATUSES)
		) {
			return null;
		}
		integrations.push({ kind: item.kind, status: item.status });
	}
	return integrations;
}

function parseSourceContext(
	value: unknown,
	additionalKeys: readonly string[] = []
): LifecycleSourceContext | null {
	if (!isRecord(value)) return null;
	const keys = [
		'freshness',
		'snapshot_age_seconds',
		'connected',
		'last_error',
		'environment',
		'collected_at_unix_ms',
		'truncated',
		'workspace_metadata',
		...additionalKeys
	];
	if (!hasExactKeys(value, keys)) return null;
	const metadata =
		value.workspace_metadata === null ? null : parseWorkspaceMetadata(value.workspace_metadata);
	if (
		!isEnum(value.freshness, FRESHNESS) ||
		!nullableUnsigned(value.snapshot_age_seconds) ||
		!isBoolean(value.connected) ||
		!nullableString(value.last_error, 512) ||
		!(value.environment === null || isEnum(value.environment, ENVIRONMENTS)) ||
		!nullableUnsigned(value.collected_at_unix_ms) ||
		!isBoolean(value.truncated) ||
		(value.workspace_metadata !== null && !metadata)
	) {
		return null;
	}
	return {
		freshness: value.freshness,
		snapshot_age_seconds: value.snapshot_age_seconds,
		connected: value.connected,
		last_error: value.last_error,
		environment: value.environment,
		collected_at_unix_ms: value.collected_at_unix_ms,
		truncated: value.truncated,
		workspace_metadata: metadata
	};
}

function parseContext(value: unknown): WorkspaceLifecycleContext | null {
	if (!isRecord(value) || !hasExactKeys(value, ['projects', 'agents', 'tasks'])) return null;
	const projects = parseSourceContext(value.projects);
	if (!projects || !isRecord(value.agents)) return null;
	const agentSource = parseSourceContext(value.agents, ['integrations', 'stale_after_seconds']);
	const integrations = parseIntegrations(value.agents.integrations);
	if (
		!agentSource ||
		!integrations ||
		!hasExactKeys(value.agents, [
			'freshness',
			'snapshot_age_seconds',
			'connected',
			'last_error',
			'environment',
			'collected_at_unix_ms',
			'truncated',
			'workspace_metadata',
			'integrations',
			'stale_after_seconds'
		]) ||
		!nullableUnsigned(value.agents.stale_after_seconds) ||
		!isRecord(value.tasks) ||
		!hasExactKeys(value.tasks, ['availability', 'reason', 'truncated']) ||
		!isEnum(value.tasks.availability, TASK_AVAILABILITY) ||
		!nullableString(value.tasks.reason, 256) ||
		!isBoolean(value.tasks.truncated)
	) {
		return null;
	}
	return {
		projects,
		agents: {
			...agentSource,
			integrations,
			stale_after_seconds: value.agents.stale_after_seconds
		},
		tasks: {
			availability: value.tasks.availability,
			reason: value.tasks.reason,
			truncated: value.tasks.truncated
		}
	};
}

export function parseWorkspaceLifecycleResponse(value: unknown): WorkspaceLifecycleResponse | null {
	if (
		!isRecord(value) ||
		!hasExactKeys(value, ['generated_at_unix_ms', 'context', 'worktrees', 'agents']) ||
		!isPositive(value.generated_at_unix_ms) ||
		!Array.isArray(value.worktrees) ||
		!Array.isArray(value.agents)
	) {
		return null;
	}
	const context = parseContext(value.context);
	if (!context) return null;
	const worktrees: WorktreeLifecycleAssessment[] = [];
	for (const item of value.worktrees) {
		const worktree = parseWorktree(item);
		if (!worktree) return null;
		worktrees.push(worktree);
	}
	const agents: AgentLifecycleAssessment[] = [];
	for (const item of value.agents) {
		const agent = parseAgent(item);
		if (!agent) return null;
		agents.push(agent);
	}
	return { generated_at_unix_ms: value.generated_at_unix_ms, context, worktrees, agents };
}

export interface WorktreeFilters {
	git: WorktreeGitState | '';
	merge: WorktreeMergeState | '';
	unpushed: WorktreeUnpushedState | '';
	activity: WorktreeActivityState | '';
	cleanup: CleanupReadinessState | '';
	worktree: string;
	project: string;
}

export function defaultWorktreeFilters(): WorktreeFilters {
	return { git: '', merge: '', unpushed: '', activity: '', cleanup: '', worktree: '', project: '' };
}

export function filterWorktrees(
	worktrees: readonly WorktreeLifecycleAssessment[],
	filters: WorktreeFilters
): WorktreeLifecycleAssessment[] {
	return worktrees.filter(
		(worktree) =>
			(!filters.git || worktree.git_state === filters.git) &&
			(!filters.merge || worktree.merge_state === filters.merge) &&
			(!filters.unpushed || worktree.unpushed_state === filters.unpushed) &&
			(!filters.activity || worktree.activity_state === filters.activity) &&
			(!filters.cleanup || worktree.cleanup.state === filters.cleanup) &&
			(!filters.worktree || worktree.worktree_path === filters.worktree) &&
			(!filters.project || worktree.project_path === filters.project)
	);
}

export type AgentAssociationFilter = 'associated' | 'unassociated' | '';
export interface AgentFilters {
	lifecycle: AgentState | '';
	association: AgentAssociationFilter;
	workspace: string;
}

export function defaultAgentFilters(): AgentFilters {
	return { lifecycle: '', association: '', workspace: '' };
}

export function filterAgents(
	agents: readonly AgentLifecycleAssessment[],
	filters: AgentFilters
): AgentLifecycleAssessment[] {
	return agents.filter(
		(agent) =>
			(!filters.lifecycle || agent.state === filters.lifecycle) &&
			(!filters.workspace || agent.workspace.workspace_path === filters.workspace) &&
			(!filters.association ||
				(filters.association === 'associated'
					? agent.workspace.match_kind !== 'unmatched'
					: agent.workspace.match_kind === 'unmatched'))
	);
}

export type SortDirection = 'asc' | 'desc';

export type WorktreeSortField =
	'project' | 'branch' | 'git' | 'merge' | 'unpushed' | 'activity' | 'cleanup' | 'activityAt';

export interface WorktreeSort {
	field: WorktreeSortField;
	direction: SortDirection;
}

export function defaultWorktreeSort(): WorktreeSort {
	return { field: 'cleanup', direction: 'asc' };
}

export interface WorktreeSummary {
	total: number;
	ready: number;
	blocked: number;
	unknown: number;
	notApplicable: number;
	dirty: number;
	conflicted: number;
	unpushed: number;
	active: number;
}

export interface AgentSort {
	field: AgentSortField;
	direction: SortDirection;
}

export type AgentSortField =
	'agent' | 'state' | 'association' | 'heartbeat' | 'cleanup' | 'workspace';

export function defaultAgentSort(): AgentSort {
	return { field: 'state', direction: 'asc' };
}

export interface AgentSummary {
	total: number;
	working: number;
	idle: number;
	waiting: number;
	completed: number;
	error: number;
	stale: number;
	unknown: number;
	blocking: number;
	unassociated: number;
}

function normalizedQuery(query: string): string {
	return query.trim().toLowerCase();
}

function matchesSearch(needle: string, values: readonly (string | null | undefined)[]): boolean {
	if (!needle) return true;
	return values.some((value) => value?.toLowerCase().includes(needle));
}

function compareSortValues(left: string | number, right: string | number): number {
	if (typeof left === 'number' && typeof right === 'number') return left - right;
	const leftText = String(left).toLowerCase();
	const rightText = String(right).toLowerCase();
	if (leftText < rightText) return -1;
	if (leftText > rightText) return 1;
	return 0;
}

function rank(value: string, order: readonly string[]): number {
	const index = order.indexOf(value);
	return index < 0 ? order.length : index;
}

export function searchWorktrees(
	worktrees: readonly WorktreeLifecycleAssessment[],
	query: string
): WorktreeLifecycleAssessment[] {
	const needle = normalizedQuery(query);
	if (!needle) return [...worktrees];
	return worktrees.filter((worktree) => {
		const lifecycle = worktree.lifecycle;
		return matchesSearch(needle, [
			worktree.project_name,
			worktree.project_path,
			worktree.worktree_path,
			worktree.branch,
			worktree.detached_head ? 'detached head' : null,
			lifecycleLabel(worktree.git_state),
			lifecycleLabel(worktree.merge_state),
			lifecycleLabel(worktree.unpushed_state),
			lifecycleLabel(worktree.activity_state),
			lifecycleLabel(worktree.cleanup.state),
			lifecycle?.integration_branch,
			lifecycle ? lifecycleLabel(lifecycle.integration_branch_source) : null,
			lifecycle?.upstream_ref,
			lifecycle?.integration_branch_reason,
			lifecycle?.merge_reason,
			lifecycle?.unpushed_reason,
			lifecycle?.activity_reason,
			...worktree.associated_agents,
			...worktree.associated_tasks.flatMap((task) => [
				task.id,
				task.status,
				task.archived ? 'archived' : 'active'
			]),
			...worktree.activity_reasons.flatMap((reason) => [
				reason.code,
				reason.message,
				reasonCodeLabel(reason.code)
			]),
			...worktree.cleanup.reasons.flatMap((reason) => [
				reason.code,
				reason.message,
				reasonCodeLabel(reason.code)
			])
		]);
	});
}

function worktreeSortValue(
	worktree: WorktreeLifecycleAssessment,
	field: WorktreeSortField
): string | number {
	switch (field) {
		case 'project':
			return worktree.project_name;
		case 'branch':
			return worktree.branch ?? '';
		case 'git':
			return rank(worktree.git_state, ['conflicted', 'dirty', 'unknown', 'clean']);
		case 'merge':
			return rank(worktree.merge_state, ['unmerged', 'unknown', 'merged']);
		case 'unpushed':
			return rank(worktree.unpushed_state, ['some', 'unknown', 'none']);
		case 'activity':
			return rank(worktree.activity_state, [
				'active',
				'potentially_abandoned',
				'inactive',
				'unknown'
			]);
		case 'cleanup':
			return rank(worktree.cleanup.state, ['ready', 'blocked', 'unknown', 'not_applicable']);
		case 'activityAt':
			return worktree.lifecycle?.last_observed_activity_unix_ms ?? 0;
	}
}

export function sortWorktrees(
	worktrees: readonly WorktreeLifecycleAssessment[],
	sort: WorktreeSort
): WorktreeLifecycleAssessment[] {
	return [...worktrees].sort((left, right) => {
		const comparison = compareSortValues(
			worktreeSortValue(left, sort.field),
			worktreeSortValue(right, sort.field)
		);
		if (comparison !== 0) return sort.direction === 'asc' ? comparison : -comparison;
		const projectComparison = compareSortValues(left.project_name, right.project_name);
		if (projectComparison !== 0) return projectComparison;
		return compareSortValues(left.worktree_path, right.worktree_path);
	});
}

export function summarizeWorktrees(
	worktrees: readonly WorktreeLifecycleAssessment[]
): WorktreeSummary {
	const summary: WorktreeSummary = {
		total: worktrees.length,
		ready: 0,
		blocked: 0,
		unknown: 0,
		notApplicable: 0,
		dirty: 0,
		conflicted: 0,
		unpushed: 0,
		active: 0
	};
	for (const worktree of worktrees) {
		switch (worktree.cleanup.state) {
			case 'ready':
				summary.ready += 1;
				break;
			case 'blocked':
				summary.blocked += 1;
				break;
			case 'unknown':
				summary.unknown += 1;
				break;
			case 'not_applicable':
				summary.notApplicable += 1;
				break;
		}
		if (worktree.git_state === 'dirty') summary.dirty += 1;
		if (worktree.git_state === 'conflicted') summary.conflicted += 1;
		if (worktree.unpushed_state === 'some') summary.unpushed += 1;
		if (worktree.activity_state === 'active') summary.active += 1;
	}
	return summary;
}

export function searchAgents(
	agents: readonly AgentLifecycleAssessment[],
	query: string
): AgentLifecycleAssessment[] {
	const needle = normalizedQuery(query);
	if (!needle) return [...agents];
	return agents.filter((agent) =>
		matchesSearch(needle, [
			agent.agent_type,
			agent.session_id,
			agent.state,
			lifecycleLabel(agent.state),
			lifecycleLabel(agent.reported_state),
			agent.workspace.match_kind,
			agent.workspace.match_kind === 'unmatched' ? 'unassociated' : 'associated',
			agent.workspace.workspace_path,
			agent.workspace.project_name,
			agent.workspace.project_path,
			agent.workspace.worktree_path,
			agent.workspace.branch,
			agent.cleanup.reason,
			agent.cleanup.blocks_cleanup ? 'blocks cleanup' : 'terminal context'
		])
	);
}

function agentSortValue(agent: AgentLifecycleAssessment, field: AgentSortField): string | number {
	switch (field) {
		case 'agent':
			return `${agent.agent_type}:${agent.session_id}`;
		case 'state':
			return rank(agent.state, [
				'working',
				'waiting',
				'idle',
				'stale',
				'unknown',
				'error',
				'completed'
			]);
		case 'association':
			return rank(agent.workspace.match_kind, ['worktree', 'project', 'unmatched']);
		case 'heartbeat':
			return agent.heartbeat_unix_ms;
		case 'cleanup':
			return agent.cleanup.blocks_cleanup ? 0 : 1;
		case 'workspace':
			return agent.workspace.workspace_path;
	}
}

export function sortAgents(
	agents: readonly AgentLifecycleAssessment[],
	sort: AgentSort
): AgentLifecycleAssessment[] {
	return [...agents].sort((left, right) => {
		const comparison = compareSortValues(
			agentSortValue(left, sort.field),
			agentSortValue(right, sort.field)
		);
		if (comparison !== 0) return sort.direction === 'asc' ? comparison : -comparison;
		const agentComparison = compareSortValues(left.agent_type, right.agent_type);
		if (agentComparison !== 0) return agentComparison;
		const sessionComparison = compareSortValues(left.session_id, right.session_id);
		if (sessionComparison !== 0) return sessionComparison;
		return compareSortValues(left.workspace.workspace_path, right.workspace.workspace_path);
	});
}

export function summarizeAgents(agents: readonly AgentLifecycleAssessment[]): AgentSummary {
	const summary: AgentSummary = {
		total: agents.length,
		working: 0,
		idle: 0,
		waiting: 0,
		completed: 0,
		error: 0,
		stale: 0,
		unknown: 0,
		blocking: 0,
		unassociated: 0
	};
	for (const agent of agents) {
		summary[agent.state] += 1;
		if (agent.cleanup.blocks_cleanup) summary.blocking += 1;
		if (agent.workspace.match_kind === 'unmatched') summary.unassociated += 1;
	}
	return summary;
}

export function lifecycleLabel(value: string): string {
	const labels: Record<string, string> = {
		clean: 'Clean',
		dirty: 'Dirty',
		conflicted: 'Conflicted',
		unknown: 'Unknown',
		merged: 'Merged',
		unmerged: 'Unmerged',
		none: 'No unpushed commits',
		some: 'Unpushed commits',
		active: 'Active',
		inactive: 'Inactive',
		potentially_abandoned: 'Potentially abandoned',
		ready: 'Read-only cleanup candidate',
		blocked: 'Cleanup blocked',
		not_applicable: 'Not applicable',
		working: 'Working',
		idle: 'Idle',
		waiting: 'Waiting',
		completed: 'Completed',
		error: 'Error',
		stale: 'Stale',
		explicit_override: 'Explicit override',
		workmux_base_branch: 'Workmux base branch',
		origin_head: 'origin/HEAD',
		main_worktree_branch: 'Main worktree branch',
		unresolved: 'Unresolved integration branch'
	};
	return labels[value] ?? 'Unknown';
}

export function reasonCodeLabel(code: LifecycleReasonCode): string {
	const labels: Partial<Record<LifecycleReasonCode, string>> = {
		read_only_cleanup_candidate: 'Read-only candidate',
		idle_agent: 'Idle agent blocks cleanup',
		stale_agent: 'Stale agent requires review',
		unknown_agent: 'Unknown agent requires review'
	};
	return (
		labels[code] ??
		code
			.split('_')
			.map((part) => part.charAt(0).toUpperCase() + part.slice(1))
			.join(' ')
	);
}

export function lifecycleReasonText(reason: LifecycleReason): string {
	return `${reasonCodeLabel(reason.code)}: ${reason.message}`;
}

function encodeQuery(entries: Record<string, string | undefined>): string {
	const query = new URLSearchParams();
	for (const [key, value] of Object.entries(entries)) {
		if (value && safeString(value)) query.set(key, value);
	}
	const encoded = query.toString();
	return encoded ? `?${encoded}` : '';
}

export function worktreesHref(filters: {
	worktree?: string;
	project?: string;
	lifecycle?: CleanupReadinessState;
}): string {
	return `/worktrees${encodeQuery({
		worktree: filters.worktree,
		project: filters.project,
		lifecycle: filters.lifecycle
	})}`;
}

export function agentsHref(filters: {
	workspace?: string;
	lifecycle?: AgentState;
	association?: Exclude<AgentAssociationFilter, ''>;
}): string {
	return `/agents${encodeQuery({
		workspace: filters.workspace,
		lifecycle: filters.lifecycle,
		association: filters.association
	})}`;
}

export function tasksHref(filters: { worktree?: string; project?: string }): string {
	return `/tasks${encodeQuery({ worktree: filters.worktree, project: filters.project })}`;
}

interface ParsedQuery {
	values: Map<string, string>;
	invalid: boolean;
}

function parseRawQuery(raw: string, allowed: readonly string[]): ParsedQuery {
	const values = new Map<string, string>();
	let invalid = false;
	for (const part of raw.replace(/^\?/, '').split('&')) {
		if (!part) continue;
		const separator = part.indexOf('=');
		const rawKey = separator < 0 ? part : part.slice(0, separator);
		const rawValue = separator < 0 ? '' : part.slice(separator + 1);
		try {
			const key = decodeURIComponent(rawKey.replaceAll('+', ' '));
			const value = decodeURIComponent(rawValue.replaceAll('+', ' '));
			if (!allowed.includes(key)) continue;
			if (values.has(key) || !safeString(value, 4096, true)) invalid = true;
			else values.set(key, value);
		} catch {
			invalid = true;
		}
	}
	return { values, invalid };
}

export interface WorktreeDeepLink {
	worktree: string;
	project: string;
	cleanup: CleanupReadinessState | '';
	invalid: boolean;
}

export function parseWorktreeDeepLink(raw: string): WorktreeDeepLink {
	const query = parseRawQuery(raw, ['worktree', 'project', 'lifecycle']);
	let invalid = query.invalid;
	const lifecycle = query.values.get('lifecycle') ?? '';
	if (lifecycle && !isEnum(lifecycle, CLEANUP_STATES)) invalid = true;
	return {
		worktree: query.values.get('worktree') ?? '',
		project: query.values.get('project') ?? '',
		cleanup: isEnum(lifecycle, CLEANUP_STATES) ? lifecycle : '',
		invalid
	};
}

export interface AgentDeepLink {
	workspace: string;
	lifecycle: AgentState | '';
	association: AgentAssociationFilter;
	invalid: boolean;
}

export function parseAgentDeepLink(raw: string): AgentDeepLink {
	const query = parseRawQuery(raw, ['workspace', 'lifecycle', 'association']);
	let invalid = query.invalid;
	const lifecycle = query.values.get('lifecycle') ?? '';
	const association = query.values.get('association') ?? '';
	if (lifecycle && !isEnum(lifecycle, AGENT_LIFECYCLE_STATES)) invalid = true;
	if (association && association !== 'associated' && association !== 'unassociated') invalid = true;
	return {
		workspace: query.values.get('workspace') ?? '',
		lifecycle: isEnum(lifecycle, AGENT_LIFECYCLE_STATES) ? lifecycle : '',
		association: association === 'associated' || association === 'unassociated' ? association : '',
		invalid
	};
}

export interface TaskDeepLink {
	worktree: string;
	project: string;
	invalid: boolean;
}

export function parseTaskDeepLink(raw: string): TaskDeepLink {
	const query = parseRawQuery(raw, ['worktree', 'project']);
	return {
		worktree: query.values.get('worktree') ?? '',
		project: query.values.get('project') ?? '',
		invalid: query.invalid
	};
}

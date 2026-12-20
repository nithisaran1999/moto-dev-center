export type TaskStatus = 'backlog' | 'todo' | 'in_progress' | 'review' | 'done';
export type TaskPriority = 'low' | 'medium' | 'high' | 'urgent';
export type TaskArchivedFilter = 'exclude' | 'include' | 'only';
export type TaskSortField = 'created_at' | 'updated_at' | 'due_date' | 'priority' | 'title';
export type AssociationResolutionState = 'resolved' | 'stale' | 'missing' | 'context_unavailable';
export type SnapshotFreshness = 'fresh' | 'stale' | 'unavailable';

export const TASK_STATUSES: readonly TaskStatus[] = [
	'backlog',
	'todo',
	'in_progress',
	'review',
	'done'
];
export const TASK_PRIORITIES: readonly TaskPriority[] = ['low', 'medium', 'high', 'urgent'];
export const TASK_SORT_FIELDS: readonly TaskSortField[] = [
	'updated_at',
	'created_at',
	'due_date',
	'priority',
	'title'
];

export interface AssociationResolution {
	state: AssociationResolutionState;
	snapshot_freshness: SnapshotFreshness | null;
}

export interface TaskAssociations {
	project: AssociationResolution | null;
	worktree: AssociationResolution | null;
	openspec_change: AssociationResolution | null;
}

export interface Task {
	id: string;
	title: string;
	description: string;
	status: TaskStatus;
	priority: TaskPriority;
	due_date: string | null;
	project_path: string | null;
	worktree_path: string | null;
	openspec_change_name: string | null;
	openspec_workspace_path: string | null;
	revision: number;
	created_at_unix_ms: number;
	updated_at_unix_ms: number;
	archived_at_unix_ms: number | null;
}

export interface TaskView extends Task {
	associations: TaskAssociations;
}

export interface TaskListResponse {
	items: TaskView[];
	total: number;
	limit: number;
	offset: number;
}

export interface TaskQueryParams {
	q: string;
	status: string;
	priority: string;
	project: string;
	worktree: string;
	archived: TaskArchivedFilter;
	sort: TaskSortField;
	order: 'asc' | 'desc';
	limit: number;
	offset: number;
}

export interface TaskApiError {
	status: number;
	code: string;
	message: string;
	field: string | null;
	current: TaskView | null;
}

export interface TaskCreateInput {
	title: string;
	description?: string | null;
	status?: TaskStatus;
	priority?: TaskPriority;
	due_date?: string | null;
	project_path?: string | null;
	worktree_path?: string | null;
	openspec_change?: { name: string; workspace_path: string } | null;
}

export interface TaskEditInput {
	title?: string;
	description?: string | null;
	priority?: TaskPriority;
	due_date?: string | null;
	project_path?: string | null;
	worktree_path?: string | null;
	openspec_change?: { name: string; workspace_path: string } | null;
	expected_revision: number;
}

export function defaultTaskQuery(): TaskQueryParams {
	return {
		q: '',
		status: '',
		priority: '',
		project: '',
		worktree: '',
		archived: 'exclude',
		sort: 'updated_at',
		order: 'desc',
		limit: 50,
		offset: 0
	};
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function nullableString(value: unknown): value is string | null {
	return value === null || typeof value === 'string';
}

function finiteNumber(value: unknown): value is number {
	return typeof value === 'number' && Number.isFinite(value);
}

function isStatus(value: unknown): value is TaskStatus {
	return typeof value === 'string' && TASK_STATUSES.includes(value as TaskStatus);
}

function isPriority(value: unknown): value is TaskPriority {
	return typeof value === 'string' && TASK_PRIORITIES.includes(value as TaskPriority);
}

function isFreshness(value: unknown): value is SnapshotFreshness {
	return value === 'fresh' || value === 'stale' || value === 'unavailable';
}

function parseResolution(value: unknown): AssociationResolution | null {
	if (value === null || value === undefined) return null;
	if (!isRecord(value)) return null;
	const state = value.state;
	if (
		state !== 'resolved' &&
		state !== 'stale' &&
		state !== 'missing' &&
		state !== 'context_unavailable'
	) {
		return null;
	}
	if (value.snapshot_freshness !== null && !isFreshness(value.snapshot_freshness)) return null;
	return {
		state,
		snapshot_freshness: value.snapshot_freshness
	};
}

export function parseTaskView(value: unknown): TaskView | null {
	if (!isRecord(value)) return null;
	if (typeof value.id !== 'string' || value.id.length === 0) return null;
	if (typeof value.title !== 'string' || typeof value.description !== 'string') return null;
	if (!isStatus(value.status) || !isPriority(value.priority)) return null;
	if (
		!nullableString(value.due_date) ||
		!nullableString(value.project_path) ||
		!nullableString(value.worktree_path) ||
		!nullableString(value.openspec_change_name) ||
		!nullableString(value.openspec_workspace_path)
	) {
		return null;
	}
	if (
		!finiteNumber(value.revision) ||
		!finiteNumber(value.created_at_unix_ms) ||
		!finiteNumber(value.updated_at_unix_ms) ||
		(value.archived_at_unix_ms !== null && !finiteNumber(value.archived_at_unix_ms))
	) {
		return null;
	}
	if (!isRecord(value.associations)) return null;
	const project = parseResolution(value.associations.project);
	const worktree = parseResolution(value.associations.worktree);
	const openspec = parseResolution(value.associations.openspec_change);
	if (
		(value.associations.project !== null && project === null) ||
		(value.associations.worktree !== null && worktree === null) ||
		(value.associations.openspec_change !== null && openspec === null)
	) {
		return null;
	}
	// Only allowlisted fields are projected; ensure no implicit user/owner/role identity enters state.
	return {
		id: value.id,
		title: value.title,
		description: value.description,
		status: value.status,
		priority: value.priority,
		due_date: value.due_date,
		project_path: value.project_path,
		worktree_path: value.worktree_path,
		openspec_change_name: value.openspec_change_name,
		openspec_workspace_path: value.openspec_workspace_path,
		revision: value.revision,
		created_at_unix_ms: value.created_at_unix_ms,
		updated_at_unix_ms: value.updated_at_unix_ms,
		archived_at_unix_ms: value.archived_at_unix_ms,
		associations: { project, worktree, openspec_change: openspec }
	};
}

export function parseTaskListResponse(value: unknown): TaskListResponse | null {
	if (!isRecord(value)) return null;
	if (
		!Array.isArray(value.items) ||
		!finiteNumber(value.total) ||
		!finiteNumber(value.limit) ||
		!finiteNumber(value.offset)
	) {
		return null;
	}
	const items: TaskView[] = [];
	for (const item of value.items) {
		const parsed = parseTaskView(item);
		if (parsed === null) return null;
		items.push(parsed);
	}
	return {
		items,
		total: value.total,
		limit: value.limit,
		offset: value.offset
	};
}

export function parseTaskApiError(status: number, value: unknown): TaskApiError {
	const fallback: TaskApiError = {
		status,
		code: status === 0 ? 'network_error' : `http_${status}`,
		message: status === 0 ? 'Unable to reach the task API.' : `Task API returned HTTP ${status}.`,
		field: null,
		current: null
	};
	if (!isRecord(value) || !isRecord(value.error)) return fallback;
	const code = value.error.code;
	const message = value.error.message;
	if (typeof code !== 'string' || typeof message !== 'string') return fallback;
	const field = typeof value.error.field === 'string' ? value.error.field : null;
	const current = value.current === undefined ? null : parseTaskView(value.current);
	return { status, code, message, field, current };
}

export function buildTaskQueryString(query: TaskQueryParams): string {
	const parts: string[] = [];
	const append = (key: string, value: string) => {
		if (value.trim().length > 0)
			parts.push(`${encodeURIComponent(key)}=${encodeURIComponent(value)}`);
	};
	append('q', query.q);
	append('status', query.status);
	append('priority', query.priority);
	append('project', query.project);
	append('worktree', query.worktree);
	if (query.archived !== 'exclude') append('archived', query.archived);
	if (query.sort !== 'updated_at') append('sort', query.sort);
	if (query.order !== 'desc') append('order', query.order);
	if (query.limit !== 50) append('limit', String(query.limit));
	if (query.offset > 0) append('offset', String(query.offset));
	return parts.join('&');
}

export function taskStatusLabel(status: TaskStatus): string {
	switch (status) {
		case 'backlog':
			return 'Backlog';
		case 'todo':
			return 'Todo';
		case 'in_progress':
			return 'In Progress';
		case 'review':
			return 'Review';
		case 'done':
			return 'Done';
	}
}

export function taskPriorityLabel(priority: TaskPriority): string {
	switch (priority) {
		case 'low':
			return 'Low';
		case 'medium':
			return 'Medium';
		case 'high':
			return 'High';
		case 'urgent':
			return 'Urgent';
	}
}

export function associationStateLabel(state: AssociationResolutionState): string {
	switch (state) {
		case 'resolved':
			return 'Resolved';
		case 'stale':
			return 'Stale';
		case 'missing':
			return 'Missing';
		case 'context_unavailable':
			return 'Context unavailable';
	}
}

export function associationStateMessage(state: AssociationResolutionState): string {
	switch (state) {
		case 'resolved':
			return 'Matches the latest available snapshot.';
		case 'stale':
			return 'Matches a stale snapshot; verify current repository state.';
		case 'missing':
			return 'Not present in the latest available snapshot; stored path is preserved.';
		case 'context_unavailable':
			return 'The relevant snapshot is unavailable; this does not prove the reference is missing.';
	}
}

export function taskFeatureErrorTitle(code: string): string {
	switch (code) {
		case 'tasks_disabled':
			return 'Task management disabled';
		case 'task_origin_configuration_invalid':
			return 'Trusted task origin not configured';
		case 'task_configuration_invalid':
			return 'Task configuration invalid';
		case 'task_storage_schema_incompatible':
			return 'Task storage schema incompatible';
		case 'task_storage_unavailable':
			return 'Task storage unavailable';
		default:
			return 'Task request failed';
	}
}

export function taskFeatureErrorMessage(code: string, apiMessage?: string): string {
	switch (code) {
		case 'tasks_disabled':
			return 'Task management is disabled by default in production. An operator must explicitly enable it with a dedicated owner-only state directory and a single trusted canonical browser origin.';
		case 'task_origin_configuration_invalid':
			return 'Task access fails closed until a single valid canonical trusted origin is configured. Origins are never derived from Host or X-Forwarded-* headers.';
		case 'task_configuration_invalid':
			return 'Task configuration is incomplete or invalid. Verify task enablement, state directory, and trusted origin configuration.';
		case 'task_storage_schema_incompatible':
			return 'The task database schema is newer than this release supports. Data is preserved; use a compatible release or documented backup/restore procedure.';
		case 'task_storage_unavailable':
			return 'Task storage is unavailable or failed owner-only permission validation. No task data is shown or modified.';
		default:
			return apiMessage || 'Unable to complete the task request.';
	}
}

export function isFeatureStateError(code: string): boolean {
	return [
		'tasks_disabled',
		'task_origin_configuration_invalid',
		'task_configuration_invalid',
		'task_storage_schema_incompatible',
		'task_storage_unavailable'
	].includes(code);
}

export function formatTaskTimestamp(unixMs: number): string {
	return new Date(unixMs).toLocaleString();
}

export function taskAssociationLabel(task: Task): string {
	if (task.worktree_path) return task.worktree_path;
	if (task.project_path) return task.project_path;
	return 'Unassociated';
}

export function taskContextWorkspacePath(task: Task): string | null {
	return task.worktree_path ?? task.project_path;
}

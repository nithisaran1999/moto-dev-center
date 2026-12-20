import { SvelteDate } from 'svelte/reactivity';
import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { toast } from './toast.svelte';
import {
	buildTaskQueryString,
	defaultTaskQuery,
	isFeatureStateError,
	parseTaskApiError,
	parseTaskListResponse,
	parseTaskView,
	type TaskApiError,
	type TaskCreateInput,
	type TaskEditInput,
	type TaskQueryParams,
	type TaskStatus,
	type TaskView
} from './tasks';

export * from './tasks';

const REQUEST_TIMEOUT_MS = 5000;

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

async function readJsonSafe(response: Response): Promise<unknown> {
	try {
		return await response.json();
	} catch {
		return null;
	}
}

export class TasksStore {
	items = $state<TaskView[]>([]);
	total = $state(0);
	limit = $state(50);
	offset = $state(0);
	loading = $state(true);
	mutating = $state(false);
	error = $state<string | null>(null);
	mutationError = $state<TaskApiError | null>(null);
	featureError = $state<TaskApiError | null>(null);
	conflict = $state<TaskApiError | null>(null);
	lastUpdatedAt = $state<Date | null>(null);
	currentQuery = $state<TaskQueryParams>(defaultTaskQuery());
	#inFlight = false;

	#recordApiError(apiError: TaskApiError, mutation = false): void {
		if (mutation) {
			if (apiError.code === 'task_revision_conflict' || apiError.code === 'task_state_conflict') {
				this.conflict = apiError;
			} else {
				this.mutationError = apiError;
			}
		} else if (isFeatureStateError(apiError.code)) {
			this.featureError = apiError;
			this.error = null;
		} else {
			this.error = apiError.message;
		}
	}

	clearConflict(): void {
		this.conflict = null;
	}

	clearMutationError(): void {
		this.mutationError = null;
	}

	async refresh(query?: TaskQueryParams): Promise<void> {
		if (this.#inFlight) return;
		const effectiveQuery = query ?? this.currentQuery;
		this.currentQuery = { ...effectiveQuery };
		this.#inFlight = true;
		this.loading = true;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const queryString = buildTaskQueryString(effectiveQuery);
			const response = await fetch(
				`${apiBaseUrl()}/api/tasks${queryString.length > 0 ? `?${queryString}` : ''}`,
				{
					method: 'GET',
					headers: { Accept: 'application/json' },
					cache: 'no-store',
					signal: controller.signal
				}
			);
			const body = await readJsonSafe(response);
			if (!response.ok) {
				this.#recordApiError(parseTaskApiError(response.status, body));
				return;
			}
			const parsed = parseTaskListResponse(body);
			if (parsed === null) {
				this.error = 'Task API returned an invalid task list response.';
				return;
			}
			this.items = parsed.items;
			this.total = parsed.total;
			this.limit = parsed.limit;
			this.offset = parsed.offset;
			this.error = null;
			this.mutationError = null;
			this.featureError = null;
			this.conflict = null;
		} catch (error) {
			const apiError: TaskApiError = {
				status: 0,
				code: 'network_error',
				message:
					error instanceof Error && error.name === 'AbortError'
						? 'Request timed out while loading tasks.'
						: error instanceof Error
							? `Unable to load tasks: ${error.message}.`
							: 'Unable to load tasks from the API.',
				field: null,
				current: null
			};
			this.#recordApiError(apiError);
		} finally {
			clearTimeout(timeout);
			this.lastUpdatedAt = new SvelteDate();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	async #mutate(
		path: string,
		method: 'POST' | 'PATCH',
		payload: unknown
	): Promise<TaskView | null> {
		if (this.mutating) return null;
		this.mutating = true;
		this.mutationError = null;
		this.conflict = null;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(`${apiBaseUrl()}${path}`, {
				method,
				headers: {
					Accept: 'application/json',
					'Content-Type': 'application/json'
				},
				body: JSON.stringify(payload),
				cache: 'no-store',
				signal: controller.signal
			});
			const body = await readJsonSafe(response);
			if (!response.ok) {
				const apiError = parseTaskApiError(response.status, body);
				this.#recordApiError(apiError, true);
				if (apiError.code === 'task_revision_conflict' || apiError.code === 'task_state_conflict') {
					toast.warning(
						'Task changed elsewhere',
						'Your change was not applied. Review the latest task state and retry.'
					);
				} else {
					toast.error('Task change failed', apiError.message);
				}
				return null;
			}
			const parsed = parseTaskView(body);
			if (parsed === null) {
				this.mutationError = {
					status: response.status,
					code: 'invalid_response',
					message: 'Task API returned an invalid task response.',
					field: null,
					current: null
				};
				toast.error('Task change failed', this.mutationError.message);
				return null;
			}
			this.conflict = null;
			this.mutationError = null;
			this.featureError = null;
			await this.refresh(this.currentQuery);
			return parsed;
		} catch (error) {
			this.mutationError = {
				status: 0,
				code: 'network_error',
				message:
					error instanceof Error && error.name === 'AbortError'
						? 'Task request timed out.'
						: error instanceof Error
							? `Unable to update task: ${error.message}.`
							: 'Unable to update task.',
				field: null,
				current: null
			};
			toast.error('Task change failed', this.mutationError.message);
			return null;
		} finally {
			clearTimeout(timeout);
			this.mutating = false;
		}
	}

	async createTask(input: TaskCreateInput): Promise<TaskView | null> {
		const task = await this.#mutate('/api/tasks', 'POST', input);
		if (task) {
			toast.success('Task created', 'The task was saved to the task database.');
		}
		return task;
	}

	async editTask(id: string, input: TaskEditInput): Promise<TaskView | null> {
		const task = await this.#mutate(`/api/tasks/${encodeURIComponent(id)}`, 'PATCH', input);
		if (task) {
			toast.success('Task updated', 'Changes were saved with a new task revision.');
		}
		return task;
	}

	async transitionTask(
		id: string,
		status: TaskStatus,
		expectedRevision: number
	): Promise<TaskView | null> {
		const task = await this.#mutate(`/api/tasks/${encodeURIComponent(id)}/transition`, 'POST', {
			status,
			expected_revision: expectedRevision
		});
		if (task) {
			toast.success('Task status updated', 'The status change was saved.');
		}
		return task;
	}

	async archiveTask(id: string, expectedRevision: number): Promise<TaskView | null> {
		const task = await this.#mutate(`/api/tasks/${encodeURIComponent(id)}/archive`, 'POST', {
			expected_revision: expectedRevision
		});
		if (task) {
			toast.success(
				'Task archived',
				'The task is hidden from active views and remains restorable.'
			);
		}
		return task;
	}

	async restoreTask(id: string, expectedRevision: number): Promise<TaskView | null> {
		const task = await this.#mutate(`/api/tasks/${encodeURIComponent(id)}/restore`, 'POST', {
			expected_revision: expectedRevision
		});
		if (task) {
			toast.success('Task restored', 'The task returned to its prior status.');
		}
		return task;
	}
}

export const tasks = new TasksStore();

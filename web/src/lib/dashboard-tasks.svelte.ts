import { SvelteDate } from 'svelte/reactivity';
import { PUBLIC_API_BASE_URL } from '$app/env/public';
import {
	buildTaskQueryString,
	isFeatureStateError,
	parseTaskApiError,
	parseTaskListResponse,
	type TaskApiError,
	type TaskListResponse,
	type TaskQueryParams
} from './tasks';
import { dashboardTaskQuery } from './dashboard-focus';

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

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

export class DashboardTasksStore {
	status = $state<TaskListResponse | null>(null);
	error = $state<string | null>(null);
	featureError = $state<TaskApiError | null>(null);
	loading = $state(true);
	lastUpdatedAt = $state<Date | null>(null);
	#timer: ReturnType<typeof setInterval> | undefined;
	#inFlight = false;

	readonly query: TaskQueryParams = dashboardTaskQuery();

	async refresh(): Promise<void> {
		if (this.#inFlight) return;
		this.#inFlight = true;
		this.loading = true;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const queryString = buildTaskQueryString(this.query);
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
				const apiError = parseTaskApiError(response.status, body);
				if (isFeatureStateError(apiError.code)) {
					this.featureError = apiError;
					this.error = null;
				} else {
					this.error = apiError.message;
				}
				return;
			}
			const parsed = parseTaskListResponse(body);
			if (parsed === null) {
				this.error = 'Task API returned an invalid task list response.';
				return;
			}
			this.status = parsed;
			this.error = null;
			this.featureError = null;
		} catch (error) {
			this.error =
				error instanceof Error && error.name === 'AbortError'
					? 'Request timed out while loading tasks.'
					: error instanceof Error
						? `Unable to load tasks: ${error.message}.`
						: 'Unable to load tasks from the API.';
		} finally {
			clearTimeout(timeout);
			this.lastUpdatedAt = new SvelteDate();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	start(): void {
		if (this.#timer !== undefined) return;
		void this.refresh();
		this.#timer = setInterval(() => void this.refresh(), POLL_INTERVAL_MS);
	}

	stop(): void {
		if (this.#timer !== undefined) {
			clearInterval(this.#timer);
			this.#timer = undefined;
		}
	}
}

export const dashboardTasks = new DashboardTasksStore();

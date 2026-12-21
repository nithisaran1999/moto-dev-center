import { SvelteDate } from 'svelte/reactivity';
import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { parseWorkspaceLifecycleResponse, type WorkspaceLifecycleResponse } from './lifecycle';

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

class LifecycleStore {
	status = $state<WorkspaceLifecycleResponse | null>(null);
	error = $state<string | null>(null);
	loading = $state(true);
	lastUpdatedAt = $state<Date | null>(null);
	#timer: ReturnType<typeof setInterval> | undefined;
	#controller: AbortController | undefined;
	#inFlight = false;
	#stopping = false;

	async refresh(): Promise<void> {
		if (this.#inFlight) return;
		this.#stopping = false;
		this.#inFlight = true;
		this.loading = true;
		const controller = new AbortController();
		this.#controller = controller;
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(`${apiBaseUrl()}/api/workspace-lifecycle`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});
			if (!response.ok) throw new Error(`API returned HTTP ${response.status}`);
			const body: unknown = await response.json();
			const parsed = parseWorkspaceLifecycleResponse(body);
			if (!parsed) throw new Error('Invalid workspace lifecycle response');
			this.status = parsed;
			this.error = null;
		} catch (error) {
			if (!(this.#stopping && error instanceof Error && error.name === 'AbortError')) {
				this.error =
					error instanceof Error && error.name === 'AbortError'
						? 'Request timed out while loading workspace lifecycle.'
						: error instanceof Error
							? `Unable to load workspace lifecycle: ${error.message}.`
							: 'Unable to load workspace lifecycle from the API.';
			}
		} finally {
			clearTimeout(timeout);
			if (this.#controller === controller) this.#controller = undefined;
			this.lastUpdatedAt = new SvelteDate();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	start(): void {
		if (this.#timer !== undefined) return;
		this.#stopping = false;
		void this.refresh();
		this.#timer = setInterval(() => void this.refresh(), POLL_INTERVAL_MS);
	}

	stop(): void {
		this.#stopping = true;
		if (this.#timer !== undefined) {
			clearInterval(this.#timer);
			this.#timer = undefined;
		}
		this.#controller?.abort();
	}
}

export const lifecycle = new LifecycleStore();
export { LifecycleStore };

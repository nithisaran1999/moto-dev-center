import { PUBLIC_API_BASE_URL } from '$app/env/public';
import { parseContainersStatusResponse, type ContainersStatusResponse } from '#lib/infrastructure';

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

class ContainersStore {
	status = $state<ContainersStatusResponse | null>(null);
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
			const response = await fetch(`${apiBaseUrl()}/api/containers`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});
			if (!response.ok) {
				throw new Error(`API returned HTTP ${response.status}`);
			}
			this.status = parseContainersStatusResponse(await response.json());
			this.error = null;
		} catch (error) {
			this.error =
				error instanceof Error && error.name === 'AbortError'
					? 'Request timed out while loading containers.'
					: error instanceof Error
						? `Unable to load containers: ${error.message}.`
						: 'Unable to load containers from the API.';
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
		this.#timer = setInterval(() => void this.refresh(), POLL_INTERVAL_MS);
	}

	stop(): void {
		if (this.#timer !== undefined) {
			clearInterval(this.#timer);
			this.#timer = undefined;
		}
	}
}

export const containers = new ContainersStore();

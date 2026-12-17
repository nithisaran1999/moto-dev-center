import { PUBLIC_API_BASE_URL } from '$app/env/public';

export type HealthState = 'checking' | 'connected' | 'unavailable';

const REQUEST_TIMEOUT_MS = 3000;
const POLL_INTERVAL_MS = 15000;

function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

class HealthStore {
	state = $state<HealthState>('checking');
	lastCheckedAt = $state<Date | null>(null);
	#timer: ReturnType<typeof setInterval> | undefined;
	#inFlight = false;

	async check(): Promise<void> {
		if (this.#inFlight) {
			return;
		}
		this.#inFlight = true;
		if (this.lastCheckedAt === null) {
			this.state = 'checking';
		}

		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);

		try {
			const response = await fetch(`${apiBaseUrl()}/api/health`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				cache: 'no-store',
				signal: controller.signal
			});

			if (!response.ok) {
				this.state = 'unavailable';
				return;
			}

			const body: unknown = await response.json();
			const status =
				typeof body === 'object' && body !== null && 'status' in body
					? (body as { status?: unknown }).status
					: undefined;

			this.state = status === 'ok' ? 'connected' : 'unavailable';
		} catch {
			this.state = 'unavailable';
		} finally {
			clearTimeout(timeout);
			this.lastCheckedAt = new Date();
			this.#inFlight = false;
		}
	}

	start(): void {
		if (this.#timer !== undefined) {
			return;
		}
		void this.check();
		this.#timer = setInterval(() => {
			void this.check();
		}, POLL_INTERVAL_MS);
	}

	stop(): void {
		if (this.#timer !== undefined) {
			clearInterval(this.#timer);
			this.#timer = undefined;
		}
	}
}

export const health = new HealthStore();

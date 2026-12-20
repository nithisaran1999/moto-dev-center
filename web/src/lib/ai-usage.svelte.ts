import { SvelteDate } from 'svelte/reactivity';
import { PUBLIC_API_BASE_URL } from '$app/env/public';
import {
	buildAiUsageQueryString,
	parseAiUsageResponse,
	type AiUsageQueryParams,
	type AiUsageStatusResponse
} from './ai-usage';

export * from './ai-usage';

const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 15000;
function apiBaseUrl(): string {
	return PUBLIC_API_BASE_URL.replace(/\/+$/, '');
}

export class AiUsageStore {
	status = $state<AiUsageStatusResponse | null>(null);
	error = $state<string | null>(null);
	loading = $state(true);
	lastUpdatedAt = $state<Date | null>(null);
	query = $state<AiUsageQueryParams>({
		period: 'daily',
		from: '',
		to: '',
		provider: '',
		model: '',
		project: '',
		worktree: '',
		session: ''
	});
	#timer: ReturnType<typeof setInterval> | undefined;
	#inFlight = false;

	async refresh(): Promise<void> {
		if (this.#inFlight) return;
		this.#inFlight = true;
		this.loading = true;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const queryString = buildAiUsageQueryString(this.query);
			const response = await fetch(
				`${apiBaseUrl()}/api/ai-usage${queryString.length > 0 ? `?${queryString}` : ''}`,
				{
					method: 'GET',
					headers: { Accept: 'application/json' },
					cache: 'no-store',
					signal: controller.signal
				}
			);
			if (!response.ok) throw new Error(`API returned HTTP ${response.status}`);
			const parsed = parseAiUsageResponse(await response.json());
			if (!parsed) throw new Error('Invalid AI usage response');
			this.status = parsed;
			this.error = null;
		} catch (error) {
			this.error =
				error instanceof Error && error.name === 'AbortError'
					? 'Request timed out while loading AI usage.'
					: error instanceof Error
						? `Unable to load AI usage: ${error.message}.`
						: 'Unable to load AI usage from the API.';
		} finally {
			clearTimeout(timeout);
			this.lastUpdatedAt = new SvelteDate();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	updateQuery(patch: Partial<AiUsageQueryParams>): void {
		this.query = { ...this.query, ...patch };
		void this.refresh();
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
export const aiUsage = new AiUsageStore();

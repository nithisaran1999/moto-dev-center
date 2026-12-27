import { SvelteDate } from 'svelte/reactivity';
import { PUBLIC_API_BASE_URL } from '$app/env/public';
import {
	buildJobQueryString,
	defaultJobQuery,
	jobFeatureErrorMessage,
	newIdempotencyKey,
	parseHandoffBundle,
	parseJobApiError,
	parseJobListResponse,
	parseJobView,
	parseSessionStatus,
	type HandoffBundle,
	type HandoffOutcomeCode,
	type JobApiError,
	type JobCreateInput,
	type JobListResponse,
	type JobQueryParams,
	type JobView
} from './jobs';

export * from './jobs';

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

function featureErrorCode(status: number, body: unknown): string | null {
	if (status !== 503) return null;
	const parsed = parseJobApiError(status, body);
	return parsed.code;
}

export class JobsStore {
	authenticated = $state(false);
	expiresAtUnixMs = $state<number | null>(null);
	csrfToken = $state<string | null>(null);
	items = $state<JobView[]>([]);
	total = $state(0);
	limit = $state(50);
	offset = $state(0);
	loading = $state(true);
	mutating = $state(false);
	error = $state<string | null>(null);
	featureError = $state<string | null>(null);
	mutationError = $state<JobApiError | null>(null);
	conflict = $state<JobApiError | null>(null);
	lastUpdatedAt = $state<Date | null>(null);
	handoffBundle = $state<HandoffBundle | null>(null);
	#inFlight = false;

	#clearSession(): void {
		this.authenticated = false;
		this.expiresAtUnixMs = null;
		this.csrfToken = null;
		this.handoffBundle = null;
	}

	#recordError(apiError: JobApiError, mutation = false, rawBody?: unknown): void {
		const featureCode = featureErrorCode(apiError.status, rawBody);
		if (featureCode) {
			this.featureError = jobFeatureErrorMessage(featureCode);
			this.error = null;
			this.#clearSession();
			return;
		}
		if (apiError.status === 401 && apiError.code !== 'job_auth_invalid') {
			this.#clearSession();
			this.error = 'Operator session expired or was revoked. Sign in again.';
			return;
		}
		if (mutation) {
			if (
				apiError.code === 'job_revision_conflict' ||
				apiError.code === 'job_state_conflict' ||
				apiError.code === 'job_stale' ||
				apiError.code === 'approval_stale' ||
				apiError.code === 'job_expired' ||
				apiError.code === 'approval_expired' ||
				apiError.code === 'job_idempotency_conflict' ||
				apiError.code === 'job_replay_rejected' ||
				apiError.code === 'job_replay_unauthorized'
			) {
				this.conflict = apiError;
			} else {
				this.mutationError = apiError;
			}
		} else {
			this.error = apiError.message;
		}
	}

	#featureErrorFromResponse(status: number, body: unknown): string | null {
		const code = featureErrorCode(status, body);
		return code ? jobFeatureErrorMessage(code) : null;
	}

	async refreshSession(): Promise<boolean> {
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(`${apiBaseUrl()}/api/auth/session`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				credentials: 'same-origin',
				cache: 'no-store',
				signal: controller.signal
			});
			const body = await readJsonSafe(response);
			const feature = this.#featureErrorFromResponse(response.status, body);
			if (feature) {
				this.featureError = feature;
				this.error = null;
				this.#clearSession();
				return false;
			}
			if (!response.ok) {
				this.#recordError(parseJobApiError(response.status, body), false, body);
				return false;
			}
			const status = parseSessionStatus(body);
			if (!status) {
				this.error = 'Session endpoint returned an invalid response.';
				this.#clearSession();
				return false;
			}
			this.featureError = null;
			this.authenticated = status.authenticated;
			this.expiresAtUnixMs = status.expires_at_unix_ms;
			this.csrfToken = status.csrf_token;
			if (!status.authenticated) {
				this.items = [];
				this.total = 0;
				this.handoffBundle = null;
			}
			return status.authenticated;
		} catch {
			this.error = 'Unable to check operator session.';
			this.#clearSession();
			return false;
		} finally {
			clearTimeout(timeout);
		}
	}

	async login(credential: string): Promise<boolean> {
		if (this.mutating) return false;
		this.mutating = true;
		this.mutationError = null;
		this.conflict = null;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(`${apiBaseUrl()}/api/auth/session/login`, {
				method: 'POST',
				headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
				credentials: 'same-origin',
				cache: 'no-store',
				signal: controller.signal,
				body: JSON.stringify({ credential })
			});
			const body = await readJsonSafe(response);
			// Do not log or persist the submitted credential or session cookie.
			const feature = this.#featureErrorFromResponse(response.status, body);
			if (feature) {
				this.featureError = feature;
				this.#clearSession();
				return false;
			}
			if (!response.ok) {
				this.#recordError(parseJobApiError(response.status, body), true, body);
				return false;
			}
			const status = parseSessionStatus(body);
			if (!status || !status.authenticated || !status.csrf_token) {
				this.error = 'Login returned an invalid session response.';
				return false;
			}
			this.featureError = null;
			this.error = null;
			this.authenticated = true;
			this.expiresAtUnixMs = status.expires_at_unix_ms;
			this.csrfToken = status.csrf_token;
			return true;
		} catch {
			this.error = 'Unable to reach the authentication endpoint.';
			return false;
		} finally {
			clearTimeout(timeout);
			this.mutating = false;
		}
	}

	async logout(): Promise<boolean> {
		if (this.mutating || !this.csrfToken) return false;
		const ok = await this.#mutate('/api/auth/session/logout', 'POST', {}, newIdempotencyKey());
		if (ok !== null) {
			this.#clearSession();
			this.items = [];
			this.total = 0;
			return true;
		}
		return false;
	}

	async refresh(query: JobQueryParams = defaultJobQuery()): Promise<JobListResponse | null> {
		if (this.#inFlight) return null;
		this.#inFlight = true;
		this.loading = true;
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(
				`${apiBaseUrl()}/api/jobs${buildJobQueryString(query).length > 0 ? `?${buildJobQueryString(query)}` : ''}`,
				{
					method: 'GET',
					headers: { Accept: 'application/json' },
					credentials: 'same-origin',
					cache: 'no-store',
					signal: controller.signal
				}
			);
			const body = await readJsonSafe(response);
			const feature = this.#featureErrorFromResponse(response.status, body);
			if (feature) {
				this.featureError = feature;
				this.error = null;
				this.#clearSession();
				return null;
			}
			if (!response.ok) {
				this.#recordError(parseJobApiError(response.status, body), false, body);
				return null;
			}
			const parsed = parseJobListResponse(body);
			if (!parsed) {
				this.error = 'Job API returned an invalid job list response.';
				return null;
			}
			this.items = parsed.items;
			this.total = parsed.total;
			this.limit = parsed.limit;
			this.offset = parsed.offset;
			this.error = null;
			this.featureError = null;
			this.conflict = null;
			this.mutationError = null;
			return parsed;
		} catch {
			this.error = 'Unable to load jobs from the API.';
			return null;
		} finally {
			clearTimeout(timeout);
			this.lastUpdatedAt = new SvelteDate();
			this.loading = false;
			this.#inFlight = false;
		}
	}

	async getJob(id: string): Promise<JobView | null> {
		const body = await this.#get(`/api/jobs/${encodeURIComponent(id)}`);
		if (body === null) return null;
		const parsed = parseJobView(body);
		if (!parsed) {
			this.error = 'Job API returned an invalid job response.';
			return null;
		}
		return parsed;
	}

	async getHandoff(id: string): Promise<HandoffBundle | null> {
		const body = await this.#get(`/api/jobs/${encodeURIComponent(id)}/handoff`);
		if (body === null) {
			this.handoffBundle = null;
			return null;
		}
		const parsed = parseHandoffBundle(body);
		if (!parsed) {
			this.error = 'Handoff bundle response was invalid.';
			this.handoffBundle = null;
			return null;
		}
		this.handoffBundle = parsed;
		return parsed;
	}

	async #get(path: string): Promise<unknown> {
		const controller = new AbortController();
		const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
		try {
			const response = await fetch(`${apiBaseUrl()}${path}`, {
				method: 'GET',
				headers: { Accept: 'application/json' },
				credentials: 'same-origin',
				cache: 'no-store',
				signal: controller.signal
			});
			const body = await readJsonSafe(response);
			const feature = this.#featureErrorFromResponse(response.status, body);
			if (feature) {
				this.featureError = feature;
				this.#clearSession();
				return null;
			}
			if (!response.ok) {
				this.#recordError(parseJobApiError(response.status, body), false, body);
				return null;
			}
			return body;
		} catch {
			this.error = 'Unable to reach the job API.';
			return null;
		} finally {
			clearTimeout(timeout);
		}
	}

	async #mutate(
		path: string,
		method: 'POST',
		payload: unknown,
		idempotencyKey: string
	): Promise<unknown> {
		if (this.mutating || !this.csrfToken) {
			if (!this.csrfToken) {
				this.error = 'No active operator session. Sign in again.';
			}
			return null;
		}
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
					'Content-Type': 'application/json',
					'X-Moto-CSRF-Token': this.csrfToken,
					'Idempotency-Key': idempotencyKey
				},
				credentials: 'same-origin',
				cache: 'no-store',
				signal: controller.signal,
				body: JSON.stringify(payload)
			});
			const body = await readJsonSafe(response);
			const feature = this.#featureErrorFromResponse(response.status, body);
			if (feature) {
				this.featureError = feature;
				this.#clearSession();
				return null;
			}
			if (!response.ok) {
				this.#recordError(parseJobApiError(response.status, body), true, body);
				return null;
			}
			this.error = null;
			return body;
		} catch {
			this.error = 'Unable to reach the job API.';
			return null;
		} finally {
			clearTimeout(timeout);
			this.mutating = false;
		}
	}

	async createJob(input: JobCreateInput): Promise<JobView | null> {
		const body = await this.#mutate('/api/jobs', 'POST', input, newIdempotencyKey());
		if (body === null) return null;
		const parsed = isJobEnvelope(body) ? parseJobView(body.job) : null;
		if (parsed) return parsed;
		this.error = 'Job API returned an invalid created job.';
		return null;
	}

	async transitionJob(
		id: string,
		action: 'review' | 'reject' | 'cancel',
		expectedRevision: number
	): Promise<JobView | null> {
		const body = await this.#mutate(
			`/api/jobs/${encodeURIComponent(id)}/${action}`,
			'POST',
			{ expected_revision: expectedRevision },
			newIdempotencyKey()
		);
		if (body === null) return null;
		const parsed = isJobEnvelope(body) ? parseJobView(body.job) : null;
		if (parsed) return parsed;
		this.error = 'Job API returned an invalid transition response.';
		return null;
	}

	async stepUp(
		id: string,
		expectedRevision: number,
		expectedDigest: string,
		credential: string
	): Promise<{ step_up_nonce: string; expires_at_unix_ms: number; request_digest: string } | null> {
		const body = await this.#mutate(
			`/api/jobs/${encodeURIComponent(id)}/step-up`,
			'POST',
			{ expected_revision: expectedRevision, expected_digest: expectedDigest, credential },
			newIdempotencyKey()
		);
		if (body === null || typeof body !== 'object') return null;
		const record = body as Record<string, unknown>;
		if (
			typeof record.step_up_nonce !== 'string' ||
			typeof record.request_digest !== 'string' ||
			typeof record.expires_at_unix_ms !== 'number'
		) {
			this.error = 'Step-up response was invalid.';
			return null;
		}
		return {
			step_up_nonce: record.step_up_nonce,
			expires_at_unix_ms: record.expires_at_unix_ms,
			request_digest: record.request_digest
		};
	}

	async approveJob(
		id: string,
		expectedRevision: number,
		expectedDigest: string,
		stepUpNonce: string
	): Promise<{ job: JobView; approvalToken: string } | null> {
		const body = await this.#mutate(
			`/api/jobs/${encodeURIComponent(id)}/approve`,
			'POST',
			{
				expected_revision: expectedRevision,
				expected_digest: expectedDigest,
				step_up_nonce: stepUpNonce
			},
			newIdempotencyKey()
		);
		if (body === null || !isJobEnvelope(body)) return null;
		const parsed = parseJobView(body.job);
		const token = typeof body.approval_token === 'string' ? body.approval_token : null;
		if (parsed && token) return { job: parsed, approvalToken: token };
		this.error = 'Approval response was invalid.';
		return null;
	}

	async recordHandoffOutcome(
		id: string,
		expectedRevision: number,
		approvalToken: string,
		outcomeCode: HandoffOutcomeCode,
		nativeFingerprint?: string,
		recoveryGuidance?: string
	): Promise<JobView | null> {
		const body = await this.#mutate(
			`/api/jobs/${encodeURIComponent(id)}/handoff-outcome`,
			'POST',
			{
				expected_revision: expectedRevision,
				approval_token: approvalToken,
				outcome_code: outcomeCode,
				...(nativeFingerprint ? { native_fingerprint: nativeFingerprint } : {}),
				...(recoveryGuidance ? { recovery_guidance: recoveryGuidance } : {})
			},
			newIdempotencyKey()
		);
		if (body === null) return null;
		const parsed = isJobEnvelope(body) ? parseJobView(body.job) : null;
		if (parsed) {
			this.handoffBundle = null;
			return parsed;
		}
		this.error = 'Handoff outcome response was invalid.';
		return null;
	}
}

function isJobEnvelope(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && 'job' in value;
}

export const jobs = new JobsStore();

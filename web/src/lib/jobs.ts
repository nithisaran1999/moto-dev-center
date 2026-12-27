export type JobType = 'fix_bug' | 'refactor';
export type JobStatus =
	'draft' | 'reviewed' | 'approved' | 'handed_off' | 'rejected' | 'cancelled' | 'expired';
export type HandoffOutcomeCode = 'succeeded' | 'rejected' | 'failed' | 'partial_failure';

export const JOB_TYPES: readonly JobType[] = ['fix_bug', 'refactor'];
export const JOB_STATUSES: readonly JobStatus[] = [
	'draft',
	'reviewed',
	'approved',
	'handed_off',
	'rejected',
	'cancelled',
	'expired'
];
export const HANDOFF_OUTCOME_CODES: readonly HandoffOutcomeCode[] = [
	'succeeded',
	'rejected',
	'failed',
	'partial_failure'
];

export const JOB_SUMMARY_MAX_CHARS = 500;
export const JOB_DETAIL_MAX_CHARS = 2000;
export const JOB_OPTIONAL_MAX_CHARS = 1000;
export const JOB_CHECK_MAX_CHARS = 256;
export const JOB_DEFAULT_LIMIT = 50;
export const JOB_MAX_LIMIT = 200;

export interface FixBugInstructions {
	summary: string;
	observed_behavior: string;
	expected_behavior: string;
	failing_check?: string | null;
}

export interface RefactorInstructions {
	summary: string;
	scope: string;
	invariant_to_preserve: string;
	rationale?: string | null;
}

export interface JobView {
	id: string;
	revision: number;
	status: JobStatus;
	job_type: JobType;
	project_path: string;
	worktree_path: string | null;
	base_branch: string;
	base_commit: string;
	instructions: Record<string, unknown>;
	request_digest: string;
	preview_arguments: Record<string, unknown>;
	created_at_unix_ms: number;
	updated_at_unix_ms: number;
	expires_at_unix_ms: number;
	approved_at_unix_ms: number | null;
	approval_expires_at_unix_ms: number | null;
}

export interface JobListResponse {
	items: JobView[];
	total: number;
	limit: number;
	offset: number;
}

export interface HandoffBundle {
	job_id: string;
	revision: number;
	job_type: JobType;
	status: JobStatus;
	project_path: string;
	worktree_path: string | null;
	base_branch: string;
	base_commit: string;
	request_digest: string;
	approval_id: string;
	approval_expires_at_unix_ms: number;
	advisory_preview_arguments: Record<string, unknown>;
	native_cli_fingerprint: string | null;
	native_fingerprint_required: boolean;
	operator_binary: string;
	preview_command: string;
	confirm_command: string;
	operator_requirements: string[];
	credential_isolation_notice: string;
	execution_performed_by_api: boolean;
	handoff_is_operator_reported: boolean;
}

export interface JobSessionStatus {
	authenticated: boolean;
	expires_at_unix_ms: number | null;
	csrf_token: string | null;
}

export interface JobApiError {
	status: number;
	code: string;
	message: string;
	field: string | null;
}

export interface JobQueryParams {
	limit: number;
	offset: number;
}

export interface JobCreateInput {
	expected_revision: number;
	job_type: JobType;
	project_path: string;
	worktree_path?: string | null;
	instructions: FixBugInstructions | RefactorInstructions;
}

export function defaultJobQuery(): JobQueryParams {
	return { limit: JOB_DEFAULT_LIMIT, offset: 0 };
}

export function jobStatusLabel(status: JobStatus): string {
	const labels: Record<JobStatus, string> = {
		draft: 'Draft',
		reviewed: 'Reviewed',
		approved: 'Approved',
		handed_off: 'Handed off (operator-reported)',
		rejected: 'Rejected',
		cancelled: 'Cancelled',
		expired: 'Expired'
	};
	return labels[status] ?? 'Unknown';
}

export function jobTypeLabel(type: JobType): string {
	return type === 'fix_bug' ? 'Fix bug' : 'Refactor';
}

export function handoffOutcomeLabel(code: HandoffOutcomeCode): string {
	const labels: Record<HandoffOutcomeCode, string> = {
		succeeded: 'Succeeded (operator-reported)',
		rejected: 'Rejected (operator-reported)',
		failed: 'Failed (operator-reported)',
		partial_failure: 'Partial failure (operator-reported)'
	};
	return labels[code] ?? 'Unknown';
}

export function jobFeatureErrorMessage(code: string): string {
	switch (code) {
		case 'jobs_disabled':
			return 'Authenticated job intake is disabled by default. An operator must explicitly activate it.';
		case 'job_configuration_invalid':
		case 'job_origin_configuration_invalid':
		case 'job_passphrase_configuration_invalid':
		case 'job_argon2_configuration_invalid':
			return 'Job configuration is invalid or incomplete; no job data is available.';
		case 'job_storage_unavailable':
		case 'job_storage_schema_incompatible':
			return 'Job storage is unavailable or schema-incompatible; no job data is served.';
		default:
			return 'Job service is temporarily unavailable.';
	}
}

export function newIdempotencyKey(): string {
	if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
		return `job-${crypto.randomUUID()}`;
	}
	const bytes = new Uint8Array(16);
	if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
		crypto.getRandomValues(bytes);
	} else {
		for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(Math.random() * 256);
	}
	return `job-${Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')}`;
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function finiteNumber(value: unknown): value is number {
	return typeof value === 'number' && Number.isFinite(value);
}

export function parseJobView(value: unknown): JobView | null {
	if (!isRecord(value)) return null;
	if (typeof value.id !== 'string' || value.id.length === 0) return null;
	if (!finiteNumber(value.revision) || !finiteNumber(value.created_at_unix_ms)) return null;
	if (!finiteNumber(value.updated_at_unix_ms) || !finiteNumber(value.expires_at_unix_ms))
		return null;
	if (!JOB_STATUSES.includes(String(value.status) as JobStatus)) return null;
	if (!JOB_TYPES.includes(String(value.job_type) as JobType)) return null;
	if (
		typeof value.project_path !== 'string' ||
		typeof value.base_branch !== 'string' ||
		typeof value.base_commit !== 'string' ||
		typeof value.request_digest !== 'string'
	) {
		return null;
	}
	if (value.worktree_path !== null && typeof value.worktree_path !== 'string') return null;
	if (!isRecord(value.instructions) || !isRecord(value.preview_arguments)) return null;
	return {
		id: value.id,
		revision: value.revision,
		status: value.status as JobStatus,
		job_type: value.job_type as JobType,
		project_path: value.project_path,
		worktree_path: value.worktree_path,
		base_branch: value.base_branch,
		base_commit: value.base_commit,
		instructions: value.instructions,
		request_digest: value.request_digest,
		preview_arguments: value.preview_arguments,
		created_at_unix_ms: value.created_at_unix_ms,
		updated_at_unix_ms: value.updated_at_unix_ms,
		expires_at_unix_ms: value.expires_at_unix_ms,
		approved_at_unix_ms: finiteNumber(value.approved_at_unix_ms) ? value.approved_at_unix_ms : null,
		approval_expires_at_unix_ms: finiteNumber(value.approval_expires_at_unix_ms)
			? value.approval_expires_at_unix_ms
			: null
	};
}

export function parseJobListResponse(value: unknown): JobListResponse | null {
	if (!isRecord(value) || !Array.isArray(value.items)) return null;
	if (!finiteNumber(value.total) || !finiteNumber(value.limit) || !finiteNumber(value.offset)) {
		return null;
	}
	const items = value.items.map(parseJobView);
	if (items.some((item) => item === null)) return null;
	return {
		items: items as JobView[],
		total: value.total,
		limit: value.limit,
		offset: value.offset
	};
}

export function parseHandoffBundle(value: unknown): HandoffBundle | null {
	if (!isRecord(value)) return null;
	if (typeof value.job_id !== 'string' || !finiteNumber(value.revision)) return null;
	if (typeof value.request_digest !== 'string' || typeof value.approval_id !== 'string')
		return null;
	if (!finiteNumber(value.approval_expires_at_unix_ms)) return null;
	if (typeof value.operator_binary !== 'string' || typeof value.preview_command !== 'string') {
		return null;
	}
	if (
		typeof value.confirm_command !== 'string' ||
		typeof value.credential_isolation_notice !== 'string'
	) {
		return null;
	}
	if (!Array.isArray(value.operator_requirements) || !isRecord(value.advisory_preview_arguments)) {
		return null;
	}
	return {
		job_id: value.job_id,
		revision: value.revision,
		job_type: value.job_type as JobType,
		status: value.status as JobStatus,
		project_path: typeof value.project_path === 'string' ? value.project_path : '',
		worktree_path: typeof value.worktree_path === 'string' ? value.worktree_path : null,
		base_branch: typeof value.base_branch === 'string' ? value.base_branch : '',
		base_commit: typeof value.base_commit === 'string' ? value.base_commit : '',
		request_digest: value.request_digest,
		approval_id: value.approval_id,
		approval_expires_at_unix_ms: value.approval_expires_at_unix_ms,
		advisory_preview_arguments: value.advisory_preview_arguments,
		native_cli_fingerprint:
			typeof value.native_cli_fingerprint === 'string' ? value.native_cli_fingerprint : null,
		native_fingerprint_required: value.native_fingerprint_required === true,
		operator_binary: value.operator_binary,
		preview_command: value.preview_command,
		confirm_command: value.confirm_command,
		operator_requirements: value.operator_requirements.map(String),
		credential_isolation_notice: value.credential_isolation_notice,
		execution_performed_by_api: value.execution_performed_by_api === true,
		handoff_is_operator_reported: value.handoff_is_operator_reported === true
	};
}

export function parseSessionStatus(value: unknown): JobSessionStatus | null {
	if (!isRecord(value) || typeof value.authenticated !== 'boolean') return null;
	return {
		authenticated: value.authenticated,
		expires_at_unix_ms: finiteNumber(value.expires_at_unix_ms) ? value.expires_at_unix_ms : null,
		csrf_token: typeof value.csrf_token === 'string' ? value.csrf_token : null
	};
}

export function parseJobApiError(status: number, value: unknown): JobApiError {
	if (isRecord(value) && isRecord(value.error)) {
		return {
			status,
			code: typeof value.error.code === 'string' ? value.error.code : 'job_unknown_error',
			message:
				typeof value.error.message === 'string' ? value.error.message : 'Job request failed.',
			field: typeof value.error.field === 'string' ? value.error.field : null
		};
	}
	return { status, code: 'job_unknown_error', message: 'Job request failed.', field: null };
}

export function buildJobQueryString(query: JobQueryParams): string {
	const params = new URLSearchParams();
	params.set('limit', String(query.limit));
	params.set('offset', String(query.offset));
	return params.toString();
}

export function instructionFieldText(instructions: Record<string, unknown>, field: string): string {
	const value = instructions[field];
	return typeof value === 'string' ? value : '';
}

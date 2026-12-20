import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export type AgentState =
	| 'working'
	| 'idle'
	| 'waiting'
	| 'completed'
	| 'error'
	| 'unknown';

export interface AgentStatusRecord {
	schema_version: 1;
	agent_type: 'pi';
	session_id: string;
	workspace_path: string;
	state: AgentState;
	status_updated_at_unix_ms: number;
	heartbeat_unix_ms: number;
}

export interface BridgeDirectoryOptions {
	repoRoot: string;
	sharedDir?: string;
	uid?: number;
	groupId?: number;
}

export interface BridgeControllerOptions {
	statusDir: string;
	sessionId: string;
	workspacePath: string;
	now?: () => number;
	heartbeatIntervalMs?: number;
	groupId?: number;
	writeRecord?: (statusDir: string, record: AgentStatusRecord) => void;
}

interface PiExtensionContextLike {
	cwd: string;
	sessionManager: {
		getSessionId(): string;
	};
}

type PiEventHandler = (event: unknown, ctx: PiExtensionContextLike) => void | Promise<void>;

interface PiExtensionApiLike {
	on(event: string, handler: PiEventHandler): unknown;
}

export const AGENT_STATUS_SCHEMA_VERSION = 1 as const;
export const DEFAULT_HEARTBEAT_INTERVAL_MS = 10_000;
const DEFAULT_SHARED_DIR = '/srv/pi';
const MAX_SESSION_ID_LENGTH = 512;
const ALLOWED_FILE_KEYS = [
	'agent_type',
	'heartbeat_unix_ms',
	'schema_version',
	'session_id',
	'state',
	'status_updated_at_unix_ms',
	'workspace_path'
] as const;

function isWithin(child: string, parent: string): boolean {
	const relative = path.relative(parent, child);
	return relative === '' || (!relative.startsWith('..') && !path.isAbsolute(relative));
}

function canonicalExistingPath(raw: string): string | null {
	try {
		return fs.realpathSync(raw);
	} catch {
		return null;
	}
}

function canonicalMaybeMissing(raw: string): string {
	try {
		return fs.realpathSync(raw);
	} catch {
		return path.resolve(raw);
	}
}

/**
 * Resolve and validate the configured bridge directory. Returns null when
 * the extension is disabled or the directory is missing, unavailable, or
 * violates the restricted-location/permission boundary.
 */
export function resolveBridgeGroupGid(raw: string | undefined): number | undefined | null {
	if (raw === undefined || raw.trim() === '') {
		return undefined;
	}
	const trimmed = raw.trim();
	if (!/^[0-9]+$/.test(trimmed)) {
		return null;
	}
	const gid = Number(trimmed);
	if (!Number.isSafeInteger(gid) || gid <= 0 || gid > 0xffffffff) {
		return null;
	}
	return gid;
}

export function resolveBridgeDirectory(
	rawDir: string | undefined,
	options: BridgeDirectoryOptions
): string | null {
	if (typeof rawDir !== 'string' || rawDir.trim().length === 0) {
		return null;
	}
	if (!path.isAbsolute(rawDir) || rawDir.includes('\0')) {
		return null;
	}
	try {
		if (fs.lstatSync(rawDir).isSymbolicLink()) {
			return null;
		}
	} catch {
		return null;
	}
	const resolved = canonicalExistingPath(rawDir);
	if (resolved === null) {
		return null;
	}
	let stat: fs.Stats;
	try {
		stat = fs.statSync(resolved);
	} catch {
		return null;
	}
	if (!stat.isDirectory()) {
		return null;
	}
	if (options.groupId !== undefined) {
		if (!Number.isSafeInteger(options.groupId) || options.groupId <= 0) {
			return null;
		}
		if ((stat.mode & 0o7777) !== 0o750) {
			return null;
		}
		if (stat.gid !== options.groupId) {
			return null;
		}
	} else {
		// Default development bridge is owner-only (exact 0700).
		if ((stat.mode & 0o7777) !== 0o700) {
			return null;
		}
	}
	if (typeof options.uid === 'number') {
		if (stat.uid !== options.uid) {
			return null;
		}
	}

	const repoRoot = canonicalMaybeMissing(options.repoRoot);
	const sharedDir = canonicalMaybeMissing(options.sharedDir ?? DEFAULT_SHARED_DIR);
	if (isWithin(resolved, repoRoot) || isWithin(resolved, sharedDir)) {
		return null;
	}
	return resolved;
}

export function statusFileName(sessionId: string, agentType: string = 'pi'): string {
	const digest = crypto.createHash('sha256').update(`${agentType}\0${sessionId}`).digest('hex');
	return `${agentType}-${digest}.json`;
}

export function buildRecord(options: {
	sessionId: string;
	workspacePath: string;
	state: AgentState;
	statusUpdatedAtUnixMs: number;
	heartbeatUnixMs: number;
}): AgentStatusRecord {
	return {
		schema_version: AGENT_STATUS_SCHEMA_VERSION,
		agent_type: 'pi',
		session_id: options.sessionId,
		workspace_path: options.workspacePath,
		state: options.state,
		status_updated_at_unix_ms: options.statusUpdatedAtUnixMs,
		heartbeat_unix_ms: options.heartbeatUnixMs
	};
}

export interface WriteRecordOptions {
	groupId?: number;
}

export function writeStatusRecord(
	statusDir: string,
	record: AgentStatusRecord,
	options: WriteRecordOptions = {}
): void {
	const fileMode = options.groupId === undefined ? 0o600 : 0o640;
	const finalPath = path.join(statusDir, statusFileName(record.session_id, record.agent_type));
	const tempPath = path.join(
		statusDir,
		`.${statusFileName(record.session_id, record.agent_type)}.${process.pid}.${crypto.randomBytes(6).toString('hex')}.tmp`
	);
	let fd: number | undefined;
	try {
		fd = fs.openSync(
			tempPath,
			fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_EXCL,
			fileMode
		);
		if (options.groupId !== undefined) {
			const uid = typeof process.getuid === 'function' ? process.getuid() : -1;
			fs.fchownSync(fd, uid, options.groupId);
		}
		fs.fchmodSync(fd, fileMode);
		const tempStat = fs.fstatSync(fd);
		if ((tempStat.mode & 0o777) !== fileMode) {
			throw new Error('temporary status record mode mismatch');
		}
		if (options.groupId !== undefined && tempStat.gid !== options.groupId) {
			throw new Error('temporary status record group mismatch');
		}
		fs.writeFileSync(fd, `${JSON.stringify(record)}\n`, 'utf8');
		fs.fsyncSync(fd);
		fs.closeSync(fd);
		fd = undefined;
		fs.renameSync(tempPath, finalPath);
		if (options.groupId !== undefined) {
			const finalStat = fs.statSync(finalPath);
			if ((finalStat.mode & 0o777) !== fileMode || finalStat.gid !== options.groupId) {
				fs.unlinkSync(finalPath);
				throw new Error('final status record permissions mismatch');
			}
		}
	} catch (error) {
		if (fd !== undefined) {
			try {
				fs.closeSync(fd);
			} catch {
				// Ignore cleanup failure.
			}
		}
		try {
			fs.unlinkSync(tempPath);
		} catch {
			// Ignore cleanup failure.
		}
		throw error;
	}
}


export type AiUsageCostBasis = 'catalog_estimate' | 'provider_reported' | 'unavailable';
export type AiUsageSourceKind =
	| 'assistant_message'
	| 'tool_result'
	| 'compaction_summary'
	| 'branch_summary';

export interface AiUsageEventRecord {
	schema_version: 1;
	event_id: string;
	agent_type: 'pi';
	source_kind: AiUsageSourceKind;
	workspace_path: string;
	session_key: string;
	occurred_at_unix_ms: number;
	observed_at_unix_ms: number;
	provider: string | null;
	model: string | null;
	input_tokens: number;
	output_tokens: number;
	cache_read_tokens: number;
	cache_write_tokens: number;
	reasoning_tokens: number | null;
	cost_nano_usd: number | null;
	cost_basis: AiUsageCostBasis;
	request_count: number;
}

export const AI_USAGE_SCHEMA_VERSION = 1 as const;
export const MAX_USAGE_EVENT_BYTES = 4096;
export const MAX_USAGE_SPOOL_FILES = 4096;
const MAX_USAGE_TOKEN_COUNT = 1_000_000_000_000;
const MAX_USAGE_COST_NANO_USD = 1_000_000_000_000_000_000;
const MAX_OCCURRED_SKEW_MS = 300_000;

const ALLOWED_USAGE_KEYS = [
	'agent_type',
	'cache_read_tokens',
	'cache_write_tokens',
	'cost_basis',
	'cost_nano_usd',
	'event_id',
	'input_tokens',
	'model',
	'observed_at_unix_ms',
	'occurred_at_unix_ms',
	'output_tokens',
	'provider',
	'reasoning_tokens',
	'request_count',
	'schema_version',
	'session_key',
	'source_kind',
	'workspace_path'
] as const;

function isWithinRoot(child: string, parent: string): boolean {
	const relative = path.relative(parent, child);
	return relative === '' || (!relative.startsWith('..') && !path.isAbsolute(relative));
}

/**
 * Resolve an existing owner-only usage event directory. Returns null when disabled
 * or when any ownership, mode, type, or forbidden-location check fails.
 */
export function resolveUsageDirectory(
	rawDir: string | undefined,
	options: BridgeDirectoryOptions & { projectRoots?: string[]; usageGroupGid?: number }
): string | null {
	if (typeof rawDir !== 'string' || rawDir.trim().length === 0) {
		return null;
	}
	if (!path.isAbsolute(rawDir) || rawDir.includes('\0')) {
		return null;
	}
	try {
		if (fs.lstatSync(rawDir).isSymbolicLink()) {
			return null;
		}
	} catch {
		return null;
	}
	const resolved = canonicalExistingPath(rawDir);
	if (resolved === null) {
		return null;
	}
	let stat: fs.Stats;
	try {
		stat = fs.statSync(resolved);
	} catch {
		return null;
	}
	if (!stat.isDirectory()) {
		return null;
	}
	if (options.usageGroupGid !== undefined) {
		if (!Number.isSafeInteger(options.usageGroupGid) || options.usageGroupGid <= 0) {
			return null;
		}
		if ((stat.mode & 0o7777) !== 0o750 || stat.gid !== options.usageGroupGid) {
			return null;
		}
	} else if ((stat.mode & 0o7777) !== 0o700) {
		return null;
	}
	if (typeof options.uid === 'number' && stat.uid !== options.uid) {
		return null;
	}
	const repoRoot = canonicalMaybeMissing(options.repoRoot);
	const sharedDir = canonicalMaybeMissing(options.sharedDir ?? DEFAULT_SHARED_DIR);
	if (isWithinRoot(resolved, repoRoot) || isWithinRoot(resolved, sharedDir)) {
		return null;
	}
	for (const projectRoot of options.projectRoots ?? []) {
		if (isWithinRoot(resolved, canonicalMaybeMissing(projectRoot))) {
			return null;
		}
	}
	return resolved;
}

function safeOptionalName(value: unknown, maxLength: number): string | null {
	if (typeof value !== 'string' || value.length === 0 || value.length > maxLength) {
		return null;
	}
	return /[\u0000-\u001f\u007f]/.test(value) ? null : value;
}

function tokenCount(value: unknown): number | null {
	if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) {
		return null;
	}
	return value > MAX_USAGE_TOKEN_COUNT ? null : value;
}

function positiveTimestamp(value: unknown): number | null {
	if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) {
		return null;
	}
	const rounded = Math.trunc(value);
	return Number.isSafeInteger(rounded) && rounded > 0 ? rounded : null;
}

function parseTimestampValue(value: unknown): number | null {
	if (typeof value === 'number') {
		return positiveTimestamp(value);
	}
	if (typeof value === 'string') {
		const parsed = Date.parse(value);
		return Number.isFinite(parsed) && parsed > 0 ? Math.trunc(parsed) : null;
	}
	return null;
}

export function usageSessionKey(sessionId: string): string {
	return crypto.createHash('sha256').update(`moto-ai-usage-session-v1\0${sessionId}`).digest('hex');
}

export function usageEventId(
	sessionId: string,
	sourceKind: AiUsageSourceKind,
	entryId: string
): string {
	return crypto
		.createHash('sha256')
		.update(`moto-ai-usage-v1\0pi\0${sessionId}\0${sourceKind}\0${entryId}`)
		.digest('hex');
}

export function usageFileName(eventId: string): string {
	return `usage-${eventId}.json`;
}

interface UsageLike {
	input?: unknown;
	output?: unknown;
	cacheRead?: unknown;
	cacheWrite?: unknown;
	reasoning?: unknown;
	cost?: { total?: unknown; totalFromProvider?: unknown } | null;
}

function normalizeUsage(
	usage: unknown
): Pick<
	AiUsageEventRecord,
	| 'input_tokens'
	| 'output_tokens'
	| 'cache_read_tokens'
	| 'cache_write_tokens'
	| 'reasoning_tokens'
	| 'cost_nano_usd'
	| 'cost_basis'
> | null {
	if (typeof usage !== 'object' || usage === null) {
		return null;
	}
	const value = usage as UsageLike;
	const input = tokenCount(value.input);
	const output = tokenCount(value.output);
	const cacheRead = tokenCount(value.cacheRead);
	const cacheWrite = tokenCount(value.cacheWrite);
	if (input === null || output === null || cacheRead === null || cacheWrite === null) {
		return null;
	}
	let reasoning: number | null = null;
	if (value.reasoning !== undefined && value.reasoning !== null) {
		const parsed = tokenCount(value.reasoning);
		reasoning = parsed !== null && parsed <= output ? parsed : null;
	}
	let costNano: number | null = null;
	let costBasis: AiUsageCostBasis = 'unavailable';
	const costTotal = value.cost?.total;
	if (typeof costTotal === 'number' && Number.isFinite(costTotal) && costTotal >= 0) {
		const scaled = Math.round(costTotal * 1_000_000_000);
		if (Number.isSafeInteger(scaled) && scaled >= 0 && scaled <= MAX_USAGE_COST_NANO_USD) {
			costNano = scaled;
			costBasis = value.cost?.totalFromProvider === true ? 'provider_reported' : 'catalog_estimate';
		}
	}
	return {
		input_tokens: input,
		output_tokens: output,
		cache_read_tokens: cacheRead,
		cache_write_tokens: cacheWrite,
		reasoning_tokens: reasoning,
		cost_nano_usd: costNano,
		cost_basis: costBasis
	};
}

function clampOccurred(occurred: number | null, observed: number): number {
	if (occurred === null || occurred <= 0 || occurred > observed + MAX_OCCURRED_SKEW_MS) {
		return observed;
	}
	return occurred;
}

export interface UsageRecordOptions {
	sessionId: string;
	workspacePath: string;
	sourceKind: AiUsageSourceKind;
	entryId: string;
	rawUsage: unknown;
	occurredAt: unknown;
	observedAt: number;
	provider?: unknown;
	model?: unknown;
}

export function buildUsageEvent(options: UsageRecordOptions): AiUsageEventRecord | null {
	if (
		typeof options.entryId !== 'string' ||
		options.entryId.length === 0 ||
		options.entryId.length > 512 ||
		/[\u0000-\u001f\u007f]/.test(options.entryId)
	) {
		return null;
	}
	const normalized = normalizeUsage(options.rawUsage);
	if (normalized === null) {
		return null;
	}
	const observed = positiveTimestamp(options.observedAt) ?? Date.now();
	const occurred = clampOccurred(parseTimestampValue(options.occurredAt), observed);
	const requestCount =
		options.sourceKind === 'assistant_message' ||
		options.sourceKind === 'compaction_summary' ||
		options.sourceKind === 'branch_summary'
			? 1
			: 0;
	return {
		schema_version: AI_USAGE_SCHEMA_VERSION,
		event_id: usageEventId(options.sessionId, options.sourceKind, options.entryId),
		agent_type: 'pi',
		source_kind: options.sourceKind,
		workspace_path: options.workspacePath,
		session_key: usageSessionKey(options.sessionId),
		occurred_at_unix_ms: occurred,
		observed_at_unix_ms: observed,
		provider: safeOptionalName(options.provider, 128),
		model: safeOptionalName(options.model, 256),
		...normalized,
		request_count: requestCount
	};
}

export function usageRecordHasOnlyAllowedFields(record: Record<string, unknown>): boolean {
	const keys = Object.keys(record).sort();
	return (
		keys.length === ALLOWED_USAGE_KEYS.length &&
		keys.every((key, index) => key === ALLOWED_USAGE_KEYS[index])
	);
}

export function writeUsageEventFile(
	usageDir: string,
	record: AiUsageEventRecord,
	options: { maxFiles?: number; maxBytes?: number; groupId?: number } = {}
): boolean {
	const finalPath = path.join(usageDir, usageFileName(record.event_id));
	if (fs.existsSync(finalPath)) {
		return false;
	}
	try {
		const entries = fs.readdirSync(usageDir);
		const count = entries.filter(
			(name) => name.startsWith('usage-') && name.endsWith('.json')
		).length;
		if (count >= (options.maxFiles ?? MAX_USAGE_SPOOL_FILES)) {
			return false;
		}
	} catch {
		return false;
	}
	const serialized = `${JSON.stringify(record)}\n`;
	if (Buffer.byteLength(serialized, 'utf8') > (options.maxBytes ?? MAX_USAGE_EVENT_BYTES)) {
		return false;
	}
	const tempPath = path.join(
		usageDir,
		`.${usageFileName(record.event_id)}.${process.pid}.${crypto.randomBytes(6).toString('hex')}.tmp`
	);
	const fileMode = options.groupId === undefined ? 0o600 : 0o640;
	let fd: number | undefined;
	try {
		fd = fs.openSync(
			tempPath,
			fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_EXCL,
			fileMode
		);
		if (options.groupId !== undefined) {
			const uid = typeof process.getuid === 'function' ? process.getuid() : -1;
			fs.fchownSync(fd, uid, options.groupId);
		}
		fs.fchmodSync(fd, fileMode);
		const stat = fs.fstatSync(fd);
		if ((stat.mode & 0o777) !== fileMode) {
			throw new Error('usage record mode mismatch');
		}
		if (options.groupId !== undefined && stat.gid !== options.groupId) {
			throw new Error('usage record group mismatch');
		}
		fs.writeFileSync(fd, serialized, 'utf8');
		fs.fsyncSync(fd);
		fs.closeSync(fd);
		fd = undefined;
		if (fs.existsSync(finalPath)) {
			fs.unlinkSync(tempPath);
			return false;
		}
		fs.renameSync(tempPath, finalPath);
		return true;
	} catch {
		if (fd !== undefined) {
			try {
				fs.closeSync(fd);
			} catch {
				// Ignore cleanup failure.
			}
		}
		try {
			fs.unlinkSync(tempPath);
		} catch {
			// Ignore cleanup failure.
		}
		return false;
	}
}

export class UsageController {
	readonly usageDir: string;
	readonly sessionId: string;
	readonly workspacePath: string;
	private readonly now: () => number;
	private readonly writeRecord: (usageDir: string, record: AiUsageEventRecord) => boolean;

	constructor(options: {
		usageDir: string;
		sessionId: string;
		workspacePath: string;
		now?: () => number;
		groupId?: number;
		writeRecord?: (usageDir: string, record: AiUsageEventRecord) => boolean;
	}) {
		this.usageDir = options.usageDir;
		this.sessionId = options.sessionId;
		this.workspacePath = options.workspacePath;
		this.now = options.now ?? Date.now;
		const groupId = options.groupId;
		this.writeRecord =
			options.writeRecord ??
			((usageDir, record) =>
				writeUsageEventFile(usageDir, record, {
					maxFiles: MAX_USAGE_SPOOL_FILES,
					groupId
				}));
	}

	private emit(record: AiUsageEventRecord | null): void {
		if (!record) {
			return;
		}
		try {
			this.writeRecord(this.usageDir, record);
		} catch {
			// Usage capture must never crash or block Pi.
		}
	}

	captureTurnEnd(event: unknown): void {
		if (typeof event !== 'object' || event === null) {
			return;
		}
		const value = event as {
			message?: Record<string, unknown>;
			toolResults?: unknown[];
			messageEntryId?: unknown;
			toolResultEntryIds?: unknown[];
		};
		const message = value.message;
		if (
			message &&
			message.role === 'assistant' &&
			typeof value.messageEntryId === 'string'
		) {
			const record = buildUsageEvent({
				sessionId: this.sessionId,
				workspacePath: this.workspacePath,
				sourceKind: 'assistant_message',
				entryId: value.messageEntryId,
				rawUsage: message.usage,
				occurredAt: message.timestamp,
				observedAt: this.now(),
				provider: message.provider,
				model: message.responseModel ?? message.model
			});
			this.emit(record);
		}
		const results = Array.isArray(value.toolResults) ? value.toolResults : [];
		const ids = Array.isArray(value.toolResultEntryIds) ? value.toolResultEntryIds : [];
		if (results.length > 0 && results.length === ids.length) {
			for (let index = 0; index < results.length; index += 1) {
				const result = results[index] as Record<string, unknown> | null;
				const entryId = ids[index];
				if (!result || typeof result !== 'object' || typeof entryId !== 'string') {
					continue;
				}
				if (result.usage === undefined || result.usage === null) {
					continue;
				}
				const record = buildUsageEvent({
					sessionId: this.sessionId,
					workspacePath: this.workspacePath,
					sourceKind: 'tool_result',
					entryId,
					rawUsage: result.usage,
					occurredAt: result.timestamp,
					observedAt: this.now()
				});
				this.emit(record);
			}
		}
	}

	captureCompaction(compactionEntry: unknown): void {
		if (typeof compactionEntry !== 'object' || compactionEntry === null) {
			return;
		}
		const entry = compactionEntry as Record<string, unknown>;
		if (typeof entry.id !== 'string' || entry.usage === undefined || entry.usage === null) {
			return;
		}
		this.emit(
			buildUsageEvent({
				sessionId: this.sessionId,
				workspacePath: this.workspacePath,
				sourceKind: 'compaction_summary',
				entryId: entry.id,
				rawUsage: entry.usage,
				occurredAt: entry.timestamp,
				observedAt: this.now()
			})
		);
	}

	captureBranchSummary(summaryEntry: unknown): void {
		if (typeof summaryEntry !== 'object' || summaryEntry === null) {
			return;
		}
		const entry = summaryEntry as Record<string, unknown>;
		if (typeof entry.id !== 'string' || entry.usage === undefined || entry.usage === null) {
			return;
		}
		this.emit(
			buildUsageEvent({
				sessionId: this.sessionId,
				workspacePath: this.workspacePath,
				sourceKind: 'branch_summary',
				entryId: entry.id,
				rawUsage: entry.usage,
				occurredAt: entry.timestamp,
				observedAt: this.now()
			})
		);
	}
}

/**
 * Map verified Pi lifecycle events to bridge states. `agent_end` is not a
 * final idle signal because Pi may still retry/compact/continue afterward.
 */
export function mapLifecycleEvent(
	eventKind: string,
	currentState: AgentState | undefined,
	priorState?: AgentState
): AgentState {
	switch (eventKind) {
		case 'session_start':
		case 'agent_settled':
			return 'idle';
		case 'before_agent_start':
		case 'agent_start':
			return 'working';
		case 'ui_prompt_start':
			return 'waiting';
		case 'ui_prompt_end':
			if (priorState && priorState !== 'waiting') {
				return priorState;
			}
			return currentState === 'working' ? 'working' : 'idle';
		case 'session_shutdown':
			return 'completed';
		case 'error':
			return 'error';
		default:
			return 'unknown';
	}
}

export class BridgeController {
	readonly statusDir: string;
	readonly sessionId: string;
	readonly workspacePath: string;
	private readonly now: () => number;
	private readonly heartbeatIntervalMs: number;
	private readonly writeRecord: (statusDir: string, record: AgentStatusRecord) => void;
	private readonly groupId: number | undefined;
	private state: AgentState = 'unknown';
	private statusUpdatedAtUnixMs = 0;
	private heartbeatUnixMs = 0;
	private waitingPreviousState: AgentState | undefined;
	private active = false;
	private timer: ReturnType<typeof setInterval> | undefined;

	constructor(options: BridgeControllerOptions) {
		this.statusDir = options.statusDir;
		this.sessionId = options.sessionId;
		this.workspacePath = options.workspacePath;
		this.now = options.now ?? Date.now;
		this.heartbeatIntervalMs = options.heartbeatIntervalMs ?? DEFAULT_HEARTBEAT_INTERVAL_MS;
		this.groupId = options.groupId;
		this.writeRecord =
			options.writeRecord ??
			((statusDir, record) => writeStatusRecord(statusDir, record, { groupId: this.groupId }));
	}

	get isActive(): boolean {
		return this.active;
	}

	get currentState(): AgentState {
		return this.state;
	}

	start(initialState: AgentState = 'idle'): void {
		if (this.active) {
			return;
		}
		this.active = true;
		this.state = initialState;
		const timestamp = this.now();
		this.statusUpdatedAtUnixMs = timestamp;
		this.heartbeatUnixMs = timestamp;
		this.persist();
		this.startHeartbeat();
	}

	setState(next: AgentState): void {
		if (!this.active) {
			return;
		}
		const timestamp = this.now();
		if (next !== this.state) {
			this.state = next;
			this.statusUpdatedAtUnixMs = timestamp;
		}
		this.heartbeatUnixMs = timestamp;
		this.persist();
	}

	applyLifecycleEvent(eventKind: string): void {
		if (!this.active) {
			return;
		}
		const next = mapLifecycleEvent(eventKind, this.state, this.waitingPreviousState);
		if (eventKind === 'ui_prompt_start' && this.state !== 'waiting') {
			this.waitingPreviousState = this.state;
		}
		this.setState(next);
		if (eventKind === 'ui_prompt_end') {
			this.waitingPreviousState = undefined;
		}
	}

	reportExplicitFailure(): void {
		this.setState('error');
	}

	shutdown(): void {
		if (!this.active) {
			return;
		}
		const timestamp = this.now();
		if (this.state !== 'completed') {
			this.state = 'completed';
			this.statusUpdatedAtUnixMs = timestamp;
		}
		this.heartbeatUnixMs = timestamp;
		this.persist();
		this.stopHeartbeat();
		this.active = false;
		this.waitingPreviousState = undefined;
	}

	private persist(): void {
		const record = buildRecord({
			sessionId: this.sessionId,
			workspacePath: this.workspacePath,
			state: this.state,
			statusUpdatedAtUnixMs: this.statusUpdatedAtUnixMs,
			heartbeatUnixMs: this.heartbeatUnixMs
		});
		try {
			this.writeRecord(this.statusDir, record);
		} catch {
			// Status reporting must never crash or block Pi.
		}
	}

	private startHeartbeat(): void {
		if (this.timer !== undefined || this.heartbeatIntervalMs <= 0) {
			return;
		}
		this.timer = setInterval(() => {
			if (!this.active) {
				return;
			}
			this.heartbeatUnixMs = this.now();
			this.persist();
		}, this.heartbeatIntervalMs);
		this.timer.unref?.();
	}

	private stopHeartbeat(): void {
		if (this.timer !== undefined) {
			clearInterval(this.timer);
			this.timer = undefined;
		}
	}
}

function canonicalWorkspacePath(rawCwd: string): string | null {
	if (typeof rawCwd !== 'string' || rawCwd.length === 0) {
		return null;
	}
	const resolved = canonicalExistingPath(rawCwd);
	if (resolved === null) {
		return null;
	}
	try {
		return fs.statSync(resolved).isDirectory() ? resolved : null;
	} catch {
		return null;
	}
}

function isValidSessionId(value: unknown): value is string {
	return (
		typeof value === 'string' &&
		value.trim().length > 0 &&
		value.length <= MAX_SESSION_ID_LENGTH &&
		!/[\u0000-\u001f\u007f]/.test(value)
	);
}

export default function motoAgentStatusExtension(pi: PiExtensionApiLike): void {
	const extensionRoot = canonicalMaybeMissing(
		path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..')
	);
	let controller: BridgeController | null = null;
	let usageController: UsageController | null = null;

	const withController = (
		ctx: PiExtensionContextLike | undefined,
		action: (activeController: BridgeController) => void
	): void => {
		if (!controller || !ctx) {
			return;
		}
		let currentSessionId: string;
		try {
			currentSessionId = ctx.sessionManager.getSessionId();
		} catch {
			return;
		}
		if (currentSessionId !== controller.sessionId) {
			return;
		}
		action(controller);
	};

	const withUsageController = (
		ctx: PiExtensionContextLike | undefined,
		action: (activeController: UsageController) => void
	): void => {
		if (!usageController || !ctx) {
			return;
		}
		let currentSessionId: string;
		try {
			currentSessionId = ctx.sessionManager.getSessionId();
		} catch {
			return;
		}
		if (currentSessionId !== usageController.sessionId) {
			return;
		}
		action(usageController);
	};

	pi.on('session_start', (_event, ctx) => {
		if (controller) {
			controller.shutdown();
			controller = null;
		}
		usageController = null;
		let sessionId: string;
		try {
			sessionId = ctx.sessionManager.getSessionId();
		} catch {
			return;
		}
		if (!isValidSessionId(sessionId)) {
			return;
		}
		const workspacePath = canonicalWorkspacePath(ctx.cwd);
		if (workspacePath === null) {
			return;
		}
		const groupId = resolveBridgeGroupGid(process.env.MOTO_AGENT_STATUS_GROUP);
		if (groupId !== null) {
			const statusDir = resolveBridgeDirectory(process.env.MOTO_AGENT_STATUS_DIR, {
				repoRoot: extensionRoot,
				uid: typeof process.getuid === 'function' ? process.getuid() : undefined,
				groupId
			});
			if (statusDir !== null) {
				controller = new BridgeController({
					statusDir,
					sessionId,
					workspacePath,
					groupId
				});
				controller.start('idle');
			}
		}
		const projectRoots = (process.env.MOTO_PROJECT_ROOTS ?? '')
			.split(':')
			.map((entry) => entry.trim())
			.filter((entry) => entry.length > 0);
		const usageGroupRaw = (process.env.MOTO_AI_USAGE_GROUP ?? '').trim();
		let usageGroupGid: number | undefined;
		if (usageGroupRaw.length > 0) {
			const parsed = resolveBridgeGroupGid(usageGroupRaw);
			if (parsed === null || parsed === undefined) {
				usageController = null;
			} else {
				usageGroupGid = parsed;
			}
		}
		const usageDir =
			usageGroupRaw.length > 0 && usageGroupGid === undefined
				? null
				: resolveUsageDirectory(process.env.MOTO_AI_USAGE_DIR, {
						repoRoot: extensionRoot,
						uid: typeof process.getuid === 'function' ? process.getuid() : undefined,
						projectRoots,
						usageGroupGid
					});
		if (usageDir !== null) {
			usageController = new UsageController({
				usageDir,
				sessionId,
				workspacePath,
				groupId: usageGroupGid
			});
		}
	});

	pi.on('before_agent_start', (_event, ctx) => {
		withController(ctx, (activeController) => activeController.setState('working'));
	});

	pi.on('agent_start', (_event, ctx) => {
		withController(ctx, (activeController) => activeController.setState('working'));
	});

	// Deliberately no `agent_end` handler: Pi may retry, compact, or continue.
	pi.on('agent_settled', (_event, ctx) => {
		withController(ctx, (activeController) => activeController.applyLifecycleEvent('agent_settled'));
	});

	pi.on('ui_prompt_start', (_event, ctx) => {
		withController(ctx, (activeController) =>
			activeController.applyLifecycleEvent('ui_prompt_start')
		);
	});

	pi.on('ui_prompt_end', (_event, ctx) => {
		withController(ctx, (activeController) =>
			activeController.applyLifecycleEvent('ui_prompt_end')
		);
	});

	pi.on('turn_end', (event, ctx) => {
		withUsageController(ctx, (activeController) => activeController.captureTurnEnd(event));
	});

	pi.on('session_compact', (event, ctx) => {
		if (typeof event === 'object' && event !== null) {
			const compactionEntry = (event as { compactionEntry?: unknown }).compactionEntry;
			withUsageController(ctx, (activeController) =>
				activeController.captureCompaction(compactionEntry)
			);
		}
	});

	pi.on('session_tree', (event, ctx) => {
		if (typeof event === 'object' && event !== null) {
			const summaryEntry = (event as { summaryEntry?: unknown }).summaryEntry;
			withUsageController(ctx, (activeController) =>
				activeController.captureBranchSummary(summaryEntry)
			);
		}
	});

	pi.on('session_shutdown', (_event, ctx) => {
		let matchesStatus = false;
		let matchesUsage = false;
		if (controller) {
			try {
				matchesStatus = ctx.sessionManager.getSessionId() === controller.sessionId;
			} catch {
				matchesStatus = false;
			}
		}
		if (usageController) {
			try {
				matchesUsage = ctx.sessionManager.getSessionId() === usageController.sessionId;
			} catch {
				matchesUsage = false;
			}
		}
		if (matchesStatus && controller) {
			controller.shutdown();
			controller = null;
		}
		if (matchesUsage) {
			usageController = null;
		}
	});
}

export function recordHasOnlyAllowedFields(record: Record<string, unknown>): boolean {
	const keys = Object.keys(record).sort();
	return (
		keys.length === ALLOWED_FILE_KEYS.length &&
		keys.every((key, index) => key === ALLOWED_FILE_KEYS[index])
	);
}

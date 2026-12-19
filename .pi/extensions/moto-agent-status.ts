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

	pi.on('session_start', (_event, ctx) => {
		if (controller) {
			controller.shutdown();
			controller = null;
		}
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
		if (groupId === null) {
			return;
		}
		const statusDir = resolveBridgeDirectory(process.env.MOTO_AGENT_STATUS_DIR, {
			repoRoot: extensionRoot,
			uid: typeof process.getuid === 'function' ? process.getuid() : undefined,
			groupId
		});
		if (statusDir === null) {
			return;
		}
		controller = new BridgeController({
			statusDir,
			sessionId,
			workspacePath,
			groupId
		});
		controller.start('idle');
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

	pi.on('session_shutdown', (_event, ctx) => {
		if (!controller) {
			return;
		}
		let matches = false;
		try {
			matches = ctx.sessionManager.getSessionId() === controller.sessionId;
		} catch {
			matches = false;
		}
		if (matches) {
			controller.shutdown();
			controller = null;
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

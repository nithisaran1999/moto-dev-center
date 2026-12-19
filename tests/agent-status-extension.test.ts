import { afterEach, describe, expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import motoAgentStatusExtension, {
	BridgeController,
	mapLifecycleEvent,
	recordHasOnlyAllowedFields,
	resolveBridgeDirectory,
	resolveBridgeGroupGid,
	statusFileName,
	type AgentStatusRecord
} from '../.pi/extensions/moto-agent-status.ts';

const tempDirs: string[] = [];

function makeTempDir(label: string, mode = 0o700): string {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), `moto-agent-bridge-${label}-`));
	fs.chmodSync(dir, mode);
	tempDirs.push(dir);
	return dir;
}

function makeChildDir(parent: string, name: string, mode = 0o700): string {
	const dir = path.join(parent, name);
	fs.mkdirSync(dir);
	fs.chmodSync(dir, mode);
	return dir;
}

function readRecords(dir: string): AgentStatusRecord[] {
	return fs
		.readdirSync(dir)
		.filter((name) => name.endsWith('.json'))
		.sort()
		.map((name) => JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8')) as AgentStatusRecord);
}

afterEach(() => {
	while (tempDirs.length > 0) {
		const dir = tempDirs.pop();
		if (dir) {
			fs.rmSync(dir, { recursive: true, force: true });
		}
	}
});

describe('bridge directory validation', () => {
	test('disabled when env is unset, blank, relative, or missing', () => {
		const repoRoot = makeTempDir('repo');
		expect(resolveBridgeDirectory(undefined, { repoRoot })).toBeNull();
		expect(resolveBridgeDirectory('', { repoRoot })).toBeNull();
		expect(resolveBridgeDirectory('   ', { repoRoot })).toBeNull();
		expect(resolveBridgeDirectory('relative/status', { repoRoot })).toBeNull();
		expect(resolveBridgeDirectory(path.join(repoRoot, 'missing'), { repoRoot })).toBeNull();
	});

	test('requires an existing restricted owner-only directory', () => {
		const repoRoot = makeTempDir('repo');
		const insecure = makeTempDir('insecure', 0o755);
		expect(resolveBridgeDirectory(insecure, { repoRoot })).toBeNull();

		const secure = makeTempDir('secure', 0o700);
		const resolved = resolveBridgeDirectory(secure, { repoRoot });
		expect(resolved).toBe(fs.realpathSync(secure));
	});

	test('refuses paths inside shared Pi configuration or the tracked repository', () => {
		const root = makeTempDir('forbidden');
		const repoRoot = makeChildDir(root, 'repo');
		fs.mkdirSync(path.join(repoRoot, '.pi'));
		const insideRepo = makeChildDir(repoRoot, 'status');
		expect(resolveBridgeDirectory(insideRepo, { repoRoot })).toBeNull();

		const sharedDir = makeChildDir(root, 'shared');
		const insideShared = makeChildDir(sharedDir, 'status');
		expect(resolveBridgeDirectory(insideShared, { repoRoot, sharedDir })).toBeNull();
	});

	test('hashes session identifiers into safe file names', () => {
		const name = statusFileName('../escape/session', 'pi');
		expect(name.startsWith('pi-')).toBe(true);
		expect(name.endsWith('.json')).toBe(true);
		expect(name).not.toContain('escape');
		expect(name).not.toContain('/');
		expect(name).toBe(statusFileName('../escape/session', 'pi'));
	});
});

describe('bridge controller lifecycle and metadata', () => {
	test('writes only allowed fields atomically with 0600 permissions', () => {
		const repoRoot = makeTempDir('repo');
		const statusDir = makeTempDir('status');
		let now = 1_700_000_000_000;
		const controller = new BridgeController({
			statusDir,
			sessionId: 'session/with:odd chars',
			workspacePath: '/tmp/workspace',
			now: () => now,
			heartbeatIntervalMs: 0
		});
		controller.start('idle');

		const files = fs.readdirSync(statusDir);
		expect(files).toHaveLength(1);
		expect(files[0]).not.toContain('session');
		const filePath = path.join(statusDir, files[0]);
		expect(fs.statSync(filePath).mode & 0o777).toBe(0o600);
		const raw = JSON.parse(fs.readFileSync(filePath, 'utf8')) as Record<string, unknown>;
		expect(recordHasOnlyAllowedFields(raw)).toBe(true);
		expect(raw).toEqual({
			schema_version: 1,
			agent_type: 'pi',
			session_id: 'session/with:odd chars',
			workspace_path: '/tmp/workspace',
			state: 'idle',
			status_updated_at_unix_ms: now,
			heartbeat_unix_ms: now
		});
		expect(resolveBridgeDirectory(statusDir, { repoRoot })).toBe(fs.realpathSync(statusDir));
	});

	test('maps verified lifecycle events without treating agent_end as idle', () => {
		const repoRoot = makeTempDir('repo');
		const statusDir = makeTempDir('status');
		let now = 1_000;
		const controller = new BridgeController({
			statusDir,
			sessionId: 'session-1',
			workspacePath: '/tmp/workspace',
			now: () => now,
			heartbeatIntervalMs: 0
		});
		controller.start('idle');

		now = 2_000;
		controller.applyLifecycleEvent('agent_start');
		expect(controller.currentState).toBe('working');

		now = 3_000;
		controller.applyLifecycleEvent('ui_prompt_start');
		expect(controller.currentState).toBe('waiting');

		now = 3_500;
		controller.applyLifecycleEvent('ui_prompt_end');
		expect(controller.currentState).toBe('working');

		now = 4_000;
		controller.applyLifecycleEvent('agent_end');
		expect(controller.currentState).not.toBe('idle');

		now = 5_000;
		controller.applyLifecycleEvent('agent_settled');
		expect(controller.currentState).toBe('idle');

		now = 6_000;
		controller.reportExplicitFailure();
		expect(controller.currentState).toBe('error');

		now = 7_000;
		controller.shutdown();
		const record = readRecords(statusDir)[0];
		expect(record.state).toBe('completed');
		expect(record.status_updated_at_unix_ms).toBe(7_000);
		expect(record.heartbeat_unix_ms).toBe(7_000);

		expect(mapLifecycleEvent('session_start', undefined)).toBe('idle');
		expect(mapLifecycleEvent('agent_settled', 'working')).toBe('idle');
		expect(mapLifecycleEvent('agent_end', 'working')).toBe('unknown');
		expect(mapLifecycleEvent('error', 'working')).toBe('error');
		expect(resolveBridgeDirectory(statusDir, { repoRoot })).not.toBeNull();
	});

	test('heartbeat timer advances while active and stops on shutdown', async () => {
		const statusDir = makeTempDir('heartbeat');
		const controller = new BridgeController({
			statusDir,
			sessionId: 'heartbeat-session',
			workspacePath: '/tmp/workspace',
			now: () => Date.now(),
			heartbeatIntervalMs: 20
		});
		controller.start('working');
		const first = readRecords(statusDir)[0];
		await new Promise((resolve) => setTimeout(resolve, 70));
		const second = readRecords(statusDir)[0];
		expect(second.heartbeat_unix_ms).toBeGreaterThan(first.heartbeat_unix_ms);
		expect(second.status_updated_at_unix_ms).toBe(first.status_updated_at_unix_ms);

		controller.shutdown();
		const completed = readRecords(statusDir)[0];
		expect(completed.state).toBe('completed');
		expect(controller.isActive).toBe(false);
		await new Promise((resolve) => setTimeout(resolve, 70));
		const afterShutdown = readRecords(statusDir)[0];
		expect(afterShutdown.heartbeat_unix_ms).toBe(completed.heartbeat_unix_ms);
	});

	test('session replacement writes separate completed and new idle records', () => {
		const statusDir = makeTempDir('sessions');
		const first = new BridgeController({
			statusDir,
			sessionId: 'session-a',
			workspacePath: '/tmp/workspace',
			now: () => 1_000,
			heartbeatIntervalMs: 0
		});
		first.start('idle');
		first.shutdown();

		const second = new BridgeController({
			statusDir,
			sessionId: 'session-b',
			workspacePath: '/tmp/workspace',
			now: () => 2_000,
			heartbeatIntervalMs: 0
		});
		second.start('idle');

		const records = readRecords(statusDir);
		expect(records).toHaveLength(2);
		expect(records.find((record) => record.session_id === 'session-a')?.state).toBe('completed');
		expect(records.find((record) => record.session_id === 'session-b')?.state).toBe('idle');
	});
});

describe('Pi extension integration', () => {
	test('is inert without MOTO_AGENT_STATUS_DIR and reports metadata when opted in', () => {
		const root = makeTempDir('factory');
		const statusDir = makeChildDir(root, 'status');
		const workspaceDir = makeChildDir(root, 'workspace');
		const previous = process.env.MOTO_AGENT_STATUS_DIR;

		try {
			delete process.env.MOTO_AGENT_STATUS_DIR;
			const disabledHandlers = new Map<string, (event: unknown, ctx: unknown) => void>();
			const disabledPi = {
				on(event: string, handler: (event: unknown, ctx: unknown) => void) {
					disabledHandlers.set(event, handler);
				}
			};
			const disabledCtx = {
				cwd: workspaceDir,
				sessionManager: { getSessionId: () => 'disabled-session' }
			};
			motoAgentStatusExtension(disabledPi as never);
			disabledHandlers.get('session_start')?.({}, disabledCtx);
			expect(readRecords(statusDir)).toHaveLength(0);

			process.env.MOTO_AGENT_STATUS_DIR = statusDir;
			const handlers = new Map<string, (event: unknown, ctx: unknown) => void>();
			const pi = {
				on(event: string, handler: (event: unknown, ctx: unknown) => void) {
					handlers.set(event, handler);
				}
			};
			const ctx = {
				cwd: workspaceDir,
				sessionManager: {
					getSessionId: () => 'factory-session',
					getEntries() {
						throw new Error('extension must not read session entries');
					},
					getSessionFile() {
						throw new Error('extension must not read session files');
					}
				}
			};
			motoAgentStatusExtension(pi as never);
			expect(handlers.has('agent_end')).toBe(false);
			handlers.get('session_start')?.({}, ctx);
			expect(readRecords(statusDir)[0]).toMatchObject({
				agent_type: 'pi',
				session_id: 'factory-session',
				workspace_path: fs.realpathSync(workspaceDir),
				state: 'idle'
			});

			handlers.get('agent_start')?.({}, ctx);
			expect(readRecords(statusDir)[0].state).toBe('working');
			handlers.get('ui_prompt_start')?.({}, ctx);
			expect(readRecords(statusDir)[0].state).toBe('waiting');
			handlers.get('ui_prompt_end')?.({}, ctx);
			expect(readRecords(statusDir)[0].state).toBe('working');
			handlers.get('agent_settled')?.({}, ctx);
			expect(readRecords(statusDir)[0].state).toBe('idle');
			handlers.get('session_shutdown')?.({}, ctx);
			expect(readRecords(statusDir)[0].state).toBe('completed');
		} finally {
			if (previous === undefined) {
				delete process.env.MOTO_AGENT_STATUS_DIR;
			} else {
				process.env.MOTO_AGENT_STATUS_DIR = previous;
			}
		}
	});
});

describe('production group-restricted bridge mode', () => {
	function currentGid(): number {
		return typeof process.getegid === 'function' ? process.getegid() : process.getgid();
	}

	function currentUid(): number {
		return typeof process.geteuid === 'function' ? process.geteuid() : process.getuid();
	}

	test('validates configured group directory and writes atomic 0640 records', () => {
		const repoRoot = makeTempDir('repo');
		const statusDir = makeTempDir('group-status', 0o750);
		const gid = currentGid();
		const uid = currentUid();

		const resolved = resolveBridgeDirectory(statusDir, {
			repoRoot,
			uid,
			groupId: gid
		});
		expect(resolved).toBe(fs.realpathSync(statusDir));

		const controller = new BridgeController({
			statusDir,
			sessionId: 'group-session',
			workspacePath: '/tmp/workspace',
			now: () => 1_700_000_000_000,
			heartbeatIntervalMs: 0,
			groupId: gid
		});
		controller.start('idle');
		const files = fs.readdirSync(statusDir);
		expect(files).toHaveLength(1);
		const finalPath = path.join(statusDir, files[0]);
		let stat = fs.statSync(finalPath);
		expect(stat.mode & 0o777).toBe(0o640);
		expect(stat.gid).toBe(gid);

		// Replacing the record must preserve scoped group/mode permissions.
		controller.setState('working');
		const replaced = fs.readdirSync(statusDir);
		expect(replaced).toEqual(files);
		stat = fs.statSync(finalPath);
		expect(stat.mode & 0o777).toBe(0o640);
		expect(stat.gid).toBe(gid);
		const raw = JSON.parse(fs.readFileSync(finalPath, 'utf8')) as AgentStatusRecord;
		expect(raw.state).toBe('working');
		expect(recordHasOnlyAllowedFields(raw)).toBe(true);
	});

	test('refuses wrong group, wrong mode, world permissions, and symlinks', () => {
		const repoRoot = makeTempDir('repo');
		const statusDir = makeTempDir('group-invalid', 0o750);
		const gid = currentGid();
		expect(
			resolveBridgeDirectory(statusDir, {
				repoRoot,
				uid: currentUid(),
				groupId: gid + 1
			})
		).toBeNull();

		fs.chmodSync(statusDir, 0o755);
		expect(
			resolveBridgeDirectory(statusDir, {
				repoRoot,
				uid: currentUid(),
				groupId: gid
			})
		).toBeNull();

		fs.chmodSync(statusDir, 0o700);
		expect(
			resolveBridgeDirectory(statusDir, {
				repoRoot,
				uid: currentUid(),
				groupId: gid
			})
		).toBeNull();

		fs.chmodSync(statusDir, 0o2750);
		expect(
			resolveBridgeDirectory(statusDir, {
				repoRoot,
				uid: currentUid(),
				groupId: gid
			})
		).toBeNull();

		const linkParent = makeTempDir('group-link-parent');
		const link = path.join(linkParent, 'link');
		fs.symlinkSync(statusDir, link);
		expect(
			resolveBridgeDirectory(link, {
				repoRoot,
				uid: currentUid(),
				groupId: gid
			})
		).toBeNull();
	});

	test('group env parsing and default owner-only regression', () => {
		expect(resolveBridgeGroupGid(undefined)).toBeUndefined();
		expect(resolveBridgeGroupGid('   ')).toBeUndefined();
		expect(resolveBridgeGroupGid('0')).toBeNull();
		expect(resolveBridgeGroupGid('not-a-gid')).toBeNull();
		expect(resolveBridgeGroupGid(String(currentGid()))).toBe(currentGid());

		const repoRoot = makeTempDir('repo');
		const groupDir = makeTempDir('default-reject', 0o750);
		expect(resolveBridgeDirectory(groupDir, { repoRoot })).toBeNull();
		const specialDir = makeTempDir('default-special', 0o700);
		fs.chmodSync(specialDir, 0o1700);
		expect(resolveBridgeDirectory(specialDir, { repoRoot })).toBeNull();
		const ownerDir = makeTempDir('default-owner', 0o700);
		expect(resolveBridgeDirectory(ownerDir, { repoRoot })).toBe(fs.realpathSync(ownerDir));
		const controller = new BridgeController({
			statusDir: ownerDir,
			sessionId: 'default-session',
			workspacePath: '/tmp/workspace',
			now: () => 1_000,
			heartbeatIntervalMs: 0
		});
		controller.start('idle');
		const [file] = fs.readdirSync(ownerDir);
		expect(fs.statSync(path.join(ownerDir, file)).mode & 0o777).toBe(0o600);
	});
});

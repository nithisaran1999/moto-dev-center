import { afterEach, describe, expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import motoAgentStatusExtension, {
	MAX_USAGE_SPOOL_FILES,
	UsageController,
	buildUsageEvent,
	resolveUsageDirectory,
	usageEventId,
	usageFileName,
	usageSessionKey,
	usageRecordHasOnlyAllowedFields,
	writeUsageEventFile,
	type AiUsageEventRecord
} from '../.pi/extensions/moto-agent-status.ts';

const tempDirs: string[] = [];

function makeTempDir(label: string, mode = 0o700): string {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), `moto-ai-usage-${label}-`));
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

function readUsageRecords(dir: string): AiUsageEventRecord[] {
	return fs
		.readdirSync(dir)
		.filter((name) => name.startsWith('usage-') && name.endsWith('.json'))
		.sort()
		.map((name) => JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8')) as AiUsageEventRecord);
}

function assistantEvent(entryId = 'entry-1', usageOverrides: Record<string, unknown> = {}) {
	return {
		type: 'turn_end',
		turnIndex: 0,
		messageEntryId: entryId,
		toolResultEntryIds: [],
		message: {
			role: 'assistant',
			provider: 'anthropic',
			model: 'claude-sonnet-4-5',
			responseModel: 'claude-sonnet-4-5-20260101',
			timestamp: 1_700_000_000_000,
			stopReason: 'stop',
			content: [{ type: 'text', text: 'SECRET_ASSISTANT_RESPONSE' }],
			usage: {
				input: 1000,
				output: 200,
				cacheRead: 500,
				cacheWrite: 100,
				reasoning: 50,
				cacheWrite1h: 20,
				totalTokens: 99999,
				cost: { total: 0.015, totalFromProvider: false },
				...usageOverrides
			}
		}
	};
}

afterEach(() => {
	while (tempDirs.length > 0) {
		const dir = tempDirs.pop();
		if (dir) fs.rmSync(dir, { recursive: true, force: true });
	}
});

describe('AI usage directory and record boundaries', () => {
	test('requires an existing owner-only directory outside repo/shared/project roots', () => {
		const root = makeTempDir('dirroot');
		const repo = makeChildDir(root, 'repo');
		const project = makeChildDir(root, 'project');
		const good = makeChildDir(root, 'usage');
		const insecure = makeChildDir(root, 'insecure', 0o755);
		const insideRepo = makeChildDir(repo, 'usage');
		const insideProject = makeChildDir(project, 'usage');
		expect(resolveUsageDirectory(undefined, { repoRoot: repo })).toBeNull();
		expect(resolveUsageDirectory('', { repoRoot: repo })).toBeNull();
		expect(resolveUsageDirectory('relative', { repoRoot: repo })).toBeNull();
		expect(resolveUsageDirectory(insecure, { repoRoot: repo })).toBeNull();
		expect(resolveUsageDirectory(insideRepo, { repoRoot: repo })).toBeNull();
		expect(resolveUsageDirectory(insideProject, { repoRoot: repo, projectRoots: [project] })).toBeNull();
		expect(resolveUsageDirectory(good, { repoRoot: repo, projectRoots: [project] })).toBe(
			fs.realpathSync(good)
		);
	});

	test('builds deterministic dedup ids and allowlisted records only', () => {
		const id1 = usageEventId('session-1', 'assistant_message', 'entry-1');
		const id2 = usageEventId('session-1', 'assistant_message', 'entry-1');
		const id3 = usageEventId('session-1', 'assistant_message', 'entry-2');
		expect(id1).toBe(id2);
		expect(id1).not.toBe(id3);
		expect(usageFileName(id1)).toBe(`usage-${id1}.json`);

		const record = buildUsageEvent({
			sessionId: 'session-1',
			workspacePath: '/tmp/project',
			sourceKind: 'assistant_message',
			entryId: 'entry-1',
			rawUsage: assistantEvent().message.usage,
			occurredAt: assistantEvent().message.timestamp,
			observedAt: 1_700_000_000_100,
			provider: 'anthropic',
			model: 'claude-sonnet-4-5-20260101'
		});
		expect(record).not.toBeNull();
		expect(record).toMatchObject({
			schema_version: 1,
			agent_type: 'pi',
			source_kind: 'assistant_message',
			workspace_path: '/tmp/project',
			session_key: usageSessionKey('session-1'),
			provider: 'anthropic',
			model: 'claude-sonnet-4-5-20260101',
			input_tokens: 1000,
			output_tokens: 200,
			cache_read_tokens: 500,
			cache_write_tokens: 100,
			reasoning_tokens: 50,
			cost_nano_usd: 15_000_000,
			cost_basis: 'catalog_estimate',
			request_count: 1
		});
		expect(usageRecordHasOnlyAllowedFields(record as Record<string, unknown>)).toBe(true);
		expect(JSON.stringify(record)).not.toContain('SECRET');

		const tool = buildUsageEvent({
			sessionId: 'session-1',
			workspacePath: '/tmp/project',
			sourceKind: 'tool_result',
			entryId: 'tool-entry',
			rawUsage: { input: 5, output: 1, cacheRead: 0, cacheWrite: 0, cost: { total: 0 } },
			occurredAt: 1_700_000_000_000,
			observedAt: 1_700_000_000_100
		});
		expect(tool?.request_count).toBe(0);
		expect(tool?.provider).toBeNull();
	});

	test('handles malformed tokens and unavailable/invalid cost truthfully', () => {
		const badTokens = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'e',
			rawUsage: { input: -1, output: 0, cacheRead: 0, cacheWrite: 0 },
			occurredAt: 1,
			observedAt: 2
		});
		expect(badTokens).toBeNull();
		const badCost = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'e',
			rawUsage: {
				input: 1,
				output: 1,
				cacheRead: 0,
				cacheWrite: 0,
				cost: { total: -5, totalFromProvider: true }
			},
			occurredAt: 1,
			observedAt: 2
		});
		expect(badCost?.cost_nano_usd).toBeNull();
		expect(badCost?.cost_basis).toBe('unavailable');
		const reported = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'e',
			rawUsage: {
				input: 1,
				output: 1,
				cacheRead: 0,
				cacheWrite: 0,
				cost: { total: 0.002, totalFromProvider: true }
			},
			occurredAt: 1,
			observedAt: 2
		});
		expect(reported?.cost_basis).toBe('provider_reported');
		expect(reported?.cost_nano_usd).toBe(2_000_000);
	});

	test('supports explicit restricted production group input mode', () => {
		const root = makeTempDir('group');
		const repo = makeChildDir(root, 'repo');
		const group = makeChildDir(root, 'group', 0o750);
		const gid = fs.statSync(group).gid;
		expect(
			resolveUsageDirectory(group, { repoRoot: repo, usageGroupGid: gid })
		).toBe(fs.realpathSync(group));
		expect(
			resolveUsageDirectory(group, { repoRoot: repo, usageGroupGid: gid + 1 })
		).toBeNull();
		const record = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'group-e',
			rawUsage: { input: 1, output: 2, cacheRead: 0, cacheWrite: 0 },
			occurredAt: 1000,
			observedAt: 1100
		});
		expect(record).not.toBeNull();
		expect(writeUsageEventFile(group, record as AiUsageEventRecord, { groupId: gid })).toBe(true);
		const stat = fs.statSync(path.join(group, usageFileName(record!.event_id)));
		expect(stat.mode & 0o777).toBe(0o640);
		expect(stat.gid).toBe(gid);
	});

	test('writes atomic owner-only files and bounds spool behavior', () => {
		const dir = makeTempDir('write');
		const record = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'e',
			rawUsage: { input: 1, output: 2, cacheRead: 3, cacheWrite: 4 },
			occurredAt: 1000,
			observedAt: 1100
		});
		expect(record).not.toBeNull();
		expect(writeUsageEventFile(dir, record as AiUsageEventRecord)).toBe(true);
		const filePath = path.join(dir, usageFileName(record!.event_id));
		expect(fs.statSync(filePath).mode & 0o777).toBe(0o600);
		// Existing key is idempotent and not overwritten.
		expect(writeUsageEventFile(dir, record as AiUsageEventRecord)).toBe(false);
		const many = writeUsageEventFile(dir, record as AiUsageEventRecord, { maxFiles: 1 });
		expect(many).toBe(false);
		// Max bytes skip oversized writes.
		const record2 = buildUsageEvent({
			sessionId: 's',
			workspacePath: '/tmp/w',
			sourceKind: 'assistant_message',
			entryId: 'e2',
			rawUsage: { input: 1, output: 2, cacheRead: 3, cacheWrite: 4 },
			occurredAt: 1000,
			observedAt: 1100
		});
		expect(writeUsageEventFile(dir, record2 as AiUsageEventRecord, { maxBytes: 10 })).toBe(false);
		expect(MAX_USAGE_SPOOL_FILES).toBeGreaterThan(100);
	});
});

describe('AI usage capture from verified Pi events', () => {
	test('extension is inert without usage opt-in and captures only allowlisted usage when enabled', () => {
		const root = makeTempDir('extension');
		const repo = makeChildDir(root, 'repo');
		const workspace = makeChildDir(root, 'workspace');
		const usageDir = makeChildDir(root, 'usage');
		const previousUsage = process.env.MOTO_AI_USAGE_DIR;
		const previousStatus = process.env.MOTO_AGENT_STATUS_DIR;
		const previousProjectRoots = process.env.MOTO_PROJECT_ROOTS;
		const originalCwd = process.cwd();
		try {
			delete process.env.MOTO_AI_USAGE_DIR;
			delete process.env.MOTO_AGENT_STATUS_DIR;
			const disabledHandlers = new Map<string, (event: unknown, ctx: unknown) => void>();
			const disabledPi = {
				on(event: string, handler: (event: unknown, ctx: unknown) => void) {
					disabledHandlers.set(event, handler);
				}
			};
			const ctx = {
				cwd: workspace,
				sessionManager: { getSessionId: () => 'session-1' }
			};
			motoAgentStatusExtension(disabledPi as never);
			disabledHandlers.get('session_start')?.({}, ctx);
			disabledHandlers.get('turn_end')?.(assistantEvent(), ctx);
			expect(readUsageRecords(usageDir)).toHaveLength(0);

			process.env.MOTO_AI_USAGE_DIR = usageDir;
			const handlers = new Map<string, (event: unknown, ctx: unknown) => void>();
			const pi = {
				on(event: string, handler: (event: unknown, ctx: unknown) => void) {
					handlers.set(event, handler);
				}
			};
			motoAgentStatusExtension(pi as never);
			handlers.get('session_start')?.({}, ctx);
			const toolResult = {
				role: 'toolResult',
				toolCallId: 'call-secret',
				toolName: 'bash',
				timestamp: 1_700_000_000_000,
				content: [{ type: 'text', text: 'SECRET_TOOL_OUTPUT' }],
				usage: { input: 10, output: 2, cacheRead: 0, cacheWrite: 0, cost: { total: 0 } }
			};
			const turn = {
				...assistantEvent('entry-a'),
				toolResults: [toolResult],
				toolResultEntryIds: ['tool-entry-a']
			};
			handlers.get('turn_end')?.(turn, ctx);
			handlers.get('turn_end')?.(turn, ctx); // duplicate is idempotent
			handlers.get('session_compact')?.(
				{
					compactionEntry: {
						id: 'compact-1',
						timestamp: '2024-01-01T00:00:00.000Z',
						usage: { input: 20, output: 5, cacheRead: 0, cacheWrite: 0, cost: { total: 0 } },
						summary: 'SECRET_SUMMARY'
					}
				},
				ctx
			);
			handlers.get('session_tree')?.(
				{
					summaryEntry: {
						id: 'branch-1',
						timestamp: '2024-01-01T00:00:00.000Z',
						usage: { input: 30, output: 6, cacheRead: 0, cacheWrite: 0, cost: { total: 0 } },
						summary: 'SECRET_BRANCH_SUMMARY'
					}
				},
				ctx
			);
			const records = readUsageRecords(usageDir);
			expect(records).toHaveLength(4);
			for (const record of records) {
				expect(usageRecordHasOnlyAllowedFields(record as Record<string, unknown>)).toBe(true);
				expect(JSON.stringify(record)).not.toContain('SECRET');
				expect(JSON.stringify(record)).not.toContain('call-secret');
				expect(JSON.stringify(record)).not.toContain('bash');
			}
			expect(records.find((r) => r.source_kind === 'assistant_message')).toMatchObject({
				provider: 'anthropic',
				model: 'claude-sonnet-4-5-20260101',
				input_tokens: 1000,
				output_tokens: 200,
				cache_read_tokens: 500,
				cache_write_tokens: 100,
				request_count: 1
			});
			expect(records.find((r) => r.source_kind === 'tool_result')).toMatchObject({
				provider: null,
				model: null,
				request_count: 0
			});
			expect(records.find((r) => r.source_kind === 'compaction_summary')?.request_count).toBe(1);
			expect(records.find((r) => r.source_kind === 'branch_summary')?.request_count).toBe(1);
			// No lifecycle status file was created when status dir is unset.
			expect(fs.readdirSync(root).filter((name) => name.startsWith('usage-'))).toHaveLength(0);
		} finally {
			if (previousUsage === undefined) delete process.env.MOTO_AI_USAGE_DIR;
			else process.env.MOTO_AI_USAGE_DIR = previousUsage;
			if (previousStatus === undefined) delete process.env.MOTO_AGENT_STATUS_DIR;
			else process.env.MOTO_AGENT_STATUS_DIR = previousStatus;
			if (previousProjectRoots === undefined) delete process.env.MOTO_PROJECT_ROOTS;
			else process.env.MOTO_PROJECT_ROOTS = previousProjectRoots;
			expect(originalCwd).toBeDefined();
		}
	});

	test('controller skips mismatched tool ids and malformed usage without crashing', () => {
		const dir = makeTempDir('controller');
		const controller = new UsageController({
			usageDir: dir,
			sessionId: 's',
			workspacePath: '/tmp/w',
			now: () => 1_700_000_000_200
		});
		controller.captureTurnEnd({
			...assistantEvent('entry-mismatch'),
			toolResults: [{ role: 'toolResult', usage: { input: 1, output: 0, cacheRead: 0, cacheWrite: 0 }, timestamp: 1 }],
			toolResultEntryIds: []
		});
		expect(readUsageRecords(dir)).toHaveLength(1);
		controller.captureTurnEnd({
			messageEntryId: 'bad',
			message: { role: 'assistant', timestamp: 1, usage: { input: 'bad' } }
		});
		expect(readUsageRecords(dir)).toHaveLength(1);
	});
});

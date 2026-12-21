import { describe, expect, test } from 'bun:test';
import fs from 'node:fs';
import path from 'node:path';
import {
	agentsHref,
	defaultAgentFilters,
	defaultAgentSort,
	defaultWorktreeFilters,
	defaultWorktreeSort,
	filterAgents,
	filterWorktrees,
	lifecycleLabel,
	lifecycleReasonText,
	parseAgentDeepLink,
	parseTaskDeepLink,
	parseWorktreeDeepLink,
	parseWorkspaceLifecycleResponse,
	searchAgents,
	searchWorktrees,
	sortAgents,
	sortWorktrees,
	summarizeAgents,
	summarizeWorktrees,
	tasksHref,
	worktreesHref,
	type AgentLifecycleAssessment,
	type LifecycleReasonCode,
	type WorktreeLifecycleAssessment
} from '../web/src/lib/lifecycle';

function fixture() {
	return {
		generated_at_unix_ms: 1_800_000_000_000,
		context: {
			projects: {
				freshness: 'fresh',
				snapshot_age_seconds: 1,
				connected: true,
				last_error: null,
				environment: 'host',
				collected_at_unix_ms: 1_799_999_999_000,
				truncated: false,
				workspace_metadata: null
			},
			agents: {
				freshness: 'fresh',
				snapshot_age_seconds: 1,
				connected: true,
				last_error: null,
				environment: 'host',
				collected_at_unix_ms: 1_799_999_999_000,
				truncated: false,
				workspace_metadata: null,
				integrations: [{ kind: 'pi_project_status_bridge', status: 'active' }],
				stale_after_seconds: 30
			},
			tasks: { availability: 'available', reason: null, truncated: false }
		},
		worktrees: [
			{
				kind: 'linked_worktree',
				project_name: 'demo',
				project_path: '/tmp/demo',
				worktree_path: '/tmp/demo worktree',
				branch: 'feature',
				detached_head: false,
				head_commit: '0123456789abcdef0123456789abcdef01234567',
				working_tree: {
					clean: true,
					staged: 0,
					unstaged: 0,
					untracked: 0,
					conflicted: 0,
					has_conflicts: false
				},
				environment: 'host',
				lifecycle: {
					integration_branch: 'develop',
					integration_branch_source: 'workmux_base_branch',
					integration_branch_reason: null,
					merge_state: 'merged',
					merge_reason: null,
					unpushed_state: 'none',
					unpushed_commits: null,
					unpushed_commits_truncated: false,
					upstream_ref: 'refs/remotes/origin/feature',
					unpushed_reason: null,
					last_observed_activity_unix_ms: 1_799_999_000_000,
					activity_reason: null
				},
				git_state: 'clean',
				merge_state: 'merged',
				unpushed_state: 'none',
				activity_state: 'inactive',
				activity_reasons: [
					{ code: 'inactive_beyond_window', message: 'No recent activity signal' }
				],
				cleanup: {
					state: 'ready',
					reasons: [
						{
							code: 'read_only_cleanup_candidate',
							message: 'Read-only candidate; no cleanup action is available'
						}
					]
				},
				associated_tasks: [],
				associated_agents: []
			}
		],
		agents: [
			{
				agent_type: 'pi',
				session_id: 'session-1',
				reported_state: 'idle',
				state: 'idle',
				status_updated_at_unix_ms: 1_799_999_999_000,
				heartbeat_unix_ms: 1_799_999_999_000,
				workspace: {
					workspace_path: '/tmp/demo worktree',
					match_kind: 'worktree',
					project_name: 'demo',
					project_path: '/tmp/demo',
					worktree_path: '/tmp/demo worktree',
					branch: 'feature'
				},
				cleanup: {
					blocks_cleanup: true,
					reason: 'Idle agent is not safe to terminate and blocks cleanup'
				}
			}
		]
	};
}

describe('strict workspace lifecycle parsing', () => {
	test('accepts a valid response and preserves provenance and task/agent context', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture());
		expect(parsed?.worktrees).toHaveLength(1);
		expect(parsed?.worktrees[0].lifecycle?.integration_branch).toBe('develop');
		expect(parsed?.context.projects.environment).toBe('host');
		expect(parsed?.agents[0].state).toBe('idle');
		expect(parsed?.agents[0].cleanup.reason).toContain('not safe to terminate');
	});

	test('rejects invalid enums, unknown fields, refs, reasons, counts, timestamps, and nesting', () => {
		expect(parseWorkspaceLifecycleResponse(null)).toBeNull();
		expect(parseWorkspaceLifecycleResponse({})).toBeNull();
		expect(parseWorkspaceLifecycleResponse({ ...fixture(), unexpected: true })).toBeNull();
		for (const mutate of [
			(body: ReturnType<typeof fixture>) => {
				body.worktrees[0].git_state = 'bogus';
			},
			(body: ReturnType<typeof fixture>) => {
				body.worktrees[0].lifecycle.integration_branch = 'bad branch';
			},
			(body: ReturnType<typeof fixture>) => {
				body.worktrees[0].lifecycle.merge_reason = 'bad\nreason';
			},
			(body: ReturnType<typeof fixture>) => {
				body.worktrees[0].lifecycle.unpushed_state = 'some';
			},
			(body: ReturnType<typeof fixture>) => {
				body.worktrees[0].lifecycle.last_observed_activity_unix_ms = 0;
			},
			(body: ReturnType<typeof fixture>) => {
				body.context.agents.integrations[0].status = 'bogus';
			}
		]) {
			const body = fixture();
			mutate(body);
			expect(parseWorkspaceLifecycleResponse(body)).toBeNull();
		}
	});

	test('parses every lifecycle classification and rejects malformed reasons', () => {
		const classifications = [
			['clean', 'merged', 'none', 'active', 'ready'],
			['dirty', 'unmerged', 'some', 'inactive', 'blocked'],
			['conflicted', 'unknown', 'unknown', 'potentially_abandoned', 'unknown'],
			['unknown', 'unknown', 'unknown', 'unknown', 'not_applicable']
		];
		for (const [git, merge, unpushed, activity, cleanup] of classifications) {
			const body = fixture();
			Object.assign(body.worktrees[0], {
				git_state: git,
				merge_state: merge,
				unpushed_state: unpushed,
				activity_state: activity
			});
			body.worktrees[0].cleanup.state = cleanup;
			expect(parseWorkspaceLifecycleResponse(body)).not.toBeNull();
		}
		const body = fixture();
		body.worktrees[0].cleanup.reasons[0].code = 'not_a_reason' as LifecycleReasonCode;
		expect(parseWorkspaceLifecycleResponse(body)).toBeNull();
	});
});

describe('lifecycle filters labels and safe deep links', () => {
	test('filters by every worktree dimension and exact canonical targets', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const base = parsed.worktrees[0];
		const other: WorktreeLifecycleAssessment = {
			...base,
			worktree_path: '/tmp/other',
			git_state: 'conflicted',
			merge_state: 'unmerged',
			unpushed_state: 'some',
			activity_state: 'potentially_abandoned',
			cleanup: { ...base.cleanup, state: 'blocked' }
		};
		const all = [base, other];
		expect(filterWorktrees(all, { ...defaultWorktreeFilters(), git: 'clean' })).toEqual([base]);
		expect(filterWorktrees(all, { ...defaultWorktreeFilters(), merge: 'unmerged' })).toEqual([
			other
		]);
		expect(filterWorktrees(all, { ...defaultWorktreeFilters(), unpushed: 'some' })).toEqual([
			other
		]);
		expect(
			filterWorktrees(all, {
				...defaultWorktreeFilters(),
				activity: 'potentially_abandoned'
			})
		).toEqual([other]);
		expect(filterWorktrees(all, { ...defaultWorktreeFilters(), cleanup: 'ready' })).toEqual([
			base
		]);
		expect(
			filterWorktrees(all, {
				...defaultWorktreeFilters(),
				worktree: '/tmp/not-discovered'
			})
		).toEqual([]);
		expect(
			filterWorktrees(all, { ...defaultWorktreeFilters(), project: '/tmp/demo' })
		).toEqual([base, other]);
	});

	test('filters agent states, canonical association, and unassociated records', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const idle = parsed.agents[0];
		const unmatched = {
			...idle,
			session_id: 'other',
			state: 'unknown' as const,
			workspace: { ...idle.workspace, workspace_path: '/tmp/unmatched', match_kind: 'unmatched' as const }
		};
		const all = [idle, unmatched];
		expect(filterAgents(all, { ...defaultAgentFilters(), lifecycle: 'idle' })).toEqual([idle]);
		expect(filterAgents(all, { ...defaultAgentFilters(), lifecycle: 'unknown' })).toEqual([
			unmatched
		]);
		expect(filterAgents(all, { ...defaultAgentFilters(), association: 'associated' })).toEqual([
			idle
		]);
		expect(filterAgents(all, { ...defaultAgentFilters(), association: 'unassociated' })).toEqual([
			unmatched
		]);
		expect(
			filterAgents(all, { ...defaultAgentFilters(), workspace: '/tmp/not-discovered' })
		).toEqual([]);
	});

	test('encodes and validates read-only deep links without fabricating results', () => {
		const worktreeLink = worktreesHref({
			worktree: '/tmp/demo worktree',
			project: '/tmp/demo',
			lifecycle: 'ready'
		});
		expect(worktreeLink).toBe(
			'/worktrees?worktree=%2Ftmp%2Fdemo+worktree&project=%2Ftmp%2Fdemo&lifecycle=ready'
		);
		expect(parseWorktreeDeepLink(worktreeLink.slice('/worktrees'.length))).toEqual({
			worktree: '/tmp/demo worktree',
			project: '/tmp/demo',
			cleanup: 'ready',
			invalid: false
		});
		expect(
			parseAgentDeepLink(
				agentsHref({ workspace: '/tmp/demo worktree', lifecycle: 'idle' }).slice('/agents'.length)
			)
		).toEqual({ workspace: '/tmp/demo worktree', lifecycle: 'idle', association: '', invalid: false });
		expect(parseTaskDeepLink(tasksHref({ worktree: '/tmp/demo worktree' }).slice('/tasks'.length))).toEqual({
			worktree: '/tmp/demo worktree',
			project: '',
			invalid: false
		});
		expect(parseWorktreeDeepLink('?lifecycle=bogus').invalid).toBeTrue();
		expect(parseWorktreeDeepLink('?worktree=%ZZ').invalid).toBeTrue();
		expect(parseWorktreeDeepLink('?worktree=%2Ftmp%2Fa&worktree=%2Ftmp%2Fb').invalid).toBeTrue();
		expect(parseAgentDeepLink('?lifecycle=working&lifecycle=idle').invalid).toBeTrue();
		expect(parseAgentDeepLink('?association=somewhere').invalid).toBeTrue();
		expect(parseTaskDeepLink('?project=%2Ftmp%2Fa%00b').invalid).toBeTrue();
		expect(parseTaskDeepLink('?unknown=ignored&project=%2Ftmp%2Fdemo')).toEqual({
			worktree: '',
			project: '/tmp/demo',
			invalid: false
		});
	});

	test('labels states reasons and idle cleanup impact explicitly', () => {
		expect(lifecycleLabel('potentially_abandoned')).toBe('Potentially abandoned');
		expect(lifecycleLabel('ready')).toContain('Read-only');
		expect(lifecycleReasonText({ code: 'idle_agent', message: 'Manual review required' })).toContain(
			'Idle agent blocks cleanup'
		);
	});
});

describe('lifecycle table search sorting and summary helpers', () => {
	test('searches worktrees across canonical paths states reasons associations and tasks', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const ready = parsed.worktrees[0];
		const dirty: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'alpha',
			project_path: '/tmp/alpha',
			worktree_path: '/tmp/alpha-wt',
			branch: 'feature-alpha',
			git_state: 'dirty',
			merge_state: 'unmerged',
			unpushed_state: 'some',
			activity_state: 'active',
			working_tree: { ...ready.working_tree, clean: false, unstaged: 1, untracked: 1 },
			lifecycle: { ...ready.lifecycle!, unpushed_commits: 2, integration_branch: 'develop' },
			cleanup: {
				state: 'blocked',
				reasons: [{ code: 'idle_agent', message: 'Idle agent blocks cleanup' }]
			},
			associated_agents: ['pi:session-1'],
			associated_tasks: [{ id: 'task-abc', status: 'in_progress', archived: false }]
		};
		const conflicted: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'zeta',
			project_path: '/tmp/zeta',
			worktree_path: '/tmp/zeta-wt',
			branch: 'feature-zeta',
			git_state: 'conflicted',
			merge_state: 'unknown',
			activity_state: 'potentially_abandoned',
			working_tree: {
				...ready.working_tree,
				clean: false,
				has_conflicts: true,
				conflicted: 1
			},
			cleanup: {
				state: 'blocked',
				reasons: [{ code: 'merge_conflicts', message: 'Conflicts' }]
			}
		};
		const unknown: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'beta',
			project_path: '/tmp/beta',
			worktree_path: '/tmp/beta-wt',
			branch: 'feature-beta',
			lifecycle: { ...ready.lifecycle!, last_observed_activity_unix_ms: 1_800_000_000_000 },
			cleanup: {
				state: 'unknown',
				reasons: [{ code: 'merge_status_unknown', message: 'Missing ref' }]
			}
		};
		const all = [ready, dirty, conflicted, unknown];

		expect(searchWorktrees(all, 'alpha')).toEqual([dirty]);
		expect(searchWorktrees(all, 'task-abc')).toEqual([dirty]);
		expect(searchWorktrees(all, 'pi:session-1')).toEqual([dirty]);
		expect(searchWorktrees(all, 'idle agent')).toEqual([dirty]);
		expect(searchWorktrees(all, 'missing ref')).toEqual([unknown]);
		expect(searchWorktrees(all, '   ')).toHaveLength(4);
	});

	test('sorts worktrees deterministically by lifecycle state, project, and activity', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const ready = parsed.worktrees[0];
		const dirty: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'alpha',
			worktree_path: '/tmp/alpha-wt',
			git_state: 'dirty',
			merge_state: 'unmerged',
			unpushed_state: 'some',
			activity_state: 'active',
			cleanup: { state: 'blocked', reasons: [] }
		};
		const conflicted: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'zeta',
			worktree_path: '/tmp/zeta-wt',
			git_state: 'conflicted',
			merge_state: 'unknown',
			activity_state: 'potentially_abandoned',
			cleanup: { state: 'blocked', reasons: [] }
		};
		const unknown: WorktreeLifecycleAssessment = {
			...ready,
			project_name: 'beta',
			worktree_path: '/tmp/beta-wt',
			lifecycle: { ...ready.lifecycle!, last_observed_activity_unix_ms: 1_800_000_000_000 },
			cleanup: { state: 'unknown', reasons: [] }
		};
		const all = [ready, dirty, conflicted, unknown];

		expect(sortWorktrees(all, defaultWorktreeSort()).map((worktree) => worktree.cleanup.state)).toEqual([
			'ready',
			'blocked',
			'blocked',
			'unknown'
		]);
		expect(
			sortWorktrees(all, { field: 'cleanup', direction: 'desc' }).map(
				(worktree) => worktree.cleanup.state
			)
		).toEqual(['unknown', 'blocked', 'blocked', 'ready']);
		expect(
			sortWorktrees(all, { field: 'project', direction: 'asc' }).map(
				(worktree) => worktree.project_name
			)
		).toEqual(['alpha', 'beta', 'demo', 'zeta']);
		expect(
			sortWorktrees(all, { field: 'activityAt', direction: 'desc' }).map(
				(worktree) => worktree.project_name
			)
		).toEqual(['beta', 'alpha', 'demo', 'zeta']);
	});

	test('summarizes worktree readiness and key Git lifecycle counts', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const ready = parsed.worktrees[0];
		const dirty: WorktreeLifecycleAssessment = {
			...ready,
			git_state: 'dirty',
			merge_state: 'unmerged',
			unpushed_state: 'some',
			activity_state: 'active',
			cleanup: { state: 'blocked', reasons: [] }
		};
		const conflicted: WorktreeLifecycleAssessment = {
			...ready,
			git_state: 'conflicted',
			activity_state: 'potentially_abandoned',
			cleanup: { state: 'blocked', reasons: [] }
		};
		const unknown: WorktreeLifecycleAssessment = {
			...ready,
			cleanup: { state: 'unknown', reasons: [] }
		};
		expect(summarizeWorktrees([ready, dirty, conflicted, unknown])).toEqual({
			total: 4,
			ready: 1,
			blocked: 2,
			unknown: 1,
			notApplicable: 0,
			dirty: 1,
			conflicted: 1,
			unpushed: 1,
			active: 1
		});
	});

	test('searches sorts and summarizes agents across states associations and cleanup impact', () => {
		const parsed = parseWorkspaceLifecycleResponse(fixture())!;
		const idle = parsed.agents[0];
		const unknown: AgentLifecycleAssessment = {
			...idle,
			session_id: 'session-unknown',
			state: 'unknown',
			reported_state: 'unknown',
			cleanup: { blocks_cleanup: true, reason: 'Unknown agent state is unverifiable' },
			workspace: {
				...idle.workspace,
				workspace_path: '/tmp/unmatched',
				match_kind: 'unmatched',
				project_name: null,
				project_path: null,
				worktree_path: null,
				branch: null
			},
			heartbeat_unix_ms: 1_800_000_000_000
		};
		const completed: AgentLifecycleAssessment = {
			...idle,
			session_id: 'session-done',
			state: 'completed',
			reported_state: 'completed',
			cleanup: { blocks_cleanup: false, reason: null },
			heartbeat_unix_ms: 1_799_999_999_500
		};
		const all = [idle, unknown, completed];

		expect(searchAgents(all, 'session-1')).toEqual([idle]);
		expect(searchAgents(all, 'unassociated')).toEqual([unknown]);
		expect(searchAgents(all, 'not safe to terminate')).toEqual([idle]);
		expect(searchAgents(all, 'unverifiable')).toEqual([unknown]);
		expect(sortAgents(all, defaultAgentSort()).map((agent) => agent.state)).toEqual([
			'idle',
			'unknown',
			'completed'
		]);
		expect(
			sortAgents(all, { field: 'heartbeat', direction: 'desc' }).map(
				(agent) => agent.session_id
			)
		).toEqual(['session-unknown', 'session-done', 'session-1']);
		expect(
			sortAgents(all, { field: 'cleanup', direction: 'asc' }).map((agent) => agent.state)
		).toEqual(['idle', 'unknown', 'completed']);
		expect(summarizeAgents(all)).toEqual({
			total: 3,
			working: 0,
			idle: 1,
			waiting: 0,
			completed: 1,
			error: 0,
			stale: 0,
			unknown: 1,
			blocking: 2,
			unassociated: 1
		});
	});
});

describe('Worktrees lifecycle view', () => {
	const source = fs.readFileSync(
		path.resolve(import.meta.dir, '../web/src/routes/worktrees/+page.svelte'),
		'utf8'
	);

	test('renders lifecycle classifications reasons blockers associations and every filter', () => {
		for (const expected of [
			'lifecycle.status',
			'filterWorktrees',
			'Filter worktrees by Git state',
			'Filter worktrees by merge state',
			'Filter worktrees by unpushed state',
			'Filter worktrees by activity',
			'Filter worktrees by cleanup readiness',
			'Cleanup readiness and blockers (read-only)',
			'lifecycleReasonText',
			'integration_branch_source',
			'last_observed_activity_unix_ms',
			'associated_tasks',
			'associated_agents',
			'agentsHref',
			'tasksHref',
			'No worktrees match lifecycle filters',
			'Clear lifecycle filters'
		]) {
			expect(source).toContain(expected);
		}
	});

	test('uses a compact sortable searchable table with expandable keyboard-accessible details', () => {
		for (const expected of [
			'<table',
			'role="region"',
			'overflow-x-auto',
			'aria-sort={ariaSort(',
			'scope="col"',
			'type="button"',
			'aria-expanded={expandedNow}',
			'aria-controls={detailsId}',
			'summarizeWorktrees',
			'searchWorktrees',
			'sortWorktrees',
			'Worktree summary counts',
			'Search worktrees',
			'Expand visible rows',
			'hidden px-2 py-2 md:table-cell',
			'hidden px-2 py-2 lg:table-cell'
		]) {
			expect(source).toContain(expected);
		}
		expect(source).not.toContain('tabindex="0"');
	});

	test('preserves base metadata and degraded provenance states without mutation controls', () => {
		for (const expected of [
			'Lifecycle assessment unavailable',
			'Existing project/worktree metadata remains visible below',
			'lifecycleContextWarnings',
			'Container provenance',
			'Collector disconnected',
			'Stale worktree metadata',
			'partial or truncated',
			'parseWorktreeDeepLink',
			'Invalid or unsupported lifecycle query parameters'
		]) {
			expect(source).toContain(expected);
		}
		for (const forbidden of [
			'Delete worktree',
			'Remove worktree',
			'Cleanup now',
			'Terminate agent',
			'Merge branch',
			'Checkout branch',
			'deleteWorktree(',
			'removeWorktree(',
			'terminateAgent(',
			"method: 'POST'",
			"method: 'DELETE'"
		]) {
			expect(source).not.toContain(forbidden);
		}
	});
});

describe('Agents lifecycle view', () => {
	const source = fs.readFileSync(
		path.resolve(import.meta.dir, '../web/src/routes/agents/+page.svelte'),
		'utf8'
	);

	test('renders and filters every agent lifecycle state and canonical association', () => {
		for (const expected of [
			'lifecycle.status',
			'filterAgents',
			'AGENT_LIFECYCLE_STATES',
			'Filter agents by lifecycle state',
			'Filter agents by workspace association',
			'No agents match lifecycle filters',
			'Clear lifecycle filters',
			'workspaceMatchLabel',
			'Unassociated',
			'agent.workspace.workspace_path',
			'worktreesHref',
			'tasksHref',
			'parseAgentDeepLink'
		]) {
			expect(source).toContain(expected);
		}
		for (const state of ['working', 'idle', 'waiting', 'completed', 'error', 'stale']) {
			expect(source).toContain(`'${state}'`);
		}
		expect(source).toContain("return 'Unknown'");
	});

	test('uses a compact sortable searchable table with expandable keyboard-accessible details', () => {
		for (const expected of [
			'<table',
			'role="region"',
			'overflow-x-auto',
			'aria-sort={ariaSort(',
			'scope="col"',
			'type="button"',
			'aria-expanded={expandedNow}',
			'aria-controls={detailsId}',
			'summarizeAgents',
			'searchAgents',
			'sortAgents',
			'Agent summary counts',
			'Search agents',
			'Expand visible rows',
			'<details',
			'Monitoring integrations',
			'hidden px-2 py-2 md:table-cell'
		]) {
			expect(source).toContain(expected);
		}
		expect(source).not.toContain('tabindex="0"');
	});

	test('shows idle not-safe and unverifiable cleanup impact with degraded fallback and no agent controls', () => {
		for (const expected of [
			'Idle — not safe to terminate',
			'Blocks cleanup; manual review required',
			'Cleanup impact unavailable',
			'Idle, stale, and unknown agents are never assumed safe to terminate',
			'Lifecycle assessment unavailable',
			'lifecycleContextWarnings',
			'Container provenance',
			'Stale agent snapshot',
			'Agent results were truncated',
			'Monitoring integrations'
		]) {
			expect(source).toContain(expected);
		}
		for (const forbidden of [
			'Terminate agent',
			'Message agent',
			'Assign agent',
			'Stop agent',
			'terminateAgent(',
			'messageAgent(',
			'assignAgent(',
			"method: 'POST'",
			"method: 'DELETE'"
		]) {
			expect(source).not.toContain(forbidden);
		}
	});
});

describe('lifecycle deep-link targets and design consistency', () => {
	const tasks = fs.readFileSync(
		path.resolve(import.meta.dir, '../web/src/routes/tasks/+page.svelte'),
		'utf8'
	);
	const worktrees = fs.readFileSync(
		path.resolve(import.meta.dir, '../web/src/routes/worktrees/+page.svelte'),
		'utf8'
	);
	const agents = fs.readFileSync(
		path.resolve(import.meta.dir, '../web/src/routes/agents/+page.svelte'),
		'utf8'
	);

	test('Tasks loads safe query filters and gives unknown-target and reset states', () => {
		for (const expected of [
			'parseTaskDeepLink',
			'page.url.search',
			'deepLink.project',
			'deepLink.worktree',
			'unknownDeepLinkTarget',
			'not present in the current published snapshot',
			'no matching path is guessed or fabricated',
			'Invalid or unsupported task deep-link parameters',
			'Clear filters',
			'No tasks match filters'
		]) {
			expect(tasks).toContain(expected);
		}
	});

	test('all lifecycle pages retain compact themed accessible components and no identity controls', () => {
		for (const source of [worktrees, agents]) {
			expect(source).toContain('#lib/components/ui/card');
			expect(source).toContain('#lib/components/ui/badge');
			expect(source).toContain('#lib/components/ui/button');
			expect(source).toContain('aria-label');
			expect(source).toContain('dark:');
			expect(source).toContain('grid');
			expect(source).toContain('text-muted-foreground');
			expect(source).not.toContain('theme-switcher');
			expect(source).not.toContain('Login');
			expect(source).not.toContain('Sign in');
			expect(source).not.toContain('User profile');
		}
		expect(worktrees).toContain('sm:grid-cols-2 lg:grid-cols-5');
		expect(agents).toContain('sm:grid-cols-2 lg:grid-cols-3');
	});
});

describe('lifecycle UI request boundary', () => {
	test('store is GET-only with strict parsing timeout abort polling and retry refresh', () => {
		const source = fs.readFileSync(
			path.resolve(import.meta.dir, '../web/src/lib/lifecycle.svelte.ts'),
			'utf8'
		);
		expect(source).toContain('/api/workspace-lifecycle');
		expect(source).toContain("method: 'GET'");
		expect(source).toContain('AbortController');
		expect(source).toContain('setTimeout');
		expect(source).toContain('setInterval');
		expect(source).toContain('parseWorkspaceLifecycleResponse');
		expect(source).toContain('controller?.abort()');
		for (const forbidden of ["method: 'POST'", "method: 'PATCH'", "method: 'DELETE'", 'createTask', 'terminateAgent']) {
			expect(source).not.toContain(forbidden);
		}
	});
});

import { describe, expect, test } from 'bun:test';
import fs from 'node:fs';
import path from 'node:path';
import {
	parseWorkspaceMetadata,
	workspaceDomainState,
	workspaceStateLabel,
	workspaceStateMessage,
	workspaceUiState,
	type WorkspaceMetadataStatus
} from '../web/src/lib/workspace-metadata';

function metadata(overrides: Partial<WorkspaceMetadataStatus> = {}): WorkspaceMetadataStatus {
	return {
		source: 'bridge',
		freshness: 'fresh',
		published_at_unix_ms: 1_000,
		snapshot_age_seconds: 1,
		sequence: 1,
		publisher_version: '0.1.0',
		partial: false,
		truncated: false,
		error: null,
		domains: [
			{ domain: 'projects', status: 'available', truncated: false, error: null },
			{ domain: 'openspec', status: 'available', truncated: false, error: null },
			{ domain: 'agents', status: 'available', truncated: false, error: null }
		],
		...overrides
	};
}

describe('workspace metadata state parsing and truthfulness', () => {
	test('parses valid metadata and rejects malformed shapes', () => {
		const valid = metadata();
		expect(parseWorkspaceMetadata(valid)).toEqual(valid);
		expect(parseWorkspaceMetadata(undefined)).toBeNull();
		expect(parseWorkspaceMetadata({})).toBeNull();
		expect(parseWorkspaceMetadata({ ...valid, source: 'bogus' })).toBeNull();
		expect(parseWorkspaceMetadata({ ...valid, domains: [{ domain: 'bad' }] })).toBeNull();
		expect(parseWorkspaceMetadata({ ...valid, freshness: 'weird' })).toBeNull();
	});

	test('distinguishes disabled, unavailable, stale, partial, empty, available and legacy', () => {
		expect(workspaceUiState(undefined, false, 0)).toBe('unavailable');
		expect(workspaceUiState(undefined, true, 2)).toBe('legacy');
		expect(workspaceUiState(metadata({ source: 'disabled' }), false, 0)).toBe('disabled');
		expect(workspaceUiState(metadata({ freshness: 'unavailable', error: 'bad' }), false, 0)).toBe(
			'unavailable'
		);
		expect(workspaceUiState(metadata({ freshness: 'stale', snapshot_age_seconds: 90 }), true, 2)).toBe(
			'stale'
		);
		expect(workspaceUiState(metadata({ partial: true }), true, 2)).toBe('partial');
		expect(workspaceUiState(metadata(), true, 0)).toBe('empty');
		expect(workspaceUiState(metadata(), true, 2)).toBe('available');
		expect(
			workspaceUiState(
				metadata({
					domains: [
						{ domain: 'projects', status: 'available', truncated: false, error: null },
						{ domain: 'openspec', status: 'partial', truncated: true, error: null },
						{ domain: 'agents', status: 'partial', truncated: false, error: 'Pi bridge disabled' }
					],
					partial: true
				}),
				true,
				2,
				false,
				'projects'
			)
		).toBe('available');
		expect(
			workspaceUiState(
				metadata({
					domains: [
						{ domain: 'projects', status: 'available', truncated: false, error: null },
						{ domain: 'openspec', status: 'partial', truncated: true, error: null },
						{ domain: 'agents', status: 'partial', truncated: false, error: 'Pi bridge disabled' }
					],
					partial: true
				}),
				true,
				0,
				false,
				'agents'
			)
		).toBe('partial');
	});

	test('labels and reasons explain non-reporting instead of zero activity', () => {
		expect(workspaceStateLabel('disabled')).toContain('disabled');
		expect(workspaceStateLabel('unavailable')).toContain('unavailable');
		expect(workspaceStateLabel('stale')).toBe('Stale');
		expect(workspaceStateLabel('partial')).toBe('Partial');
		expect(workspaceStateMessage('disabled', metadata({ source: 'disabled' }))).toContain(
			'not configured'
		);
		expect(
			workspaceStateMessage('unavailable', metadata({ freshness: 'unavailable', error: 'unsafe' }))
		).toContain('unsafe');
		expect(workspaceStateMessage('stale', metadata({ freshness: 'stale' }))).toContain('stale');
		expect(workspaceDomainState(metadata(), 'agents')?.status).toBe('available');
	});
});

describe('workspace pages use real published data and states', () => {
	const repoRoot = path.resolve(import.meta.dir, '..');

	test('Worktrees page renders projects API linked worktrees with no placeholder demo data', () => {
		const source = fs.readFileSync(path.join(repoRoot, 'web/src/routes/worktrees/+page.svelte'), 'utf8');
		expect(source).toContain("import { projects");
		expect(source).toContain('project.worktrees');
		expect(source).toContain('workspaceState');
		expect(source).not.toContain('SectionPlaceholder');
		expect(source).not.toContain('Demo:');
		expect(source).not.toContain('Placeholder count');
	});

	test('Projects, Agents, OpenSpec, and Overview display publisher state distinctions', () => {
		const files = [
			'web/src/routes/projects/+page.svelte',
			'web/src/routes/agents/+page.svelte',
			'web/src/routes/openspec/+page.svelte',
			'web/src/lib/dashboard.ts'
		];
		for (const file of files) {
			const source = fs.readFileSync(path.join(repoRoot, file), 'utf8');
			expect(source).toMatch(/workspace(UiState|StateMessage|DomainState|_metadata)/);
		}
		const agents = fs.readFileSync(path.join(repoRoot, 'web/src/routes/agents/+page.svelte'), 'utf8');
		expect(agents).toContain('not claimed to have zero agents');
		const projects = fs.readFileSync(path.join(repoRoot, 'web/src/routes/projects/+page.svelte'), 'utf8');
		expect(projects).not.toContain('Demo data');
	});
});

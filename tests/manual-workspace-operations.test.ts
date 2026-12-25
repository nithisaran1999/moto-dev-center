import { describe, expect, test } from 'bun:test';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dir, '..');

function read(relativePath: string): string {
	return fs.readFileSync(path.join(root, relativePath), 'utf8');
}

function walk(relativeDir: string): string[] {
	const directory = path.join(root, relativeDir);
	if (!fs.existsSync(directory)) return [];
	const files: string[] = [];
	for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
		const relative = path.join(relativeDir, entry.name);
		if (entry.isDirectory()) files.push(...walk(relative));
		else files.push(relative);
	}
	return files;
}

describe('manual workspace operations architecture audit', () => {
	test('Dashboard shows manual operator guidance with no executable controls', () => {
		const guidance = read('web/src/lib/components/manual-workspace-guidance.svelte');
		expect(guidance).toContain('Manual workspace creation (operator CLI)');
		expect(guidance).toContain('Read-only Dashboard guidance: run preview and confirmed create yourself');
		expect(guidance).toContain('/opt/moto-dev-center/current/bin/moto-workspace-operator preview');
		expect(guidance).toContain('/opt/moto-dev-center/current/bin/moto-workspace-operator create');
		expect(guidance).toContain('--expected-fingerprint');
		expect(guidance).toContain('--confirm');
		expect(guidance).toContain('No sudo, service accounts, ACL changes, chown');
		expect(guidance).toContain('Cleanup execution');
		expect(guidance).toContain('deferred future work');
		expect(guidance).toContain('not assumed to');
		// Compact native disclosure, collapsed by default (no open attribute).
		expect(guidance).toMatch(/<details\b/);
		expect(guidance).toMatch(/<details\b[^>]*data-testid="manual-workspace-guidance"/);
		expect(guidance).toMatch(/<details\b[^>]*>/);
		expect(guidance.match(/<details\b[^>]*>/)?.[0]).not.toMatch(/\bopen\b/);
		expect(guidance).toMatch(/<summary\b/);
		const detailsOpen = guidance.indexOf('<details');
		const previewCommand = guidance.indexOf('/opt/moto-dev-center/current/bin/moto-workspace-operator preview');
		const createCommand = guidance.indexOf('/opt/moto-dev-center/current/bin/moto-workspace-operator create');
		const detailsClose = guidance.lastIndexOf('</details>');
		expect(detailsOpen).toBeGreaterThanOrEqual(0);
		expect(previewCommand).toBeGreaterThan(detailsOpen);
		expect(createCommand).toBeGreaterThan(previewCommand);
		expect(detailsClose).toBeGreaterThan(createCommand);
		// Static guidance only: no forms, buttons, handlers, fetch, or execution paths.
		expect(guidance).not.toMatch(/<(Button|form|input|textarea|select)\b/);
		expect(guidance).not.toMatch(/\bonclick=|\bon:click=|fetch\(|requestJson|operations/);

		for (const page of ['projects', 'worktrees']) {
			const source = read(`web/src/routes/${page}/+page.svelte`);
			expect(source).toContain('ManualWorkspaceGuidance');
			expect(source).toContain('<ManualWorkspaceGuidance />');
			const guidanceIndex = source.indexOf('<ManualWorkspaceGuidance />');
			// Prioritize discovery/tables: guidance follows the primary content.
			if (page === 'projects') {
				expect(guidanceIndex).toBeGreaterThan(source.indexOf('snapshot.projects as project'));
			} else {
				expect(guidanceIndex).toBeGreaterThan(
					source.indexOf('Published worktree metadata table')
				);
			}
			expect(source).not.toContain('CreateWorkspaceDialog');
			expect(source).not.toContain('CleanupPreviewDialog');
			expect(source).not.toContain('OperationHistory');
			expect(source).not.toContain('/api/workspace-operations');
		}
	});

	test('API and frontend expose no executable workspace-operation endpoints or client', () => {
		const apiFiles = walk('crates/api/src');
		expect(apiFiles.some((file) => file.endsWith('workspace_operations.rs'))).toBe(false);
		for (const file of apiFiles) {
			const source = fs.readFileSync(path.join(root, file), 'utf8');
			expect(source).not.toContain('/api/workspace-operations');
			expect(source).not.toContain('MOTO_WORKSPACE_OPERATIONS');
			expect(source).not.toContain('moto-workspace-executor');
		}
		const webFiles = walk('web/src');
		expect(webFiles.some((file) => file.endsWith('operations.svelte.ts'))).toBe(false);
		expect(webFiles.some((file) => file.endsWith('create-workspace-dialog.svelte'))).toBe(false);
		expect(webFiles.some((file) => file.endsWith('cleanup-preview-dialog.svelte'))).toBe(false);
		for (const file of webFiles) {
			const source = fs.readFileSync(path.join(root, file), 'utf8');
			expect(source).not.toContain('/api/workspace-operations');
			expect(source).not.toContain('cleanup-preview');
		}
	});

	test('deployment and native executor activation assets are removed', () => {
		const deployFiles = walk('deploy');
		expect(deployFiles.some((file) => /moto-workspace-ops|workspace-executor|native-verify/.test(file))).toBe(false);
		expect(fs.existsSync(path.join(root, 'deploy/native-verify'))).toBe(false);
		expect(fs.existsSync(path.join(root, 'deploy/scripts/workspace-operations-grant.sh'))).toBe(false);
		const deployScript = read('deploy/scripts/deploy-production.sh');
		for (const forbidden of [
			'--enable-workspace-operations',
			'--disable-workspace-operations',
			'MOTO_WORKSPACE_OPERATIONS_',
			'MOTO_WORKSPACE_EXECUTOR_',
			'moto-workspace-executor',
			'moto-workspace-ops',
			'workspace-operations-projects.json'
		]) {
			expect(deployScript).not.toContain(forbidden);
		}
		for (const file of deployFiles) {
			const source = fs.readFileSync(path.join(root, file), 'utf8');
			expect(source).not.toContain('moto-workspace-executor');
			expect(source).not.toContain('moto-workspace-ops');
			expect(source).not.toContain('MOTO_WORKSPACE_OPERATIONS_');
			expect(source).not.toContain('MOTO_WORKSPACE_EXECUTOR_');
		}
		expect(fs.existsSync(path.join(root, 'docs/native-workspace-executor-verification.md'))).toBe(false);
		expect(fs.existsSync(path.join(root, 'docs/workspace-executor-identity-reassessment.md'))).toBe(false);
	});

	test('manual operator CLI safety documentation and preview are explicit', () => {
		const docs = read('docs/manual-workspace-operations.md');
		expect(docs).toContain('non-root workspace owner');
		expect(docs).toMatch(/no wildcard/i);
		expect(docs).toContain('Cleanup remains strictly read-only');
		expect(docs).toContain('deferred future work');
		expect(docs).not.toContain('native verification passed');
		const preview = read('scripts/workspace-preview.sh');
		expect(preview).toContain('moto-workspace-operator');
		expect(preview).not.toContain('MOTO_WORKSPACE_OPERATIONS_ENABLED');
		expect(preview).not.toContain('MOTO_WORKSPACE_EXECUTOR_ENABLED');
		expect(preview).not.toContain('moto-workspace-executor');
		expect(preview).not.toContain('--enable-workspace-operations');
		const justfile = read('justfile');
		expect(justfile).toContain('workspace-preview:');
		expect(justfile).toContain('workspace-preview-verify:');
	});

	test('release packaging includes the operator CLI and native acceptance uses release path plus Python 3 only', () => {
		const packaging = read('deploy/scripts/package-release.sh');
		expect(packaging).toContain('--workspace-operator-bin');
		expect(packaging).toContain('WORKSPACE_OPERATOR_BIN');
		expect(packaging).toContain('moto-workspace-operator');
		expect(packaging).toContain('"has_workspace_operator": true');
		expect(packaging).toContain('"workspace_operator"');
		expect(packaging).toContain('install -m 0755 "$WORKSPACE_OPERATOR_BIN" "$STAGING/bin/moto-workspace-operator"');
		expect(packaging).toContain('"$SCRIPT_DIR/check-binary-compat.sh" "$WORKSPACE_OPERATOR_BIN"');

		const deploy = read('deploy/scripts/deploy-production.sh');
		expect(deploy).toContain('has_workspace_operator');
		expect(deploy).toContain('missing executable workspace operator binary');
		expect(deploy).not.toContain('--enable-workspace-operations');
		expect(deploy).not.toMatch(/moto-workspace-(executor|operator)\.service/);

		const manual = read('docs/manual-workspace-operations.md');
		expect(manual).toContain('/opt/moto-dev-center/current/bin/moto-workspace-operator');
		expect(manual).toContain('Do **not** assume `moto-workspace-operator` is already on `PATH`');
		expect(manual).toMatch(/not.*on `?PATH/i);
		expect(manual).toContain('workspace-operator-native-acceptance.py');
		expect(manual).toContain('--release-dir /opt/moto-dev-center/current');
		expect(manual).toContain('temporary fixture');
		expect(manual).toMatch(/collapsed by default|collapsed-by-default/i);

		const script = read('scripts/workspace-operator-native-acceptance.py');
		expect(script.startsWith('#!/usr/bin/env python3')).toBe(true);
		expect(script).toContain('/opt/moto-dev-center/current');
		expect(script).toContain('release.json');
		expect(script).toContain('SHA256SUMS');
		expect(script).toContain('has_workspace_operator');
		expect(script).toContain('tempfile.mkdtemp');
		expect(script).toContain('moto-workspace-operator-native.');
		expect(script).toContain('sanitized_git_env');
		expect(script).toContain('GIT_CONFIG_NOSYSTEM');
		expect(script).toContain('GIT_CONFIG_SYSTEM');
		expect(script).toContain('GIT_CONFIG_GLOBAL');
		expect(script).toContain('GIT_TERMINAL_PROMPT');
		expect(script).toContain('stat.S_IMODE(after.st_mode) != 0o700');
		expect(script).toContain('refusing guarded cleanup of unexpected fixture path');
		expect(script).toContain('root.parent.resolve(strict=True) != temp_parent');
		expect(script).toContain('GIT_BIN');
		expect(script).not.toContain('shell=True');
		expect(script).not.toContain('shutil.which("cargo")');
		expect(script).not.toContain('shutil.which("jq")');
		expect(script).not.toMatch(/subprocess\.run\(\s*\[\s*["'](?:cargo|jq|sudo)["']/);
		expect(script).not.toContain('"sudo"');
		expect(fs.existsSync(path.join(root, 'deploy/native-verify'))).toBe(false);
	});

	test('CLI source avoids privileged or execution mechanisms and preserves fixed Git argv', () => {
		const source = walk('crates/workspace-ops/src')
			.map((file) => fs.readFileSync(path.join(root, file), 'utf8'))
			.join('\n');
		// The only process spawn is the fixed Git runner with a root-owned binary.
		expect(source.match(/Command::new\(/g) ?? []).toHaveLength(1);
		expect(source).toContain('Command::new(&self.git)');
		expect(source).not.toMatch(/Command::new\("(sudo|sh|bash|setfacl|chown|workmux|tmux)"/);
		expect(source).not.toMatch(/\b(setfacl|chown)\b/);
		expect(source).not.toContain('safe.directory');
		expect(source).not.toContain('git push');
		expect(source).not.toContain('--force');
		expect(source).toContain('"worktree"');
		expect(source).toContain('"--no-track"');
		expect(source).toContain('--confirm');
		expect(source).toContain('expected-fingerprint');
	});
});

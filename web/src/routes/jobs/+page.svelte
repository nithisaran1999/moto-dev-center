<script lang="ts">
	import { onMount } from 'svelte';
	import LogOut from '@lucide/svelte/icons/log-out';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import ShieldCheck from '@lucide/svelte/icons/shield-check';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import { projects } from '#lib/projects.svelte';
	import {
		HANDOFF_OUTCOME_CODES,
		JOB_CHECK_MAX_CHARS,
		JOB_DETAIL_MAX_CHARS,
		JOB_OPTIONAL_MAX_CHARS,
		JOB_SUMMARY_MAX_CHARS,
		defaultJobQuery,
		handoffOutcomeLabel,
		instructionFieldText,
		jobStatusLabel,
		jobTypeLabel,
		jobs,
		type HandoffOutcomeCode,
		type JobType,
		type JobView
	} from '#lib/jobs.svelte';

	let credentialInput = $state('');
	let jobType = $state<JobType>('fix_bug');
	let projectPath = $state('');
	let worktreePath = $state('');
	let summary = $state('');
	let observedBehavior = $state('');
	let expectedBehavior = $state('');
	let failingCheck = $state('');
	let scope = $state('');
	let invariant = $state('');
	let rationale = $state('');
	let query = $state(defaultJobQuery());
	let selected = $state<JobView | null>(null);
	let approvalOpen = $state(false);
	let stepUpCredential = $state('');
	let approvalToken = $state<string | null>(null);
	let outcomeCode = $state<HandoffOutcomeCode>('succeeded');
	let nativeFingerprint = $state('');
	let recoveryGuidance = $state('');
	let notice = $state<string | null>(null);
	let dialog: HTMLDialogElement | undefined = $state();

	const discoveredProjects = $derived(projects.status?.snapshot?.projects ?? []);
	const selectedProject = $derived(discoveredProjects.find((p) => p.path === projectPath) ?? null);
	const availableWorktrees = $derived(selectedProject?.worktrees ?? []);
	const totalPages = $derived(Math.max(1, Math.ceil(jobs.total / Math.max(1, jobs.limit))));
	const currentPage = $derived(Math.floor(jobs.offset / Math.max(1, jobs.limit)) + 1);
	const intakeValid = $derived(
		projectPath.trim().length > 0 &&
			summary.trim().length > 0 &&
			(jobType === 'fix_bug'
				? observedBehavior.trim().length > 0 && expectedBehavior.trim().length > 0
				: scope.trim().length > 0 && invariant.trim().length > 0) &&
			summary.length <= JOB_SUMMARY_MAX_CHARS &&
			!jobs.mutating
	);

	$effect(() => {
		const element = dialog;
		if (!element) return;
		if (approvalOpen && !element.open) element.showModal();
		else if (!approvalOpen && element.open) element.close();
	});

	onMount(() => {
		projects.start();
		void jobs.refreshSession().then((authenticated) => {
			if (authenticated) void refreshAll();
		});
		return () => projects.stop();
	});

	async function refreshAll(): Promise<void> {
		const result = await jobs.refresh(query);
		if (result && selected) {
			const updated = result.items.find((item) => item.id === selected?.id);
			if (updated) selected = updated;
		}
	}

	async function handleLogin(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		notice = null;
		const submitted = credentialInput;
		credentialInput = '';
		if (await jobs.login(submitted)) {
			await refreshAll();
		}
	}

	async function handleLogout(): Promise<void> {
		notice = null;
		if (await jobs.logout()) {
			selected = null;
			approvalToken = null;
			notice = 'Operator session ended.';
		}
	}

	function resetIntake(): void {
		summary = '';
		observedBehavior = '';
		expectedBehavior = '';
		failingCheck = '';
		scope = '';
		invariant = '';
		rationale = '';
	}

	async function handleCreate(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		notice = null;
		const instructions =
			jobType === 'fix_bug'
				? {
						summary: summary.trim(),
						observed_behavior: observedBehavior.trim(),
						expected_behavior: expectedBehavior.trim(),
						...(failingCheck.trim() ? { failing_check: failingCheck.trim() } : {})
					}
				: {
						summary: summary.trim(),
						scope: scope.trim(),
						invariant_to_preserve: invariant.trim(),
						...(rationale.trim() ? { rationale: rationale.trim() } : {})
					};
		const created = await jobs.createJob({
			expected_revision: 0,
			job_type: jobType,
			project_path: projectPath,
			...(worktreePath ? { worktree_path: worktreePath } : {}),
			instructions
		});
		if (created) {
			selected = created;
			approvalToken = null;
			resetIntake();
			await refreshAll();
			notice = `Created job ${created.id} as draft. Review it before approval.`;
		}
	}

	async function selectJob(id: string): Promise<void> {
		notice = null;
		jobs.handoffBundle = null;
		const job = await jobs.getJob(id);
		if (job) {
			selected = job;
			if (job.status === 'approved') await jobs.getHandoff(id);
		}
	}

	async function transition(action: 'review' | 'reject' | 'cancel'): Promise<void> {
		if (!selected) return;
		notice = null;
		const updated = await jobs.transitionJob(selected.id, action, selected.revision);
		if (updated) {
			selected = updated;
			if (updated.status !== 'approved') jobs.handoffBundle = null;
			await refreshAll();
			notice = `Job ${action === 'review' ? 'marked reviewed' : action === 'reject' ? 'rejected' : 'cancelled'}.`;
		}
	}

	function openApproval(): void {
		notice = null;
		jobs.conflict = null;
		jobs.mutationError = null;
		stepUpCredential = '';
		approvalOpen = true;
	}

	function closeApproval(): void {
		approvalOpen = false;
		stepUpCredential = '';
	}

	async function handleApprove(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (!selected) return;
		notice = null;
		const submitted = stepUpCredential;
		stepUpCredential = '';
		const stepped = await jobs.stepUp(
			selected.id,
			selected.revision,
			selected.request_digest,
			submitted
		);
		if (!stepped) return;
		const approved = await jobs.approveJob(
			selected.id,
			selected.revision,
			stepped.request_digest,
			stepped.step_up_nonce
		);
		if (!approved) return;
		selected = approved.job;
		approvalToken = approved.approvalToken;
		closeApproval();
		await refreshAll();
		await jobs.getHandoff(approved.job.id);
		notice =
			'Approved. The handoff bundle below is read-only. The single-use outcome token is held in memory for this page session only and is never written to storage or URLs; reloading clears it.';
	}

	async function handleOutcome(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (!selected || !approvalToken) {
			notice = 'The approval token from the approval step is required to report an outcome.';
			return;
		}
		notice = null;
		const updated = await jobs.recordHandoffOutcome(
			selected.id,
			selected.revision,
			approvalToken,
			outcomeCode,
			nativeFingerprint.trim() || undefined,
			recoveryGuidance.trim() || undefined
		);
		if (updated) {
			selected = updated;
			approvalToken = null;
			nativeFingerprint = '';
			recoveryGuidance = '';
			await refreshAll();
			notice = 'Operator-reported outcome recorded. This is not API-verified execution success.';
		}
	}

	function goToPage(target: number): void {
		query = { ...query, offset: Math.max(0, target - 1) * query.limit };
		void refreshAll();
	}

	function formatUnixMs(value: number | null): string {
		return value === null ? '—' : new Date(value).toLocaleString();
	}
</script>

<svelte:head>
	<title>Jobs · Moto Dev Center</title>
</svelte:head>

<div class="space-y-6">
	<div class="flex flex-wrap items-center justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Operator Jobs</h1>
			<p class="text-sm text-muted-foreground">
				Authenticated single-operator intake, explicit review and step-up approval, and manual
				workspace-operator handoff.
			</p>
		</div>
		{#if jobs.authenticated}
			<div class="flex items-center gap-2">
				<Badge variant="outline">Session until {formatUnixMs(jobs.expiresAtUnixMs)}</Badge>
				<Button
					variant="outline"
					size="sm"
					disabled={jobs.mutating}
					onclick={() => void refreshAll()}
				>
					<RefreshCw class="size-4" />
					Refresh
				</Button>
				<Button
					variant="outline"
					size="sm"
					disabled={jobs.mutating}
					onclick={() => void handleLogout()}
				>
					<LogOut class="size-4" />
					Logout
				</Button>
			</div>
		{/if}
	</div>

	{#if jobs.featureError}
		<Card>
			<CardHeader>
				<CardTitle>Job feature unavailable</CardTitle>
				<CardDescription>{jobs.featureError}</CardDescription>
			</CardHeader>
		</Card>
	{:else if !jobs.authenticated}
		<Card class="max-w-lg">
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<ShieldCheck class="size-5" />
					Operator sign in
				</CardTitle>
				<CardDescription>
					Authentication is required even through Tailscale Serve and direct loopback access.
					Tailnet membership and Origin checks alone do not sign you in.
				</CardDescription>
			</CardHeader>
			<CardContent>
				<form class="space-y-4" onsubmit={(event) => void handleLogin(event)}>
					<div class="space-y-1">
						<label for="operator-passphrase" class="text-sm font-medium">Operator passphrase</label>
						<input
							id="operator-passphrase"
							type="password"
							autocomplete="current-password"
							bind:value={credentialInput}
							required
							class="w-full rounded-md border bg-background px-3 py-2 text-sm"
						/>
					</div>
					{#if jobs.mutationError}
						<p role="alert" class="text-sm text-destructive">{jobs.mutationError.message}</p>
					{/if}
					{#if jobs.error}
						<p role="alert" class="text-sm text-destructive">{jobs.error}</p>
					{/if}
					<Button type="submit" disabled={jobs.mutating || credentialInput.length === 0}>
						Sign in
					</Button>
				</form>
			</CardContent>
		</Card>
	{:else}
		{#if notice}
			<p role="status" class="rounded-md border bg-muted/40 px-3 py-2 text-sm">{notice}</p>
		{/if}
		{#if jobs.error}
			<p
				role="alert"
				class="rounded-md border border-destructive/50 px-3 py-2 text-sm text-destructive"
			>
				{jobs.error}
			</p>
		{/if}
		{#if jobs.mutationError}
			<p
				role="alert"
				class="rounded-md border border-destructive/50 px-3 py-2 text-sm text-destructive"
			>
				{jobs.mutationError.message} ({jobs.mutationError.code})
			</p>
		{/if}
		{#if jobs.conflict}
			<p role="alert" class="rounded-md border border-amber-500/50 px-3 py-2 text-sm">
				Stale, expired, or conflicting request: {jobs.conflict.message} ({jobs.conflict.code}).
				Refresh and review current job state before acting again.
			</p>
		{/if}

		<div class="grid gap-6 lg:grid-cols-2">
			<Card>
				<CardHeader>
					<CardTitle>Create job</CardTitle>
					<CardDescription>
						Bounded fix_bug or refactor instructions on a discovered project. No commands or
						execution are submitted.
					</CardDescription>
				</CardHeader>
				<CardContent>
					<form class="space-y-4" onsubmit={(event) => void handleCreate(event)}>
						<div class="grid gap-3 sm:grid-cols-2">
							<div class="space-y-1">
								<label for="job-type" class="text-sm font-medium">Job type</label>
								<select
									id="job-type"
									bind:value={jobType}
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"
								>
									<option value="fix_bug">Fix bug</option>
									<option value="refactor">Refactor</option>
								</select>
							</div>
							<div class="space-y-1">
								<label for="job-project" class="text-sm font-medium">Discovered project</label>
								<select
									id="job-project"
									bind:value={projectPath}
									required
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"
								>
									<option value="">Select a discovered project</option>
									{#each discoveredProjects as project (project.path)}
										<option value={project.path}>{project.name} · {project.path}</option>
									{/each}
								</select>
							</div>
						</div>
						{#if projects.status?.freshness !== 'fresh'}
							<p class="text-xs text-muted-foreground">
								Discovery context is {projects.status?.freshness ?? 'unavailable'}; job creation
								requires fresh non-truncated discovery data.
							</p>
						{/if}
						{#if availableWorktrees.length > 0}
							<div class="space-y-1">
								<label for="job-worktree" class="text-sm font-medium">
									Optional discovered linked worktree
								</label>
								<select
									id="job-worktree"
									bind:value={worktreePath}
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"
								>
									<option value="">None</option>
									{#each availableWorktrees as worktree (worktree.path)}
										<option value={worktree.path}>{worktree.path}</option>
									{/each}
								</select>
							</div>
						{/if}
						<div class="space-y-1">
							<label for="job-summary" class="text-sm font-medium">Summary</label>
							<input
								id="job-summary"
								type="text"
								maxlength={JOB_SUMMARY_MAX_CHARS}
								bind:value={summary}
								required
								class="w-full rounded-md border bg-background px-3 py-2 text-sm"
							/>
							<p class="text-xs text-muted-foreground">
								{summary.length}/{JOB_SUMMARY_MAX_CHARS} characters
							</p>
						</div>
						{#if jobType === 'fix_bug'}
							<div class="space-y-1">
								<label for="job-observed" class="text-sm font-medium">Observed behavior</label>
								<textarea
									id="job-observed"
									rows="2"
									maxlength={JOB_DETAIL_MAX_CHARS}
									bind:value={observedBehavior}
									required
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"></textarea>
								<p class="text-xs text-muted-foreground">
									{observedBehavior.length}/{JOB_DETAIL_MAX_CHARS} characters
								</p>
							</div>
							<div class="space-y-1">
								<label for="job-expected" class="text-sm font-medium">Expected behavior</label>
								<textarea
									id="job-expected"
									rows="2"
									maxlength={JOB_DETAIL_MAX_CHARS}
									bind:value={expectedBehavior}
									required
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"></textarea>
								<p class="text-xs text-muted-foreground">
									{expectedBehavior.length}/{JOB_DETAIL_MAX_CHARS} characters
								</p>
							</div>
							<div class="space-y-1">
								<label for="job-check" class="text-sm font-medium">
									Optional failing check name
								</label>
								<input
									id="job-check"
									type="text"
									maxlength={JOB_CHECK_MAX_CHARS}
									bind:value={failingCheck}
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"
								/>
							</div>
						{:else}
							<div class="space-y-1">
								<label for="job-scope" class="text-sm font-medium">Scope</label>
								<textarea
									id="job-scope"
									rows="2"
									maxlength={JOB_DETAIL_MAX_CHARS}
									bind:value={scope}
									required
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"></textarea>
								<p class="text-xs text-muted-foreground">
									{scope.length}/{JOB_DETAIL_MAX_CHARS} characters
								</p>
							</div>
							<div class="space-y-1">
								<label for="job-invariant" class="text-sm font-medium">
									Invariant to preserve
								</label>
								<textarea
									id="job-invariant"
									rows="2"
									maxlength={JOB_DETAIL_MAX_CHARS}
									bind:value={invariant}
									required
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"></textarea>
								<p class="text-xs text-muted-foreground">
									{invariant.length}/{JOB_DETAIL_MAX_CHARS} characters
								</p>
							</div>
							<div class="space-y-1">
								<label for="job-rationale" class="text-sm font-medium">Optional rationale</label>
								<textarea
									id="job-rationale"
									rows="2"
									maxlength={JOB_OPTIONAL_MAX_CHARS}
									bind:value={rationale}
									class="w-full rounded-md border bg-background px-3 py-2 text-sm"></textarea>
								<p class="text-xs text-muted-foreground">
									{rationale.length}/{JOB_OPTIONAL_MAX_CHARS} characters
								</p>
							</div>
						{/if}
						<Button type="submit" disabled={!intakeValid}>Create draft job</Button>
					</form>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Jobs</CardTitle>
					<CardDescription>
						{jobs.loading ? 'Loading jobs…' : `${jobs.total} job(s)`} · same-origin, authenticated read-only
						list.
					</CardDescription>
				</CardHeader>
				<CardContent class="space-y-3">
					<div class="overflow-x-auto">
						<table class="w-full text-left text-sm">
							<thead class="border-b text-xs text-muted-foreground uppercase">
								<tr>
									<th class="py-2 pr-3">Status</th>
									<th class="py-2 pr-3">Type</th>
									<th class="py-2 pr-3">Project</th>
									<th class="py-2 pr-3">Rev</th>
									<th class="py-2">Details</th>
								</tr>
							</thead>
							<tbody>
								{#each jobs.items as item (item.id)}
									<tr class="border-b last:border-0">
										<td class="py-2 pr-3">
											<Badge variant="outline">{jobStatusLabel(item.status)}</Badge>
										</td>
										<td class="py-2 pr-3">{jobTypeLabel(item.job_type)}</td>
										<td class="max-w-48 truncate py-2 pr-3" title={item.project_path}>
											{item.project_path}
										</td>
										<td class="py-2 pr-3">{item.revision}</td>
										<td class="py-2">
											<Button
												variant="ghost"
												size="sm"
												aria-label={`View job ${item.id}`}
												onclick={() => void selectJob(item.id)}
											>
												View
											</Button>
										</td>
									</tr>
								{:else}
									<tr>
										<td colspan="5" class="py-6 text-center text-sm text-muted-foreground">
											No jobs yet.
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
					<div class="flex items-center justify-between text-xs text-muted-foreground">
						<span>Page {currentPage} of {totalPages}</span>
						<div class="flex gap-2">
							<Button
								variant="outline"
								size="sm"
								disabled={currentPage <= 1 || jobs.loading}
								onclick={() => goToPage(currentPage - 1)}
							>
								Previous
							</Button>
							<Button
								variant="outline"
								size="sm"
								disabled={currentPage >= totalPages || jobs.loading}
								onclick={() => goToPage(currentPage + 1)}
							>
								Next
							</Button>
						</div>
					</div>
				</CardContent>
			</Card>
		</div>

		{#if selected}
			<Card>
				<CardHeader>
					<CardTitle class="flex flex-wrap items-center gap-2">
						Job {selected.id}
						<Badge variant="outline">{jobStatusLabel(selected.status)}</Badge>
						<Badge variant="secondary">{jobTypeLabel(selected.job_type)}</Badge>
					</CardTitle>
					<CardDescription>
						Revision {selected.revision} · created {formatUnixMs(selected.created_at_unix_ms)} · expires
						{formatUnixMs(selected.expires_at_unix_ms)}
					</CardDescription>
				</CardHeader>
				<CardContent class="space-y-4">
					<dl class="grid gap-2 text-sm sm:grid-cols-2">
						<div>
							<dt class="text-muted-foreground">Project</dt>
							<dd class="break-all">{selected.project_path}</dd>
						</div>
						<div>
							<dt class="text-muted-foreground">Worktree</dt>
							<dd class="break-all">{selected.worktree_path ?? 'None'}</dd>
						</div>
						<div>
							<dt class="text-muted-foreground">Base branch</dt>
							<dd class="break-all">{selected.base_branch}</dd>
						</div>
						<div>
							<dt class="text-muted-foreground">Pinned base commit</dt>
							<dd class="font-mono text-xs break-all">{selected.base_commit}</dd>
						</div>
						<div class="sm:col-span-2">
							<dt class="text-muted-foreground">
								Server web job digest (not a native CLI fingerprint)
							</dt>
							<dd class="font-mono text-xs break-all">{selected.request_digest}</dd>
						</div>
					</dl>

					<div class="rounded-md border p-3 text-sm">
						<h3 class="mb-2 font-medium">Immutable job instructions (untrusted plain text)</h3>
						{#each Object.keys(selected.instructions) as field (field)}
							<p class="mb-1 break-words">
								<span class="font-medium">{field}:</span>
								{instructionFieldText(selected.instructions, field)}
							</p>
						{/each}
					</div>

					<div class="rounded-md border p-3 text-sm">
						<h3 class="mb-1 font-medium">Advisory preview arguments (non-authoritative)</h3>
						<p class="mb-2 text-xs text-muted-foreground">
							Derived from cached discovery metadata only. The native moto-workspace-operator
							preview fingerprint is produced by the CLI and is not available to the API.
						</p>
						<pre class="overflow-x-auto rounded bg-muted/40 p-2 text-xs">{JSON.stringify(
								selected.preview_arguments,
								null,
								2
							)}</pre>
					</div>

					{#if selected.status === 'draft'}
						<div class="flex flex-wrap gap-2">
							<Button disabled={jobs.mutating} onclick={() => void transition('review')}>
								Mark reviewed
							</Button>
							<Button
								variant="outline"
								disabled={jobs.mutating}
								onclick={() => void transition('cancel')}
							>
								Cancel job
							</Button>
						</div>
					{:else if selected.status === 'reviewed'}
						<div class="flex flex-wrap gap-2">
							<Button disabled={jobs.mutating} onclick={() => void openApproval()}>
								Approve with step-up…
							</Button>
							<Button
								variant="outline"
								disabled={jobs.mutating}
								onclick={() => void transition('reject')}
							>
								Reject job
							</Button>
							<Button
								variant="outline"
								disabled={jobs.mutating}
								onclick={() => void transition('cancel')}
							>
								Cancel job
							</Button>
						</div>
					{:else if selected.status === 'approved'}
						{#if jobs.handoffBundle}
							{@const bundle = jobs.handoffBundle}
							<div class="space-y-3 rounded-md border p-3 text-sm">
								<h3 class="font-medium">Manual handoff bundle (read-only)</h3>
								<p class="text-xs text-muted-foreground">
									Approval {bundle.approval_id} expires {formatUnixMs(
										bundle.approval_expires_at_unix_ms
									)}. Reading this bundle changes no job state and consumes no approval.
								</p>
								<ol class="list-decimal space-y-1 pl-5 text-xs">
									{#each bundle.operator_requirements as requirement (requirement)}
										<li>{requirement}</li>
									{/each}
								</ol>
								<div>
									<p class="mb-1 text-xs font-medium">
										1. Run preview as the non-root workspace owner
									</p>
									<pre
										class="overflow-x-auto rounded bg-muted/40 p-2 font-mono text-xs">{bundle.preview_command}</pre>
								</div>
								<div>
									<p class="mb-1 text-xs font-medium">
										2. Substitute the exact native preview fingerprint, then confirm manually
									</p>
									<pre
										class="overflow-x-auto rounded bg-muted/40 p-2 font-mono text-xs">{bundle.confirm_command}</pre>
								</div>
								<p class="text-xs text-muted-foreground">{bundle.credential_isolation_notice}</p>
								<p class="text-xs text-muted-foreground">
									The Dashboard never executes workspace creation, cleanup, Git, shell commands, or
									agent launch.
								</p>

								<form
									class="space-y-3 border-t pt-3"
									onsubmit={(event) => void handleOutcome(event)}
								>
									<h4 class="text-sm font-medium">Report manual operator outcome</h4>
									<p class="text-xs text-muted-foreground">
										Uses the single-use approval token held in memory from this session's approval.
										Reporting is an explicit audited write and is not verified execution success.
									</p>
									<div class="grid gap-3 sm:grid-cols-2">
										<div class="space-y-1">
											<label for="outcome-code" class="text-sm font-medium">Outcome code</label>
											<select
												id="outcome-code"
												bind:value={outcomeCode}
												class="w-full rounded-md border bg-background px-3 py-2 text-sm"
											>
												{#each HANDOFF_OUTCOME_CODES as code (code)}
													<option value={code}>{handoffOutcomeLabel(code)}</option>
												{/each}
											</select>
										</div>
										<div class="space-y-1">
											<label for="native-fingerprint" class="text-sm font-medium">
												Optional native preview SHA-256 (correlation only)
											</label>
											<input
												id="native-fingerprint"
												type="text"
												pattern="[a-f0-9]{64}"
												maxlength="64"
												bind:value={nativeFingerprint}
												class="w-full rounded-md border bg-background px-3 py-2 font-mono text-xs"
											/>
										</div>
									</div>
									<div class="space-y-1">
										<label for="recovery-guidance" class="text-sm font-medium">
											Optional bounded recovery note
										</label>
										<input
											id="recovery-guidance"
											type="text"
											maxlength="256"
											bind:value={recoveryGuidance}
											class="w-full rounded-md border bg-background px-3 py-2 text-sm"
										/>
									</div>
									<Button
										type="submit"
										variant="outline"
										disabled={jobs.mutating || !approvalToken}
									>
										Record operator outcome
									</Button>
								</form>
							</div>
						{:else}
							<p class="text-sm text-muted-foreground">Loading handoff bundle…</p>
						{/if}
						<Button
							variant="outline"
							size="sm"
							disabled={jobs.mutating}
							onclick={() => void transition('cancel')}
						>
							Cancel approval
						</Button>
					{:else}
						<p class="text-sm text-muted-foreground">
							Job is terminal ({jobStatusLabel(selected.status)}). No further transitions or
							automatic retry are available.
						</p>
					{/if}
				</CardContent>
			</Card>
		{/if}
	{/if}
</div>

<dialog
	bind:this={dialog}
	class="m-auto w-[min(92vw,34rem)] rounded-xl border bg-card p-0 text-card-foreground shadow-xl backdrop:bg-black/50"
	aria-labelledby="approval-dialog-title"
	aria-describedby="approval-dialog-description"
	oncancel={(event) => {
		event.preventDefault();
		closeApproval();
	}}
	onclose={() => {
		if (approvalOpen) approvalOpen = false;
	}}
>
	{#if selected}
		<form class="space-y-4 p-5" onsubmit={(event) => void handleApprove(event)}>
			<div class="space-y-1">
				<h2 id="approval-dialog-title" class="text-base font-semibold">
					Explicit step-up approval
				</h2>
				<p id="approval-dialog-description" class="text-sm text-muted-foreground">
					This is explicit reauthorization for the same single operator, not independent two-person
					approval. Confirm the exact canonical digest before approving.
				</p>
			</div>
			<dl class="space-y-1 rounded border p-3 text-xs">
				<div>
					<dt class="inline font-medium">Job:</dt>
					<dd class="inline break-all">{selected.id} (rev {selected.revision})</dd>
				</div>
				<div>
					<dt class="inline font-medium">Project:</dt>
					<dd class="inline break-all">{selected.project_path}</dd>
				</div>
				<div>
					<dt class="inline font-medium">Base branch:</dt>
					<dd class="inline">{selected.base_branch}</dd>
				</div>
				<div>
					<dt class="inline font-medium">Pinned base commit:</dt>
					<dd class="inline font-mono break-all">{selected.base_commit}</dd>
				</div>
				<div>
					<dt class="font-medium">Web job digest:</dt>
					<dd class="font-mono break-all">{selected.request_digest}</dd>
				</div>
			</dl>
			<div class="space-y-1">
				<label for="step-up-passphrase" class="text-sm font-medium">
					Re-enter operator passphrase for step-up
				</label>
				<input
					id="step-up-passphrase"
					type="password"
					autocomplete="current-password"
					bind:value={stepUpCredential}
					required
					class="w-full rounded-md border bg-background px-3 py-2 text-sm"
				/>
			</div>
			{#if jobs.conflict || jobs.mutationError}
				<p role="alert" class="text-sm text-destructive">
					{jobs.conflict?.message ?? jobs.mutationError?.message}
				</p>
			{/if}
			<div class="flex flex-wrap justify-end gap-2">
				<Button type="button" variant="outline" size="sm" onclick={closeApproval}>Cancel</Button>
				<Button type="submit" size="sm" disabled={jobs.mutating || stepUpCredential.length === 0}>
					Approve explicitly
				</Button>
			</div>
		</form>
	{/if}
</dialog>

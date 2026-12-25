<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import ArrowUpDown from '@lucide/svelte/icons/arrow-up-down';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Search from '@lucide/svelte/icons/search';
	import ManualWorkspaceGuidance from '#lib/components/manual-workspace-guidance.svelte';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import { projects, type ProjectWorktree } from '#lib/projects.svelte';
	import { lifecycle } from '#lib/lifecycle.svelte';
	import {
		ACTIVITY_STATES,
		CLEANUP_STATES,
		GIT_STATES,
		MERGE_STATES,
		UNPUSHED_STATES,
		agentsHref,
		defaultWorktreeFilters,
		defaultWorktreeSort,
		filterWorktrees,
		lifecycleLabel,
		lifecycleReasonText,
		parseWorktreeDeepLink,
		searchWorktrees,
		sortWorktrees,
		summarizeWorktrees,
		tasksHref,
		type CleanupReadinessState,
		type WorktreeActivityState,
		type WorktreeFilters,
		type WorktreeGitState,
		type WorktreeMergeState,
		type WorktreeSort,
		type WorktreeSortField,
		type WorktreeUnpushedState
	} from '#lib/lifecycle';
	import {
		workspaceStateLabel,
		workspaceStateMessage,
		workspaceUiState
	} from '#lib/workspace-metadata';

	let filters = $state<WorktreeFilters>(defaultWorktreeFilters());
	let deepLinkInvalid = $state(false);
	let searchQuery = $state('');
	let sort = $state<WorktreeSort>(defaultWorktreeSort());
	let expanded = $state<Record<string, boolean>>({});

	const snapshot = $derived(projects.status?.snapshot ?? null);
	const freshness = $derived(projects.status?.freshness ?? 'unavailable');
	const connected = $derived(projects.status?.collector.connected ?? false);
	const initialLoading = $derived(
		projects.loading && projects.status === null && projects.error === null
	);
	const projectList = $derived(snapshot?.projects ?? []);
	const worktreeCount = $derived(
		projectList.reduce((total, project) => total + project.worktrees.length, 0)
	);
	const workspace = $derived(projects.status?.workspace_metadata ?? null);
	const workspaceState = $derived(
		workspace
			? workspaceUiState(workspace, snapshot !== null, worktreeCount, snapshot?.truncated ?? false)
			: null
	);
	const workspaceMessage = $derived(workspaceStateMessage(workspaceState, workspace));
	const projectsWithWorktrees = $derived(
		projectList.filter((project) => project.worktrees.length > 0)
	);
	const lifecycleSnapshot = $derived(lifecycle.status);
	const lifecycleWorktrees = $derived(
		lifecycleSnapshot?.worktrees.filter((worktree) => worktree.kind === 'linked_worktree') ?? []
	);
	const filteredWorktrees = $derived(
		sortWorktrees(filterWorktrees(searchWorktrees(lifecycleWorktrees, searchQuery), filters), sort)
	);
	const worktreeSummary = $derived(summarizeWorktrees(lifecycleWorktrees));
	const summaryItems = $derived(
		lifecycleSnapshot
			? [
					{ label: 'Total', value: worktreeSummary.total },
					{ label: 'Ready', value: worktreeSummary.ready },
					{ label: 'Blocked', value: worktreeSummary.blocked },
					{ label: 'Unknown', value: worktreeSummary.unknown },
					{ label: 'Dirty', value: worktreeSummary.dirty },
					{ label: 'Conflicted', value: worktreeSummary.conflicted },
					{ label: 'Unpushed', value: worktreeSummary.unpushed },
					{ label: 'Active', value: worktreeSummary.active }
				]
			: []
	);
	const allVisibleExpanded = $derived(
		filteredWorktrees.length > 0 &&
			filteredWorktrees.every((worktree) => expanded[worktree.worktree_path] === true)
	);
	const lifecycleInitialLoading = $derived(
		lifecycle.loading && lifecycle.status === null && lifecycle.error === null
	);
	const hasLifecycleFilters = $derived(
		searchQuery.trim() !== '' ||
			filters.git !== '' ||
			filters.merge !== '' ||
			filters.unpushed !== '' ||
			filters.activity !== '' ||
			filters.cleanup !== '' ||
			filters.worktree !== '' ||
			filters.project !== ''
	);
	const lifecycleContextWarnings = $derived.by(() => {
		const context = lifecycleSnapshot?.context;
		if (!context) return [];
		const warnings: string[] = [];
		if (context.projects.freshness !== 'fresh')
			warnings.push(`Project context is ${context.projects.freshness}.`);
		if (!context.projects.connected) warnings.push('Project collector is disconnected.');
		if (context.projects.truncated) warnings.push('Project context is truncated.');
		if (context.agents.freshness !== 'fresh')
			warnings.push(`Agent context is ${context.agents.freshness}.`);
		if (!context.agents.connected) warnings.push('Agent collector is disconnected.');
		if (context.agents.truncated) warnings.push('Agent context is truncated.');
		if (
			context.agents.integrations.some(
				(integration) =>
					integration.kind === 'pi_project_status_bridge' && integration.status !== 'active'
			)
		) {
			warnings.push('Pi agent monitoring is not active; absence of agents is not proven.');
		}
		if (context.tasks.availability !== 'available') {
			warnings.push(
				`Task context is ${context.tasks.availability}${context.tasks.reason ? `: ${context.tasks.reason}` : '.'}`
			);
		}
		if (context.tasks.truncated) warnings.push('Task association context is truncated.');
		return warnings;
	});

	onMount(() => {
		const deepLink = parseWorktreeDeepLink(page.url.search);
		filters = {
			...defaultWorktreeFilters(),
			worktree: deepLink.worktree,
			project: deepLink.project,
			cleanup: deepLink.cleanup
		};
		deepLinkInvalid = deepLink.invalid;
		projects.start();
		lifecycle.start();
		return () => {
			projects.stop();
			lifecycle.stop();
		};
	});

	function formatTimestamp(unixMs: number): string {
		return new Date(unixMs).toLocaleString();
	}

	function shortCommit(commit: string): string {
		return commit.slice(0, 10);
	}

	function worktreeBranch(worktree: ProjectWorktree): string {
		if (worktree.detached_head || !worktree.branch) return 'Detached HEAD';
		return worktree.branch;
	}

	function toggleSort(field: WorktreeSortField): void {
		if (sort.field === field) {
			sort = { field, direction: sort.direction === 'asc' ? 'desc' : 'asc' };
		} else {
			sort = { field, direction: field === 'activityAt' ? 'desc' : 'asc' };
		}
	}

	function ariaSort(field: WorktreeSortField): 'ascending' | 'descending' | 'none' {
		if (sort.field !== field) return 'none';
		return sort.direction === 'asc' ? 'ascending' : 'descending';
	}

	function toggleRow(key: string): void {
		expanded = { ...expanded, [key]: expanded[key] !== true };
	}

	function toggleAllVisible(): void {
		const next = { ...expanded };
		for (const worktree of filteredWorktrees) {
			next[worktree.worktree_path] = !allVisibleExpanded;
		}
		expanded = next;
	}

	function clearLifecycleFilters(): void {
		filters = defaultWorktreeFilters();
		searchQuery = '';
		sort = defaultWorktreeSort();
		expanded = {};
		deepLinkInvalid = false;
	}

	function refreshAll(): void {
		void projects.refresh();
		void lifecycle.refresh();
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Worktrees</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only linked Git worktrees, lifecycle evidence, and conservative cleanup blockers.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			{#if workspace && workspaceStateLabel(workspaceState)}
				<Badge
					variant={workspaceState === 'disabled' || workspaceState === 'unavailable'
						? 'destructive'
						: 'outline'}
				>
					{workspaceStateLabel(workspaceState)}
				</Badge>
			{/if}
			{#if snapshot}
				<Badge
					variant="outline"
					class={snapshot.environment === 'container'
						? 'border-amber-500/40 text-amber-700 dark:text-amber-400'
						: 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400'}
				>
					{snapshot.environment === 'container' ? 'Container data' : 'Host data'}
				</Badge>
			{/if}
			{#if projects.status}
				<Badge variant={freshness === 'stale' ? 'destructive' : 'secondary'}>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={projects.loading || lifecycle.loading}
				onclick={refreshAll}
			>
				<RefreshCw
					class={projects.loading || lifecycle.loading ? 'size-3.5 animate-spin' : 'size-3.5'}
				/>
				Refresh
			</Button>
		</div>
	</div>

	{#if workspaceMessage && workspaceState !== 'partial'}
		<Card
			class={workspaceState === 'disabled' ? 'border-muted-foreground/40' : 'border-amber-500/40'}
		>
			<CardContent class="py-4 text-sm">
				<p class="font-medium">{workspaceStateLabel(workspaceState)}</p>
				<p class="mt-1 text-muted-foreground">{workspaceMessage}</p>
			</CardContent>
		</Card>
	{/if}

	{#if projects.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					Projects request failed
				</CardTitle>
				<CardDescription>{projects.error}</CardDescription>
			</CardHeader>
		</Card>
	{/if}

	{#if lifecycle.error}
		<Card class="border-amber-500/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-amber-600" />
					Lifecycle assessment unavailable
				</CardTitle>
				<CardDescription>
					{lifecycle.error} Existing project/worktree metadata remains visible below; no cleanup-ready
					state is inferred.
				</CardDescription>
			</CardHeader>
			<CardContent>
				<Button variant="outline" size="sm" onclick={() => lifecycle.refresh()}>
					<RefreshCw class="size-3.5" /> Retry lifecycle
				</Button>
			</CardContent>
		</Card>
	{/if}

	{#if deepLinkInvalid}
		<Card class="border-amber-500/40">
			<CardContent class="py-3 text-sm">
				Invalid or unsupported lifecycle query parameters were ignored safely. Clear filters to
				reset the view.
			</CardContent>
		</Card>
	{/if}

	{#if lifecycleContextWarnings.length > 0}
		<Card class="border-amber-500/40">
			<CardHeader>
				<CardTitle class="text-base">Lifecycle context is degraded</CardTitle>
				<CardDescription>
					Cleanup readiness stays blocked or unknown when fresh complete evidence is unavailable.
				</CardDescription>
			</CardHeader>
			<CardContent>
				<ul class="list-disc space-y-1 pl-5 text-sm text-muted-foreground">
					{#each lifecycleContextWarnings as warning (warning)}
						<li>{warning}</li>
					{/each}
				</ul>
			</CardContent>
		</Card>
	{/if}

	{#if summaryItems.length > 0}
		<div
			class="grid grid-cols-2 gap-2 sm:grid-cols-4 xl:grid-cols-8"
			aria-label="Worktree summary counts"
		>
			{#each summaryItems as item (item.label)}
				<div class="rounded-md border bg-muted/20 px-3 py-2">
					<div class="text-[11px] font-medium text-muted-foreground">{item.label}</div>
					<div class="text-lg font-semibold tabular-nums">{item.value}</div>
				</div>
			{/each}
		</div>
	{/if}

	{#if lifecycleSnapshot}
		<Card>
			<CardHeader>
				<CardTitle class="text-base">Lifecycle filters</CardTitle>
				<CardDescription>
					Filter exact lifecycle states and canonical deep-link targets. Showing {filteredWorktrees.length}
					of {lifecycleWorktrees.length} linked worktrees.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3">
				<div class="flex flex-wrap items-end gap-2">
					<label class="min-w-[14rem] flex-1 space-y-1 text-xs font-medium text-muted-foreground">
						Search worktrees
						<span class="relative block">
							<Search
								class="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
							/>
							<input
								class="h-9 w-full rounded-md border bg-background pr-2 pl-7 text-sm text-foreground"
								type="search"
								placeholder="Project, branch, path, blocker, agent, or task"
								value={searchQuery}
								oninput={(event) => (searchQuery = event.currentTarget.value)}
								aria-label="Search worktrees"
							/>
						</span>
					</label>
					<Button
						variant="outline"
						size="sm"
						onclick={toggleAllVisible}
						disabled={filteredWorktrees.length === 0}
					>
						{allVisibleExpanded ? 'Collapse visible rows' : 'Expand visible rows'}
					</Button>
					<Button
						variant="outline"
						size="sm"
						onclick={clearLifecycleFilters}
						disabled={!hasLifecycleFilters}
					>
						Clear lifecycle filters
					</Button>
				</div>
				<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Git state
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filters.git}
							onchange={(event) =>
								(filters.git = event.currentTarget.value as WorktreeGitState | '')}
							aria-label="Filter worktrees by Git state"
						>
							<option value="">All Git states</option>
							{#each GIT_STATES as state (state)}
								<option value={state}>{lifecycleLabel(state)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Merge state
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filters.merge}
							onchange={(event) =>
								(filters.merge = event.currentTarget.value as WorktreeMergeState | '')}
							aria-label="Filter worktrees by merge state"
						>
							<option value="">All merge states</option>
							{#each MERGE_STATES as state (state)}
								<option value={state}>{lifecycleLabel(state)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Unpushed state
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filters.unpushed}
							onchange={(event) =>
								(filters.unpushed = event.currentTarget.value as WorktreeUnpushedState | '')}
							aria-label="Filter worktrees by unpushed state"
						>
							<option value="">All unpushed states</option>
							{#each UNPUSHED_STATES as state (state)}
								<option value={state}>{lifecycleLabel(state)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Activity
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filters.activity}
							onchange={(event) =>
								(filters.activity = event.currentTarget.value as WorktreeActivityState | '')}
							aria-label="Filter worktrees by activity"
						>
							<option value="">All activity states</option>
							{#each ACTIVITY_STATES as state (state)}
								<option value={state}>{lifecycleLabel(state)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Cleanup readiness
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filters.cleanup}
							onchange={(event) =>
								(filters.cleanup = event.currentTarget.value as CleanupReadinessState | '')}
							aria-label="Filter worktrees by cleanup readiness"
						>
							<option value="">All readiness states</option>
							{#each CLEANUP_STATES as state (state)}
								<option value={state}>{lifecycleLabel(state)}</option>
							{/each}
						</select>
					</label>
				</div>
				<div class="flex flex-wrap items-center gap-2 text-xs">
					{#if filters.worktree}<Badge variant="outline">Worktree: {filters.worktree}</Badge>{/if}
					{#if filters.project}<Badge variant="outline">Project: {filters.project}</Badge>{/if}
				</div>
			</CardContent>
		</Card>
	{/if}

	{#if initialLoading || (lifecycleInitialLoading && snapshot === null)}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading linked worktrees and lifecycle metadata…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					Worktrees unavailable
				</CardTitle>
				<CardDescription>
					{#if workspaceState === 'disabled'}
						Workspace metadata bridge is disabled; no worktree list is available.
					{:else if workspaceState === 'unavailable'}
						The workspace publisher snapshot is unavailable; this is not an empty worktree list.
					{:else}
						No project snapshot is available yet.
					{/if}
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if projects.status?.collector.last_error}
					<p class="text-destructive">{projects.status.collector.last_error}</p>
				{/if}
				<Button
					variant="outline"
					size="sm"
					disabled={projects.loading}
					onclick={() => projects.refresh()}
				>
					<RefreshCw class="size-3.5" /> Retry
				</Button>
			</CardContent>
		</Card>
	{:else if worktreeCount === 0 && lifecycleWorktrees.length === 0}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<FolderKanban class="size-4" />No linked worktrees
				</CardTitle>
				<CardDescription>
					{workspaceState === 'stale'
						? workspaceMessage
						: `The active project snapshot contains no linked worktrees for ${projectList.length} ${projectList.length === 1 ? 'project' : 'projects'}.`}
				</CardDescription>
			</CardHeader>
		</Card>
	{:else}
		<div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
			<span>{worktreeCount} published linked {worktreeCount === 1 ? 'worktree' : 'worktrees'}</span>
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			{#if projects.status?.snapshot_age_seconds !== null && projects.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {projects.status.snapshot_age_seconds}s</span>
			{/if}
		</div>

		{#if snapshot.environment === 'container'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container provenance: this worktree metadata was collected inside a container and is not
					actual host workspace data.
				</CardContent>
			</Card>
		{/if}
		{#if !connected}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing cached project worktree metadata while the collector is unreachable.
					</p>
				</CardContent>
			</Card>
		{/if}
		{#if workspaceState === 'stale' || freshness === 'stale'}
			<Card class="border-destructive/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium text-destructive">Stale worktree metadata</p>
					<p class="mt-1 text-muted-foreground">
						{workspaceMessage || 'The cached project snapshot is stale.'}
					</p>
				</CardContent>
			</Card>
		{/if}
		{#if snapshot.truncated || workspace?.partial || workspace?.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Published results are partial or truncated; not all linked worktrees may be listed.
				</CardContent>
			</Card>
		{/if}

		{#if lifecycleSnapshot}
			{#if filteredWorktrees.length === 0}
				<Card>
					<CardHeader>
						<CardTitle class="text-base">No worktrees match lifecycle filters</CardTitle>
						<CardDescription>
							This is a filter result, not proof that no worktrees exist. Unknown canonical targets
							never fabricate matches.
						</CardDescription>
					</CardHeader>
					<CardContent>
						<Button variant="outline" size="sm" onclick={clearLifecycleFilters}>
							Clear lifecycle filters
						</Button>
					</CardContent>
				</Card>
			{:else}
				<div
					class="overflow-x-auto rounded-lg border"
					role="region"
					aria-label="Worktree lifecycle table"
				>
					<table class="w-full min-w-[46rem] border-collapse text-left text-xs">
						<caption class="sr-only">
							Linked worktrees with read-only lifecycle classifications and cleanup blockers
						</caption>
						<thead class="bg-muted/40 text-muted-foreground">
							<tr class="border-b">
								<th scope="col" class="w-8 px-2 py-2">
									<span class="sr-only">Details</span>
								</th>
								<th scope="col" class="px-2 py-2" aria-sort={ariaSort('project')}>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('project')}
										aria-label="Sort worktrees by project"
									>
										Project / worktree <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th
									scope="col"
									class="hidden px-2 py-2 sm:table-cell"
									aria-sort={ariaSort('branch')}
								>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('branch')}
										aria-label="Sort worktrees by branch"
									>
										Branch <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th scope="col" class="px-2 py-2" aria-sort={ariaSort('git')}>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('git')}
										aria-label="Sort worktrees by Git state"
									>
										Git <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th scope="col" class="px-2 py-2" aria-sort={ariaSort('merge')}>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('merge')}
										aria-label="Sort worktrees by merge state"
									>
										Merge <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th
									scope="col"
									class="hidden px-2 py-2 md:table-cell"
									aria-sort={ariaSort('unpushed')}
								>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('unpushed')}
										aria-label="Sort worktrees by unpushed state"
									>
										Unpushed <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th
									scope="col"
									class="hidden px-2 py-2 lg:table-cell"
									aria-sort={ariaSort('activity')}
								>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('activity')}
										aria-label="Sort worktrees by activity"
									>
										Activity <ArrowUpDown class="size-3" />
									</button>
								</th>
								<th scope="col" class="px-2 py-2" aria-sort={ariaSort('cleanup')}>
									<button
										type="button"
										class="inline-flex items-center gap-1 font-medium hover:text-foreground"
										onclick={() => toggleSort('cleanup')}
										aria-label="Sort worktrees by cleanup readiness"
									>
										Readiness <ArrowUpDown class="size-3" />
									</button>
								</th>
							</tr>
						</thead>
						<tbody>
							{#each filteredWorktrees as worktree, index (worktree.worktree_path)}
								{@const rowKey = worktree.worktree_path}
								{@const expandedNow = expanded[rowKey] === true}
								{@const detailsId = `worktree-details-${index}`}
								<tr class="border-b align-top last:border-b-0 hover:bg-muted/30">
									<td class="px-2 py-2">
										<button
											type="button"
											class="inline-flex size-7 items-center justify-center rounded-md border text-muted-foreground hover:bg-muted hover:text-foreground"
											aria-expanded={expandedNow}
											aria-controls={detailsId}
											aria-label={`${expandedNow ? 'Collapse' : 'Expand'} details for ${worktree.project_name} ${worktree.branch ?? 'detached'}`}
											onclick={() => toggleRow(rowKey)}
										>
											{#if expandedNow}
												<ChevronDown class="size-3.5" />
											{:else}
												<ChevronRight class="size-3.5" />
											{/if}
										</button>
									</td>
									<td class="max-w-[20rem] px-2 py-2">
										<div class="font-medium">{worktree.project_name}</div>
										<div class="font-mono text-[11px] break-all text-muted-foreground">
											{worktree.worktree_path}
										</div>
										<div
											class="mt-1 flex flex-wrap items-center gap-1 text-[11px] text-muted-foreground sm:hidden"
										>
											<GitBranch class="size-3" />
											{worktree.branch ?? 'Detached HEAD'}
										</div>
									</td>
									<td class="hidden px-2 py-2 sm:table-cell">
										<Badge variant="outline">{worktree.branch ?? 'Detached HEAD'}</Badge>
									</td>
									<td class="px-2 py-2">
										<Badge
											variant={worktree.git_state === 'conflicted' ? 'destructive' : 'outline'}
										>
											{lifecycleLabel(worktree.git_state)}
										</Badge>
									</td>
									<td class="px-2 py-2">
										<Badge variant="outline">{lifecycleLabel(worktree.merge_state)}</Badge>
									</td>
									<td class="hidden px-2 py-2 md:table-cell">
										<Badge variant={worktree.unpushed_state === 'some' ? 'destructive' : 'outline'}>
											{lifecycleLabel(worktree.unpushed_state)}
										</Badge>
									</td>
									<td class="hidden px-2 py-2 lg:table-cell">
										<Badge variant="outline">{lifecycleLabel(worktree.activity_state)}</Badge>
									</td>
									<td class="px-2 py-2">
										<Badge variant={worktree.cleanup.state === 'ready' ? 'secondary' : 'outline'}>
											{lifecycleLabel(worktree.cleanup.state)}
										</Badge>
									</td>
								</tr>
								{#if expandedNow}
									<tr id={detailsId} class="border-b bg-muted/15 last:border-b-0">
										<td colspan="8" class="px-3 py-3">
											<div class="space-y-3 text-sm">
												<div class="flex flex-wrap items-center gap-2 text-xs">
													<Badge variant="outline">
														Git: {lifecycleLabel(worktree.git_state)}
													</Badge>
													<Badge variant="outline">
														Merge: {lifecycleLabel(worktree.merge_state)}
													</Badge>
													<Badge variant="outline">
														Unpushed: {lifecycleLabel(worktree.unpushed_state)}
													</Badge>
													<Badge variant="outline">
														Activity: {lifecycleLabel(worktree.activity_state)}
													</Badge>
													<Badge
														variant={worktree.cleanup.state === 'ready' ? 'secondary' : 'outline'}
													>
														{lifecycleLabel(worktree.cleanup.state)}
													</Badge>
												</div>
												<div class="grid gap-2 text-xs text-muted-foreground md:grid-cols-2">
													<p>
														Integration:
														<span class="font-medium text-foreground">
															{worktree.lifecycle?.integration_branch ?? 'unresolved'}
														</span>
														{#if worktree.lifecycle}
															<span>
																({lifecycleLabel(worktree.lifecycle.integration_branch_source)})
															</span>
														{/if}
													</p>
													{#if worktree.lifecycle?.upstream_ref}
														<p class="break-all">Upstream: {worktree.lifecycle.upstream_ref}</p>
													{/if}
													{#if worktree.lifecycle?.unpushed_commits !== null && worktree.lifecycle?.unpushed_commits !== undefined}
														<p>
															Unpushed count: {worktree.lifecycle.unpushed_commits}{worktree
																.lifecycle.unpushed_commits_truncated
																? ' (bounded)'
																: ''}
														</p>
													{/if}
													{#if worktree.lifecycle?.last_observed_activity_unix_ms}
														<p>
															Last observed activity: {formatTimestamp(
																worktree.lifecycle.last_observed_activity_unix_ms
															)}
														</p>
													{/if}
													{#if worktree.head_commit}
														<p class="font-mono break-all">HEAD: {worktree.head_commit}</p>
													{/if}
												</div>
												<div class="flex flex-wrap gap-2 text-xs">
													<Badge variant="outline">Staged: {worktree.working_tree.staged}</Badge>
													<Badge variant="outline">
														Unstaged: {worktree.working_tree.unstaged}
													</Badge>
													<Badge variant="outline">
														Untracked: {worktree.working_tree.untracked}
													</Badge>
													<Badge variant="outline">
														Conflicted: {worktree.working_tree.conflicted}
													</Badge>
												</div>
												{#if worktree.lifecycle?.integration_branch_reason || worktree.lifecycle?.merge_reason || worktree.lifecycle?.unpushed_reason || worktree.lifecycle?.activity_reason}
													<ul class="space-y-1 text-xs text-muted-foreground">
														{#if worktree.lifecycle.integration_branch_reason}
															<li>Integration: {worktree.lifecycle.integration_branch_reason}</li>
														{/if}
														{#if worktree.lifecycle.merge_reason}
															<li>Merge: {worktree.lifecycle.merge_reason}</li>
														{/if}
														{#if worktree.lifecycle.unpushed_reason}
															<li>Unpushed: {worktree.lifecycle.unpushed_reason}</li>
														{/if}
														{#if worktree.lifecycle.activity_reason}
															<li>Activity metadata: {worktree.lifecycle.activity_reason}</li>
														{/if}
													</ul>
												{/if}
												{#if worktree.activity_reasons.length > 0}
													<div class="rounded-md border bg-background/60 p-3">
														<p class="text-xs font-medium">Activity reasons</p>
														<ul class="mt-1 list-disc space-y-1 pl-5 text-xs text-muted-foreground">
															{#each worktree.activity_reasons as reason (reason.code + reason.message)}
																<li>{lifecycleReasonText(reason)}</li>
															{/each}
														</ul>
													</div>
												{/if}
												<div class="rounded-md border bg-background/60 p-3">
													<p class="text-xs font-medium">
														Cleanup readiness and blockers (read-only)
													</p>
													<ul class="mt-1 list-disc space-y-1 pl-5 text-xs text-muted-foreground">
														{#each worktree.cleanup.reasons as reason (reason.code + reason.message)}
															<li>{lifecycleReasonText(reason)}</li>
														{/each}
													</ul>
													<p class="mt-2 text-xs text-muted-foreground">
														Candidate information only. No cleanup, deletion, branch removal, merge,
														checkout, or agent termination action is available.
													</p>
												</div>
												<div class="flex flex-wrap items-center gap-3 text-xs">
													<a
														class="font-medium text-primary hover:underline"
														href={agentsHref({ workspace: worktree.worktree_path })}
													>
														View associated agents ({worktree.associated_agents.length})
													</a>
													<a
														class="font-medium text-primary hover:underline"
														href={tasksHref({
															worktree: worktree.worktree_path,
															project: worktree.project_path
														})}
													>
														View associated tasks ({worktree.associated_tasks.length})
													</a>
												</div>
												{#if worktree.associated_agents.length > 0}
													<p class="font-mono text-xs break-all text-muted-foreground">
														Agents: {worktree.associated_agents.join(', ')}
													</p>
												{/if}
												{#if worktree.associated_tasks.length > 0}
													<ul class="space-y-1 text-xs text-muted-foreground">
														{#each worktree.associated_tasks as task (task.id)}
															<li>
																Task {task.id}: {task.status}{task.archived ? ' (archived)' : ''}
															</li>
														{/each}
													</ul>
												{/if}
											</div>
										</td>
									</tr>
								{/if}
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		{:else}
			<div
				class="overflow-x-auto rounded-lg border"
				role="region"
				aria-label="Published worktree metadata table"
			>
				<table class="w-full min-w-[40rem] border-collapse text-left text-xs">
					<caption class="sr-only">
						Published linked worktree metadata without lifecycle assessment
					</caption>
					<thead class="bg-muted/40 text-muted-foreground">
						<tr class="border-b">
							<th scope="col" class="px-3 py-2">Project</th>
							<th scope="col" class="px-3 py-2">Worktree / branch</th>
							<th scope="col" class="px-3 py-2">Working tree</th>
							<th scope="col" class="px-3 py-2">Commit</th>
						</tr>
					</thead>
					<tbody>
						{#each projectsWithWorktrees as project (project.path)}
							{#each project.worktrees as worktree (worktree.path)}
								<tr class="border-b align-top last:border-b-0">
									<td class="px-3 py-2">
										<div class="font-medium">{project.name}</div>
										<div class="font-mono text-[11px] break-all text-muted-foreground">
											{project.path}
										</div>
									</td>
									<td class="px-3 py-2">
										<div class="font-mono text-[11px] break-all">{worktree.path}</div>
										<div class="mt-1 flex items-center gap-1 text-muted-foreground">
											<GitBranch class="size-3" />
											{worktreeBranch(worktree)}
										</div>
									</td>
									<td class="px-3 py-2">
										<div class="flex flex-wrap gap-1">
											{#if worktree.working_tree.has_conflicts}
												<Badge variant="destructive">Conflicted</Badge>
											{:else if worktree.working_tree.clean}
												<Badge
													variant="outline"
													class="border-emerald-500/40 text-emerald-700 dark:text-emerald-400"
												>
													Clean
												</Badge>
											{:else}
												<Badge variant="secondary">Dirty</Badge>
											{/if}
											<Badge variant="outline">Staged: {worktree.working_tree.staged}</Badge>
											<Badge variant="outline">Unstaged: {worktree.working_tree.unstaged}</Badge>
											<Badge variant="outline">Untracked: {worktree.working_tree.untracked}</Badge>
											<Badge variant="outline">
												Conflicted: {worktree.working_tree.conflicted}
											</Badge>
										</div>
									</td>
									<td class="px-3 py-2 font-mono text-[11px] text-muted-foreground">
										{#if worktree.head_commit}
											<span title={worktree.head_commit}>@{shortCommit(worktree.head_commit)}</span>
										{:else}
											Unknown
										{/if}
									</td>
								</tr>
							{/each}
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}

	<ManualWorkspaceGuidance />
</div>

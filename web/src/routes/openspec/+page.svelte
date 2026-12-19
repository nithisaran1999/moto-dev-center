<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FileText from '@lucide/svelte/icons/file-text';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import { openspec, type OpenSpecChange, type OpenSpecChangeState } from '#lib/openspec.svelte';
	import {
		workspaceStateLabel,
		workspaceStateMessage,
		workspaceUiState
	} from '#lib/workspace-metadata';

	const snapshot = $derived(openspec.status?.snapshot ?? null);
	const freshness = $derived(openspec.status?.freshness ?? 'unavailable');
	const connected = $derived(openspec.status?.collector.connected ?? false);
	const initialLoading = $derived(
		openspec.loading && openspec.status === null && openspec.error === null
	);
	const changeList = $derived(snapshot?.changes ?? []);
	const activeCount = $derived(changeList.filter((change) => change.state !== 'archived').length);
	const archivedCount = $derived(changeList.filter((change) => change.state === 'archived').length);
	const workspace = $derived(openspec.status?.workspace_metadata ?? null);
	const workspaceState = $derived(
		workspace
			? workspaceUiState(
					workspace,
					snapshot !== null,
					changeList.length,
					snapshot?.truncated ?? false
				)
			: null
	);
	const workspaceMessage = $derived(workspaceStateMessage(workspaceState, workspace));

	onMount(() => {
		openspec.start();
		return () => openspec.stop();
	});

	function formatTimestamp(unixMs: number): string {
		return new Date(unixMs).toLocaleString();
	}

	function progressPercent(change: OpenSpecChange): number {
		return Math.min(100, Math.max(0, Math.round(change.progress_percent)));
	}

	function stateLabel(state: OpenSpecChangeState): string {
		switch (state) {
			case 'planning':
				return 'Planning';
			case 'implementation':
				return 'Implementation';
			case 'tasks_complete':
				return 'Tasks complete';
			case 'archived':
				return 'Archived';
		}
	}

	function stateBadgeClass(state: OpenSpecChangeState): string {
		switch (state) {
			case 'planning':
				return 'border-muted-foreground/40 text-muted-foreground';
			case 'implementation':
				return 'border-sky-500/40 text-sky-700 dark:text-sky-400';
			case 'tasks_complete':
				return 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400';
			case 'archived':
				return 'border-amber-500/40 text-amber-700 dark:text-amber-400';
		}
	}

	function workspaceKindLabel(kind: OpenSpecChange['workspace']['workspace_kind']): string {
		return kind === 'main_worktree' ? 'Main worktree' : 'Linked worktree';
	}

	function branchLabel(change: OpenSpecChange): string {
		if (change.workspace.detached_head || !change.workspace.branch) {
			return 'Detached HEAD';
		}
		return change.workspace.branch;
	}

	function artifactEntries(change: OpenSpecChange): { label: string; available: boolean }[] {
		return [
			{ label: 'Proposal', available: change.artifacts.proposal },
			{ label: 'Design', available: change.artifacts.design },
			{ label: 'Specs', available: change.artifacts.specs },
			{ label: 'Tasks', available: change.artifacts.tasks }
		];
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">OpenSpec</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only OpenSpec change progress across discovered projects and worktrees.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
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
			{#if workspace && workspaceStateLabel(workspaceState)}
				<Badge
					variant={workspaceState === 'disabled' || workspaceState === 'unavailable'
						? 'destructive'
						: 'outline'}
				>
					{workspaceStateLabel(workspaceState)}
				</Badge>
			{/if}
			{#if openspec.status}
				<Badge
					variant={freshness === 'stale' ? 'destructive' : 'secondary'}
					title={freshness === 'stale' ? 'Cached OpenSpec snapshot is stale' : undefined}
				>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={openspec.loading}
				onclick={() => openspec.refresh()}
			>
				<RefreshCw class={openspec.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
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

	{#if openspec.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					OpenSpec request failed
				</CardTitle>
				<CardDescription>{openspec.error}</CardDescription>
			</CardHeader>
		</Card>
	{/if}

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading OpenSpec changes…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					OpenSpec changes unavailable
				</CardTitle>
				<CardDescription>
					{#if workspaceState === 'disabled'}
						Workspace metadata bridge is not configured; OpenSpec visibility is unavailable rather
						than an empty change list.
					{:else if workspaceState === 'unavailable'}
						The workspace publisher snapshot is unavailable or unsafe. No claim is made that zero
						OpenSpec changes exist.
					{:else}
						No OpenSpec snapshot is available yet. Ensure the workspace publisher or collector is
						running and configured workspaces are available.
					{/if}
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if openspec.status?.collector.last_error}
					<p class="text-destructive">
						{openspec.status.collector.last_error}
					</p>
				{:else if openspec.status}
					<p class="text-muted-foreground">
						Freshness: {freshness}. Wait for the next collector refresh or check collector
						connectivity.
					</p>
				{:else}
					<p class="text-muted-foreground">
						The API could not be reached. Start the backend and retry.
					</p>
				{/if}
				<Button
					variant="outline"
					size="sm"
					disabled={openspec.loading}
					onclick={() => openspec.refresh()}
				>
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else}
		<div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
			<span>
				{changeList.length}
				{changeList.length === 1 ? 'change' : 'changes'} discovered
			</span>
			<span>{activeCount} active</span>
			<span>{archivedCount} archived</span>
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			{#if openspec.status?.snapshot_age_seconds !== null && openspec.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {openspec.status.snapshot_age_seconds}s</span>
			{/if}
		</div>

		{#if snapshot.environment === 'container'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container provenance: this data was collected inside a container. It is not actual host
					workspace data.
				</CardContent>
			</Card>
		{/if}

		{#if !connected}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing the last cached OpenSpec snapshot
						{#if openspec.status?.collector.last_error}
							after error: {openspec.status.collector.last_error}
						{:else}
							while the collector is unreachable.
						{/if}
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if freshness === 'stale'}
			<Card class="border-destructive/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium text-destructive">Stale OpenSpec snapshot</p>
					<p class="mt-1 text-muted-foreground">
						The last successful refresh was
						{openspec.status?.snapshot_age_seconds ?? 'several'} seconds ago, beyond the configured stale
						threshold.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if snapshot.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					OpenSpec results were truncated by configured collection or response-size bounds. Not all
					changes or task counts may be listed.
				</CardContent>
			</Card>
		{/if}

		{#if changeList.length === 0}
			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2">
						<FileText class="size-4" />
						No OpenSpec changes discovered
					</CardTitle>
					<CardDescription>
						No OpenSpec changes were discovered in configured project workspaces. Ensure
						<code class="font-mono text-xs">MOTO_PROJECT_ROOTS</code> includes repositories with
						<code class="font-mono text-xs">openspec/changes</code> directories and that the collector
						has refreshed.
					</CardDescription>
				</CardHeader>
			</Card>
		{:else}
			<div class="grid gap-4">
				{#each changeList as change (`${change.workspace.project_path}:${change.workspace.workspace_path}:${change.name}`)}
					<Card>
						<CardHeader>
							<div class="flex flex-wrap items-start justify-between gap-3">
								<div class="min-w-0 space-y-1">
									<CardTitle class="flex flex-wrap items-center gap-2 text-base">
										<FileText class="size-4" />
										<span class="break-all">{change.name}</span>
										<Badge variant="outline" class={stateBadgeClass(change.state)}>
											{stateLabel(change.state)}
										</Badge>
										<Badge variant="secondary">
											{workspaceKindLabel(change.workspace.workspace_kind)}
										</Badge>
									</CardTitle>
									<CardDescription class="flex flex-wrap items-center gap-2 text-xs">
										<FolderKanban class="size-3.5" />
										<span>{change.workspace.project_name}</span>
										<code class="font-mono break-all">{change.workspace.project_path}</code>
									</CardDescription>
								</div>
								<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
									<GitBranch class="size-3.5" />
									<span>{branchLabel(change)}</span>
								</div>
							</div>
						</CardHeader>
						<CardContent class="space-y-4 text-sm">
							<div class="space-y-1">
								<p class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
									Workspace
								</p>
								<p class="font-mono text-xs break-all">{change.workspace.workspace_path}</p>
							</div>

							<div class="flex flex-wrap gap-2">
								{#each artifactEntries(change) as artifact (artifact.label)}
									<Badge
										variant="outline"
										class={artifact.available
											? 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400'
											: 'border-muted-foreground/40 text-muted-foreground'}
									>
										{artifact.label}: {artifact.available ? 'available' : 'missing'}
									</Badge>
								{/each}
							</div>

							<div class="space-y-2">
								<div class="flex flex-wrap items-center justify-between gap-2 text-xs">
									<span class="font-medium">
										{change.completed_tasks} / {change.total_tasks} tasks
									</span>
									<span class="text-muted-foreground">{progressPercent(change)}%</span>
								</div>
								<div
									class="h-2 w-full overflow-hidden rounded-full bg-muted"
									role="progressbar"
									aria-label={`${change.name} task progress`}
									aria-valuemin="0"
									aria-valuemax="100"
									aria-valuenow={progressPercent(change)}
								>
									<div
										class="h-full rounded-full bg-primary transition-all"
										style={`width: ${progressPercent(change)}%`}
									></div>
								</div>
								{#if change.state === 'tasks_complete'}
									<p class="text-xs text-muted-foreground">
										All tasks are checked. This does not indicate the branch is merged or deployed.
									</p>
								{/if}
							</div>
						</CardContent>
					</Card>
				{/each}
			</div>
		{/if}
	{/if}
</div>

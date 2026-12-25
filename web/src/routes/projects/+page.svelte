<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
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
	import { projects, type ProjectWorktree, type RemoteProvider } from '#lib/projects.svelte';
	import {
		workspaceStateLabel,
		workspaceStateMessage,
		workspaceUiState
	} from '#lib/workspace-metadata';

	const snapshot = $derived(projects.status?.snapshot ?? null);
	const freshness = $derived(projects.status?.freshness ?? 'unavailable');
	const connected = $derived(projects.status?.collector.connected ?? false);
	const initialLoading = $derived(
		projects.loading && projects.status === null && projects.error === null
	);
	const projectList = $derived(snapshot?.projects ?? []);
	const workspace = $derived(projects.status?.workspace_metadata ?? null);
	const workspaceState = $derived(
		workspace
			? workspaceUiState(
					workspace,
					snapshot !== null,
					projectList.length,
					snapshot?.truncated ?? false
				)
			: null
	);
	const workspaceMessage = $derived(workspaceStateMessage(workspaceState, workspace));

	onMount(() => {
		projects.start();
		return () => projects.stop();
	});

	function providerLabel(provider: RemoteProvider): string {
		switch (provider) {
			case 'github':
				return 'GitHub';
			case 'gitlab':
				return 'GitLab';
			case 'other':
				return 'Other remote';
			default:
				return 'Unknown remote';
		}
	}

	function formatTimestamp(unixMs: number): string {
		return new Date(unixMs).toLocaleString();
	}

	function shortCommit(commit: string): string {
		return commit.slice(0, 10);
	}

	function worktreeLabel(worktree: ProjectWorktree): string {
		if (worktree.detached_head || !worktree.branch) {
			return 'Detached HEAD';
		}
		return worktree.branch;
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Projects</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only discovery of local Git repositories and linked worktrees.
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
			{#if projects.status}
				<Badge
					variant={freshness === 'stale' ? 'destructive' : 'secondary'}
					title={freshness === 'stale' ? 'Cached project snapshot is stale' : undefined}
				>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={projects.loading}
				onclick={() => projects.refresh()}
			>
				<RefreshCw class={projects.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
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

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading discovered projects…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					Projects unavailable
				</CardTitle>
				<CardDescription>
					{#if workspaceState === 'disabled'}
						Workspace metadata bridge is not configured. Enable the workspace publisher and bridge
						to discover projects under the configured project roots.
					{:else if workspaceState === 'unavailable'}
						The workspace publisher snapshot is unavailable or unsafe. No projects are being shown;
						this is not an empty project list.
					{:else}
						No project discovery snapshot is available from the collector yet. Ensure the collector
						or workspace publisher is running and configured roots are available.
					{/if}
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if projects.status?.collector.last_error}
					<p class="text-destructive">
						{projects.status.collector.last_error}
					</p>
				{:else if projects.status}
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
					disabled={projects.loading}
					onclick={() => projects.refresh()}
				>
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else if snapshot.projects.length === 0}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<FolderKanban class="size-4" />
					No projects discovered
				</CardTitle>
				<CardDescription>
					No Git repositories were found under the configured project roots. This is an active empty
					result from the workspace publisher or collector configuration.
				</CardDescription>
			</CardHeader>
		</Card>
	{:else}
		<div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
			<span>
				{projectList.length}
				{projectList.length === 1 ? 'project' : 'projects'} discovered
			</span>
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			{#if projects.status?.snapshot_age_seconds !== null && projects.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {projects.status.snapshot_age_seconds}s</span>
			{/if}
		</div>

		{#if snapshot.environment === 'container'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container provenance: this data was collected inside a container. It is not actual host
					project data.
				</CardContent>
			</Card>
		{/if}

		{#if !connected}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing the last cached project snapshot
						{#if projects.status?.collector.last_error}
							after error: {projects.status.collector.last_error}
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
					<p class="font-medium text-destructive">Stale project snapshot</p>
					<p class="mt-1 text-muted-foreground">
						The last successful refresh was
						{projects.status?.snapshot_age_seconds ?? 'several'} seconds ago, beyond the configured stale
						threshold.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if snapshot.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Discovery results were truncated by the configured scan, count, time, or response-size
					bounds. Not all repositories may be listed.
				</CardContent>
			</Card>
		{/if}

		<div class="grid gap-4">
			{#each snapshot.projects as project (project.path)}
				<Card>
					<CardHeader>
						<div class="flex flex-wrap items-start justify-between gap-3">
							<div class="min-w-0">
								<CardTitle class="flex flex-wrap items-center gap-2 text-base">
									<FolderKanban class="size-4" />
									<span class="break-all">{project.name}</span>
									<Badge variant="outline">{providerLabel(project.remote.provider)}</Badge>
									{#if project.working_tree.has_conflicts}
										<Badge variant="destructive">Conflicted</Badge>
									{:else if project.working_tree.clean}
										<Badge
											variant="outline"
											class="border-emerald-500/40 text-emerald-700 dark:text-emerald-400"
										>
											Clean
										</Badge>
									{:else}
										<Badge variant="secondary">Dirty</Badge>
									{/if}
								</CardTitle>
								<CardDescription class="mt-1 font-mono text-xs break-all">
									{project.path}
								</CardDescription>
							</div>
							<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
								<GitBranch class="size-3.5" />
								<span>
									{#if project.detached_head || !project.branch}
										Detached HEAD
									{:else}
										{project.branch}
									{/if}
								</span>
								<span class="font-mono" title={project.head_commit}>
									@{shortCommit(project.head_commit)}
								</span>
							</div>
						</div>
					</CardHeader>
					<CardContent class="space-y-3 text-sm">
						<div class="flex flex-wrap gap-2 text-xs">
							<Badge variant="outline">Staged: {project.working_tree.staged}</Badge>
							<Badge variant="outline">Unstaged: {project.working_tree.unstaged}</Badge>
							<Badge variant="outline">Untracked: {project.working_tree.untracked}</Badge>
							<Badge variant="outline">Conflicted: {project.working_tree.conflicted}</Badge>
						</div>
						{#if project.remote.sanitized_url}
							<p class="text-xs text-muted-foreground">
								Remote:
								<code class="font-mono break-all">{project.remote.sanitized_url}</code>
							</p>
						{:else}
							<p class="text-xs text-muted-foreground">No usable remote configured.</p>
						{/if}

						{#if project.worktrees.length > 0}
							<div class="rounded-lg border bg-muted/30 p-3">
								<p class="mb-2 text-xs font-medium tracking-wide text-muted-foreground uppercase">
									Linked worktrees ({project.worktrees.length})
								</p>
								<ul class="space-y-2">
									{#each project.worktrees as worktree (worktree.path)}
										<li
											class="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-background px-3 py-2 text-xs"
										>
											<span class="min-w-0 font-mono break-all">{worktree.path}</span>
											<span class="flex flex-wrap items-center gap-2 text-muted-foreground">
												<span class="flex items-center gap-1">
													<GitBranch class="size-3" />
													{worktreeLabel(worktree)}
												</span>
												{#if worktree.head_commit}
													<span class="font-mono" title={worktree.head_commit}>
														@{shortCommit(worktree.head_commit)}
													</span>
												{/if}
												{#if worktree.working_tree.has_conflicts}
													<Badge variant="destructive">Conflicted</Badge>
												{:else if worktree.working_tree.clean}
													<Badge variant="outline">Clean</Badge>
												{:else}
													<Badge variant="secondary">Dirty</Badge>
												{/if}
											</span>
										</li>
									{/each}
								</ul>
							</div>
						{/if}
					</CardContent>
				</Card>
			{/each}
		</div>
	{/if}

	<ManualWorkspaceGuidance />
</div>

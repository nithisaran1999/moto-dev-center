<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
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
	import { projects, type ProjectWorktree } from '#lib/projects.svelte';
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

	onMount(() => {
		projects.start();
		return () => projects.stop();
	});

	function formatTimestamp(unixMs: number): string {
		return new Date(unixMs).toLocaleString();
	}

	function shortCommit(commit: string): string {
		return commit.slice(0, 10);
	}

	function worktreeBranch(worktree: ProjectWorktree): string {
		if (worktree.detached_head || !worktree.branch) {
			return 'Detached HEAD';
		}
		return worktree.branch;
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Worktrees</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only linked Git worktrees from published project metadata.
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
				Loading linked worktrees…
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
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else if worktreeCount === 0}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<FolderKanban class="size-4" />
					No linked worktrees
				</CardTitle>
				<CardDescription>
					{#if workspaceState === 'stale'}
						{workspaceMessage}
					{:else}
						The active project snapshot contains no linked worktrees for
						{projectList.length}
						{projectList.length === 1 ? 'project' : 'projects'}.
					{/if}
				</CardDescription>
			</CardHeader>
		</Card>
	{:else}
		<div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
			<span>
				{worktreeCount}
				{worktreeCount === 1 ? 'linked worktree' : 'linked worktrees'} across
				{projectsWithWorktrees.length}
				{projectsWithWorktrees.length === 1 ? 'project' : 'projects'}
			</span>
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

		<div class="grid gap-4">
			{#each projectsWithWorktrees as project (project.path)}
				<Card>
					<CardHeader>
						<CardTitle class="flex flex-wrap items-center gap-2 text-base">
							<FolderKanban class="size-4" />
							<span class="break-all">{project.name}</span>
							<Badge variant="outline">
								{project.worktrees.length}
								{project.worktrees.length === 1 ? 'worktree' : 'worktrees'}
							</Badge>
						</CardTitle>
						<CardDescription class="font-mono text-xs break-all">
							{project.path}
						</CardDescription>
					</CardHeader>
					<CardContent>
						<ul class="space-y-2">
							{#each project.worktrees as worktree (worktree.path)}
								<li class="rounded-md border bg-muted/20 p-3 text-sm">
									<div class="flex flex-wrap items-start justify-between gap-2">
										<div class="min-w-0">
											<p class="font-mono text-xs break-all">{worktree.path}</p>
											<p
												class="mt-1 flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
											>
												<GitBranch class="size-3" />
												<span>{worktreeBranch(worktree)}</span>
												{#if worktree.head_commit}
													<span class="font-mono" title={worktree.head_commit}>
														@{shortCommit(worktree.head_commit)}
													</span>
												{/if}
											</p>
										</div>
										<div class="flex flex-wrap gap-2">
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
										</div>
									</div>
									<div class="mt-2 flex flex-wrap gap-2 text-xs">
										<Badge variant="outline">Staged: {worktree.working_tree.staged}</Badge>
										<Badge variant="outline">Unstaged: {worktree.working_tree.unstaged}</Badge>
										<Badge variant="outline">Untracked: {worktree.working_tree.untracked}</Badge>
										<Badge variant="outline">Conflicted: {worktree.working_tree.conflicted}</Badge>
									</div>
								</li>
							{/each}
						</ul>
					</CardContent>
				</Card>
			{/each}
		</div>
	{/if}
</div>

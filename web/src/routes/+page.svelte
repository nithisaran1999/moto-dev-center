<script lang="ts">
	import { onMount } from 'svelte';
	import AlertTriangle from '@lucide/svelte/icons/alert-triangle';
	import Bot from '@lucide/svelte/icons/bot';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Cpu from '@lucide/svelte/icons/cpu';
	import FileText from '@lucide/svelte/icons/file-text';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import HardDrive from '@lucide/svelte/icons/hard-drive';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Server from '@lucide/svelte/icons/server';
	import Thermometer from '@lucide/svelte/icons/thermometer';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import UsageBar from '#lib/components/usage-bar.svelte';
	import {
		buildDashboardView,
		DASHBOARD_LINKS,
		environmentLabelFor,
		previewItems,
		type AvailabilityKind,
		type SummaryCard
	} from '#lib/dashboard';
	import { agents } from '#lib/agents.svelte';
	import { containers } from '#lib/containers.svelte';
	import { health } from '#lib/health.svelte';
	import { formatTimestamp, type SnapshotFreshness } from '#lib/infrastructure';
	import { openspec } from '#lib/openspec.svelte';
	import { projects } from '#lib/projects.svelte';
	import { system } from '#lib/system.svelte';

	const model = $derived(
		buildDashboardView({
			healthState: health.state,
			system: { status: system.status, error: system.error, loading: system.loading },
			containers: {
				status: containers.status,
				error: containers.error,
				loading: containers.loading
			},
			projects: { status: projects.status, error: projects.error, loading: projects.loading },
			agents: { status: agents.status, error: agents.error, loading: agents.loading },
			openspec: { status: openspec.status, error: openspec.error, loading: openspec.loading }
		})
	);

	onMount(() => {
		system.start();
		containers.start();
		projects.start();
		agents.start();
		openspec.start();
		return () => {
			system.stop();
			containers.stop();
			projects.stop();
			agents.stop();
			openspec.stop();
		};
	});

	async function refreshAll() {
		await Promise.allSettled([
			system.refresh(),
			containers.refresh(),
			projects.refresh(),
			agents.refresh(),
			openspec.refresh(),
			health.check()
		]);
	}

	async function retrySource(key: SummaryCard['key']) {
		switch (key) {
			case 'projects':
			case 'worktrees':
				await projects.refresh();
				break;
			case 'agents':
				await agents.refresh();
				break;
			case 'openspec':
				await openspec.refresh();
				break;
			case 'containers':
				await containers.refresh();
				break;
		}
	}

	function availabilityLabel(availability: AvailabilityKind): string {
		switch (availability) {
			case 'available':
				return 'Available';
			case 'empty':
				return 'Empty';
			case 'partial':
				return 'Partial';
			case 'stale':
				return 'Stale';
			case 'disabled':
				return 'Disabled';
			case 'unsupported':
				return 'Unsupported';
			case 'not_applicable':
				return 'Not applicable';
			default:
				return 'Unavailable';
		}
	}

	function availabilityVariant(
		availability: AvailabilityKind
	): 'default' | 'secondary' | 'destructive' | 'outline' {
		switch (availability) {
			case 'available':
				return 'secondary';
			case 'partial':
			case 'stale':
			case 'disabled':
			case 'unsupported':
			case 'not_applicable':
				return 'outline';
			default:
				return 'destructive';
		}
	}

	function freshnessLabel(freshness: SnapshotFreshness): string {
		switch (freshness) {
			case 'fresh':
				return 'Fresh';
			case 'stale':
				return 'Stale';
			default:
				return 'Unavailable';
		}
	}

	function branchLabel(branch: string | null, detachedHead: boolean): string {
		if (detachedHead || !branch) {
			return 'Detached HEAD';
		}
		return branch;
	}

	function agentStateLabel(state: string): string {
		return state.charAt(0).toUpperCase() + state.slice(1);
	}

	function openspecStateLabel(state: string): string {
		switch (state) {
			case 'planning':
				return 'Planning';
			case 'implementation':
				return 'Implementation';
			case 'tasks_complete':
				return 'Tasks complete';
			default:
				return 'Archived';
		}
	}

	function workspaceKindLabel(kind: string): string {
		return kind === 'linked_worktree' ? 'Linked worktree' : 'Main worktree';
	}

	function isCardLoading(card: SummaryCard): boolean {
		return card.loading && card.value === 'Loading…';
	}

	function isCountValue(value: string): boolean {
		return /^\d+$/.test(value);
	}

	const systemView = $derived(model.infrastructure.system);
	const systemSnapshot = $derived(systemView.snapshot);
	const dirtyPreview = $derived(previewItems(model.activeDevelopment.dirty.items));
	const agentsPreview = $derived(previewItems(model.activeDevelopment.agents.items));
	const openspecPreview = $derived(previewItems(model.activeDevelopment.openspec.items));
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Overview</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only developer control dashboard aggregating real API status for projects, agents,
				OpenSpec, system resources, and containers.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			{#if model.anyLoading}
				<Badge variant="secondary" class="gap-1">
					<LoaderCircle class="size-3 animate-spin" />
					Refreshing
				</Badge>
			{/if}
			<Button variant="outline" size="sm" onclick={refreshAll}>
				<RefreshCw class={model.anyLoading ? 'size-3.5 animate-spin' : 'size-3.5'} />
				Refresh all
			</Button>
		</div>
	</div>

	{#if model.provenance.containsContainerData}
		<Card class="border-amber-500/40">
			<CardContent
				class="flex flex-wrap items-center gap-2 py-3 text-sm text-amber-800 dark:text-amber-300"
			>
				<AlertTriangle class="size-4 shrink-0" />
				<span>
					Contains container-collected data. Container-scoped values are not native host
					measurements.
				</span>
				{#if model.provenance.hasMixedProvenance}
					<Badge variant="outline">Mixed host and container provenance</Badge>
				{/if}
			</CardContent>
		</Card>
	{/if}

	<div class="grid items-start gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-5">
		{#each model.summary.cards as card (card.key)}
			<Card size="sm">
				<CardHeader class="space-y-1">
					<CardDescription class="flex flex-wrap items-center justify-between gap-2">
						<span>{card.label}</span>
						{#if card.availability !== 'available'}
							<Badge variant={availabilityVariant(card.availability)}>
								{availabilityLabel(card.availability)}
							</Badge>
						{/if}
					</CardDescription>
					<CardTitle
						class={isCardLoading(card) || !isCountValue(card.value)
							? 'flex items-center gap-2 text-lg tabular-nums'
							: 'text-2xl tabular-nums'}
					>
						{#if isCardLoading(card)}
							<LoaderCircle class="size-4 animate-spin" />
							<span>Loading…</span>
						{:else}
							<span class="break-words">{card.value}</span>
						{/if}
					</CardTitle>
				</CardHeader>
				<CardContent class="space-y-2">
					<p class="text-xs break-words text-muted-foreground">{card.detail}</p>
					<div class="flex flex-wrap items-center justify-between gap-2">
						{#if card.provenance}
							<Badge variant="outline" class="text-[10px]">
								{environmentLabelFor(card.provenance)}
							</Badge>
						{/if}
						<a
							href={card.href}
							class="text-xs font-medium text-primary underline-offset-4 hover:underline"
						>
							Open
						</a>
					</div>
					{#if card.canRetry}
						<Button variant="outline" size="sm" onclick={() => retrySource(card.key)}>Retry</Button>
					{/if}
				</CardContent>
			</Card>
		{/each}
	</div>

	<div class="space-y-3">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<h2 class="text-lg font-semibold">Attention required</h2>
			{#if model.attention.items.length > 0}
				<Badge variant="destructive">
					{model.attention.items.length}
					{model.attention.items.length === 1 ? 'item' : 'items'}
				</Badge>
			{/if}
		</div>
		{#if model.attention.items.length === 0}
			<Card>
				<CardContent class="py-4 text-sm text-muted-foreground">
					{#if model.attention.complete}
						No concerns reported by available sources.
					{:else}
						No concerns reported by currently available sources.
					{/if}
				</CardContent>
			</Card>
		{:else}
			<Card>
				<CardContent class="divide-y p-0">
					{#each model.attention.items as item, index (`${item.kind}:${item.title}:${index}`)}
						<div class="flex flex-wrap items-start justify-between gap-3 px-4 py-3 text-sm">
							<div class="min-w-0 space-y-1">
								<div class="flex flex-wrap items-center gap-2">
									{#if item.severity === 'destructive'}
										<CircleX class="size-4 shrink-0 text-destructive" />
									{:else}
										<AlertTriangle class="size-4 shrink-0 text-amber-600 dark:text-amber-400" />
									{/if}
									<span class="font-medium break-words">{item.title}</span>
								</div>
								<p class="text-xs break-words text-muted-foreground">{item.detail}</p>
							</div>
							{#if item.href}
								<a
									href={item.href}
									class="text-xs font-medium text-primary underline-offset-4 hover:underline"
								>
									View
								</a>
							{/if}
						</div>
					{/each}
				</CardContent>
			</Card>
		{/if}
	</div>

	<div class="space-y-3">
		<h2 class="text-lg font-semibold">Active development</h2>
		<div class="grid items-start gap-4 md:grid-cols-2 xl:grid-cols-3">
			<Card>
				<CardHeader>
					<div class="flex flex-wrap items-start justify-between gap-2">
						<div class="min-w-0">
							<CardTitle class="flex items-center gap-2 text-base">
								<FolderKanban class="size-4" />
								Uncommitted changes
							</CardTitle>
							<CardDescription>{model.activeDevelopment.dirty.detail}</CardDescription>
						</div>
						<div class="flex flex-wrap items-center gap-1">
							{#if model.activeDevelopment.dirty.provenance}
								<Badge variant="outline">
									{environmentLabelFor(model.activeDevelopment.dirty.provenance)}
								</Badge>
							{/if}
							{#if model.activeDevelopment.dirty.truncated}
								<Badge variant="destructive">Truncated</Badge>
							{/if}
						</div>
					</div>
				</CardHeader>
				<CardContent class="space-y-3 text-sm">
					{#if model.activeDevelopment.dirty.loading && model.activeDevelopment.dirty.provenance === null}
						<p class="flex items-center gap-2 text-muted-foreground">
							<LoaderCircle class="size-4 animate-spin" />
							Loading projects…
						</p>
					{:else if model.activeDevelopment.dirty.availability === 'unavailable'}
						<div class="space-y-2">
							<p class="flex items-start gap-2 text-destructive">
								<CircleX class="mt-0.5 size-4 shrink-0" />
								<span>{model.activeDevelopment.dirty.detail}</span>
							</p>
							<Button
								variant="outline"
								size="sm"
								disabled={projects.loading}
								onclick={() => projects.refresh()}
							>
								Retry
							</Button>
						</div>
					{:else if model.activeDevelopment.dirty.items.length === 0}
						<p class="text-muted-foreground">{model.activeDevelopment.dirty.detail}</p>
					{:else}
						<ul class="space-y-2">
							{#each dirtyPreview as item (`${item.kind}:${item.path}`)}
								<li class="rounded-md border bg-muted/30 px-3 py-2 text-xs">
									<div class="flex flex-wrap items-center justify-between gap-2">
										<span class="font-medium break-all">
											{item.projectName}
											{item.kind === 'worktree' ? ' · linked worktree' : ''}
										</span>
										<span class="flex flex-wrap items-center gap-1">
											{#if item.kind === 'worktree'}
												<Badge variant="secondary">Worktree</Badge>
											{/if}
											{#if item.hasConflicts || item.conflicted > 0}
												<Badge variant="destructive">Conflicted</Badge>
											{/if}
										</span>
									</div>
									<p class="mt-1 font-mono break-all text-muted-foreground">
										{item.path}
									</p>
									<p class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-muted-foreground">
										<span class="flex items-center gap-1">
											<GitBranch class="size-3.5" />
											{branchLabel(item.branch, item.detachedHead)}
										</span>
										<span>
											Staged {item.staged} · Unstaged {item.unstaged} · Untracked {item.untracked}
											· Conflicted {item.conflicted}
										</span>
									</p>
								</li>
							{/each}
						</ul>
						{#if model.activeDevelopment.dirty.items.length > dirtyPreview.length}
							<p class="text-xs text-muted-foreground">
								Showing {dirtyPreview.length} of {model.activeDevelopment.dirty.items.length} items with
								uncommitted changes.
							</p>
						{/if}
					{/if}
					<div class="flex flex-wrap gap-3 text-xs">
						<a
							href={DASHBOARD_LINKS.projects}
							class="font-medium text-primary underline-offset-4 hover:underline"
						>
							View projects
						</a>
						<a
							href={DASHBOARD_LINKS.worktrees}
							class="font-medium text-primary underline-offset-4 hover:underline"
						>
							View worktrees
						</a>
					</div>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<div class="flex flex-wrap items-start justify-between gap-2">
						<div class="min-w-0">
							<CardTitle class="flex items-center gap-2 text-base">
								<Bot class="size-4" />
								Active agents
							</CardTitle>
							<CardDescription>{model.activeDevelopment.agents.detail}</CardDescription>
						</div>
						<div class="flex flex-wrap items-center gap-1">
							{#if model.activeDevelopment.agents.provenance}
								<Badge variant="outline">
									{environmentLabelFor(model.activeDevelopment.agents.provenance)}
								</Badge>
							{/if}
							{#if model.activeDevelopment.agents.truncated}
								<Badge variant="destructive">Truncated</Badge>
							{/if}
						</div>
					</div>
				</CardHeader>
				<CardContent class="space-y-3 text-sm">
					{#if model.activeDevelopment.agents.loading && model.activeDevelopment.agents.provenance === null}
						<p class="flex items-center gap-2 text-muted-foreground">
							<LoaderCircle class="size-4 animate-spin" />
							Loading agents…
						</p>
					{:else if model.activeDevelopment.agents.availability === 'unavailable'}
						<div class="space-y-2">
							<p class="flex items-start gap-2 text-destructive">
								<CircleX class="mt-0.5 size-4 shrink-0" />
								<span>{model.activeDevelopment.agents.detail}</span>
							</p>
							<Button
								variant="outline"
								size="sm"
								disabled={agents.loading}
								onclick={() => agents.refresh()}
							>
								Retry
							</Button>
						</div>
					{:else if model.activeDevelopment.agents.availability === 'disabled' || model.activeDevelopment.agents.availability === 'unsupported'}
						<p class="text-muted-foreground">{model.activeDevelopment.agents.detail}</p>
					{:else if model.activeDevelopment.agents.items.length === 0}
						<p class="text-muted-foreground">{model.activeDevelopment.agents.detail}</p>
					{:else}
						<ul class="space-y-2">
							{#each agentsPreview as item (`${item.agentType}:${item.sessionId}`)}
								<li class="rounded-md border bg-muted/30 px-3 py-2 text-xs">
									<div class="flex flex-wrap items-center justify-between gap-2">
										<span class="font-medium">{item.agentType}</span>
										<Badge variant="outline">{agentStateLabel(item.state)}</Badge>
									</div>
									<p class="mt-1 text-muted-foreground">
										{#if item.matchKind === 'unmatched'}
											Unassociated workspace
										{:else}
											{item.projectName ?? 'Unknown project'}
											{#if item.matchKind === 'worktree'}
												· linked worktree
											{/if}
										{/if}
									</p>
									<p class="mt-1 font-mono break-all text-muted-foreground">
										{item.workspacePath}
									</p>
									{#if item.worktreePath}
										<p class="mt-1 font-mono break-all text-muted-foreground">
											Worktree: {item.worktreePath}
										</p>
									{/if}
									{#if item.matchKind !== 'unmatched'}
										<p class="mt-1 flex items-center gap-1 text-muted-foreground">
											<GitBranch class="size-3.5" />
											{branchLabel(item.branch, false)}
										</p>
									{/if}
								</li>
							{/each}
						</ul>
						{#if model.activeDevelopment.agents.items.length > agentsPreview.length}
							<p class="text-xs text-muted-foreground">
								Showing {agentsPreview.length} of {model.activeDevelopment.agents.items.length} active
								agents.
							</p>
						{/if}
					{/if}
					<a
						href={DASHBOARD_LINKS.agents}
						class="text-xs font-medium text-primary underline-offset-4 hover:underline"
					>
						View agents
					</a>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<div class="flex flex-wrap items-start justify-between gap-2">
						<div class="min-w-0">
							<CardTitle class="flex items-center gap-2 text-base">
								<FileText class="size-4" />
								OpenSpec changes in progress
							</CardTitle>
							<CardDescription>{model.activeDevelopment.openspec.detail}</CardDescription>
						</div>
						<div class="flex flex-wrap items-center gap-1">
							{#if model.activeDevelopment.openspec.provenance}
								<Badge variant="outline">
									{environmentLabelFor(model.activeDevelopment.openspec.provenance)}
								</Badge>
							{/if}
							{#if model.activeDevelopment.openspec.truncated}
								<Badge variant="destructive">Truncated</Badge>
							{/if}
						</div>
					</div>
				</CardHeader>
				<CardContent class="space-y-3 text-sm">
					{#if model.activeDevelopment.openspec.loading && model.activeDevelopment.openspec.provenance === null}
						<p class="flex items-center gap-2 text-muted-foreground">
							<LoaderCircle class="size-4 animate-spin" />
							Loading OpenSpec changes…
						</p>
					{:else if model.activeDevelopment.openspec.availability === 'unavailable'}
						<div class="space-y-2">
							<p class="flex items-start gap-2 text-destructive">
								<CircleX class="mt-0.5 size-4 shrink-0" />
								<span>{model.activeDevelopment.openspec.detail}</span>
							</p>
							<Button
								variant="outline"
								size="sm"
								disabled={openspec.loading}
								onclick={() => openspec.refresh()}
							>
								Retry
							</Button>
						</div>
					{:else if model.activeDevelopment.openspec.items.length === 0}
						<p class="text-muted-foreground">{model.activeDevelopment.openspec.detail}</p>
					{:else}
						<ul class="space-y-2">
							{#each openspecPreview as item (`${item.projectPath}:${item.workspacePath}:${item.name}`)}
								<li class="rounded-md border bg-muted/30 px-3 py-2 text-xs">
									<div class="flex flex-wrap items-center justify-between gap-2">
										<span class="font-medium break-all">{item.name}</span>
										<Badge variant="outline">{openspecStateLabel(item.state)}</Badge>
									</div>
									<p class="mt-1 text-muted-foreground">
										{item.projectName} · {workspaceKindLabel(item.workspaceKind)}
									</p>
									<p class="mt-1 font-mono break-all text-muted-foreground">
										{item.workspacePath}
									</p>
									<div class="mt-2 space-y-1">
										<div
											class="flex flex-wrap items-center justify-between gap-2 text-muted-foreground"
										>
											<span>{item.completedTasks} / {item.totalTasks} tasks</span>
											<span>{item.progressPercent}%</span>
										</div>
										<div
											class="h-2 w-full overflow-hidden rounded-full bg-muted"
											role="progressbar"
											aria-label={`${item.name} task progress`}
											aria-valuemin="0"
											aria-valuemax="100"
											aria-valuenow={item.progressPercent}
										>
											<div
												class="h-full rounded-full bg-primary transition-all"
												style={`width: ${item.progressPercent}%`}
											></div>
										</div>
									</div>
									<p class="mt-1 flex items-center gap-1 text-muted-foreground">
										<GitBranch class="size-3.5" />
										{branchLabel(item.branch, item.detachedHead)}
									</p>
								</li>
							{/each}
						</ul>
						{#if model.activeDevelopment.openspec.items.length > openspecPreview.length}
							<p class="text-xs text-muted-foreground">
								Showing {openspecPreview.length} of {model.activeDevelopment.openspec.items.length} active
								changes. Incomplete changes are prioritized.
							</p>
						{/if}
					{/if}
					<a
						href={DASHBOARD_LINKS.openspec}
						class="text-xs font-medium text-primary underline-offset-4 hover:underline"
					>
						View OpenSpec
					</a>
				</CardContent>
			</Card>
		</div>
	</div>

	<div class="space-y-3">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<h2 class="text-lg font-semibold">Infrastructure overview</h2>
			<div class="flex flex-wrap items-center gap-2">
				{#if model.infrastructure.system.provenance}
					<Badge variant="outline">
						{environmentLabelFor(model.infrastructure.system.provenance)}
					</Badge>
				{/if}
				{#if systemView.connected !== null}
					<Badge variant={systemView.connected ? 'secondary' : 'destructive'}>
						{systemView.connected ? 'Collector connected' : 'Collector disconnected'}
					</Badge>
					<Badge variant={systemView.freshness === 'stale' ? 'destructive' : 'secondary'}>
						{freshnessLabel(systemView.freshness)}
					</Badge>
				{/if}
			</div>
		</div>

		{#if model.infrastructure.system.error}
			<Card class="border-destructive/40">
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<CircleX class="size-4 text-destructive" />
						System request failed
					</CardTitle>
					<CardDescription>{model.infrastructure.system.error}</CardDescription>
				</CardHeader>
				<CardContent>
					<Button
						variant="outline"
						size="sm"
						disabled={system.loading}
						onclick={() => system.refresh()}
					>
						Retry
					</Button>
				</CardContent>
			</Card>
		{/if}

		{#if systemView.loading && systemSnapshot === null}
			<Card>
				<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
					<LoaderCircle class="size-4 animate-spin" />
					Loading system resource metrics…
				</CardContent>
			</Card>
		{:else if systemSnapshot === null}
			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<CircleX class="size-4 text-destructive" />
						System metrics unavailable
					</CardTitle>
					<CardDescription>
						{model.infrastructure.system.collectorError ??
							'No system snapshot is available from the collector yet.'}
					</CardDescription>
				</CardHeader>
				<CardContent>
					<Button
						variant="outline"
						size="sm"
						disabled={system.loading}
						onclick={() => system.refresh()}
					>
						Retry
					</Button>
				</CardContent>
			</Card>
		{:else}
			{#if systemView.provenance === 'container'}
				<Card class="border-amber-500/40">
					<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
						Container-scoped data: CPU, memory, swap, and disk values describe this container's
						view, not actual native host resources.
					</CardContent>
				</Card>
			{/if}
			{#if systemView.cacheWarning === 'disconnected'}
				<Card class="border-amber-500/40">
					<CardContent class="py-4 text-sm">
						<p class="font-medium">Collector disconnected</p>
						<p class="mt-1 text-muted-foreground">
							Showing the last cached system snapshot
							{#if systemView.collectorError}
								after error: {systemView.collectorError}
							{/if}.
						</p>
					</CardContent>
				</Card>
			{/if}
			{#if systemView.cacheWarning === 'stale'}
				<Card class="border-destructive/40">
					<CardContent class="py-4 text-sm">
						<p class="font-medium text-destructive">Stale system snapshot</p>
						<p class="mt-1 text-muted-foreground">
							Last successful refresh was {systemView.snapshotAgeSeconds ?? 'several'} seconds ago.
						</p>
					</CardContent>
				</Card>
			{/if}
			{#if systemView.truncated}
				<Card class="border-amber-500/40">
					<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
						System results were truncated by collection or protocol limits. Mount and resource
						results may be partial.
					</CardContent>
				</Card>
			{/if}

			<div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
				<span>Collected {formatTimestamp(systemSnapshot.collectedAtUnixMs)}</span>
				<span>
					Sampled {formatTimestamp(systemSnapshot.sampleStartedAtUnixMs)} –
					{formatTimestamp(systemSnapshot.sampleCompletedAtUnixMs)}
				</span>
				{#if systemView.snapshotAgeSeconds !== null}
					<span>Snapshot age: {systemView.snapshotAgeSeconds}s</span>
				{/if}
			</div>

			<div class="grid items-start gap-3 md:grid-cols-2 xl:grid-cols-4">
				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<Server class="size-4" />
							Host identity
						</CardTitle>
						<CardDescription>
							Identity and uptime captured with this resource sample.
						</CardDescription>
					</CardHeader>
					<CardContent class="space-y-3 text-sm">
						<div class="flex justify-between gap-4">
							<span class="text-muted-foreground">Hostname</span>
							<span class="font-medium break-all">{systemSnapshot.hostname}</span>
						</div>
						<div class="flex justify-between gap-4">
							<span class="text-muted-foreground">Operating system</span>
							<span class="text-right">
								{systemSnapshot.osName}{systemSnapshot.osVersion
									? ` ${systemSnapshot.osVersion}`
									: ''}
							</span>
						</div>
						<div class="flex justify-between gap-4">
							<span class="text-muted-foreground">Uptime</span>
							<span>{systemSnapshot.uptimeFormatted}</span>
						</div>
					</CardContent>
				</Card>

				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<Cpu class="size-4" />
							CPU
						</CardTitle>
						<CardDescription>
							{systemSnapshot.cpuModel ?? 'CPU model unavailable'} ·
							{#if systemSnapshot.logicalCores.value !== null}
								{systemSnapshot.logicalCores.value} logical cores
							{:else}
								Logical core count
								{systemSnapshot.logicalCores.statusLabel.toLowerCase()}
							{/if}
						</CardDescription>
					</CardHeader>
					<CardContent class="space-y-4">
						<UsageBar
							label="Overall CPU utilization"
							value={systemSnapshot.cpuUsagePercent.value}
							status={systemSnapshot.cpuUsagePercent.status}
							detail={systemSnapshot.cpuUsagePercent.formatted ??
								systemSnapshot.cpuUsagePercent.statusLabel}
							reason={systemSnapshot.cpuUsagePercent.reason}
						/>
						<div class="text-sm">
							<span class="text-muted-foreground">Load averages (1 / 5 / 15 min)</span>
							{#if systemSnapshot.loadAverages.value}
								<p class="mt-1 font-medium">{systemSnapshot.loadAverages.formatted}</p>
							{:else}
								<p class="mt-1 text-muted-foreground">
									{systemSnapshot.loadAverages.statusLabel}
									{#if systemSnapshot.loadAverages.reason}
										· {systemSnapshot.loadAverages.reason}
									{/if}
								</p>
							{/if}
						</div>
						<div class="flex items-center gap-2 text-sm">
							<Thermometer class="size-4 text-muted-foreground" />
							<span class="text-muted-foreground">CPU temperature</span>
							{#if systemSnapshot.temperatureCelsius.value !== null}
								<span class="font-medium">
									{systemSnapshot.temperatureCelsius.formatted}
								</span>
							{:else}
								<span class="text-muted-foreground">
									{systemSnapshot.temperatureCelsius.statusLabel}
								</span>
							{/if}
						</div>
						{#if systemSnapshot.temperatureCelsius.value === null && systemSnapshot.temperatureCelsius.reason}
							<p class="text-xs text-muted-foreground">
								{systemSnapshot.temperatureCelsius.reason}
							</p>
						{/if}
					</CardContent>
				</Card>

				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<HardDrive class="size-4" />
							Memory and swap
						</CardTitle>
						<CardDescription>Kernel-reported physical memory and swap counters.</CardDescription>
					</CardHeader>
					<CardContent class="space-y-5">
						<UsageBar
							label="RAM used"
							value={systemSnapshot.memory.value?.used_percent ?? null}
							status={systemSnapshot.memory.status}
							detail={systemSnapshot.memory.formatted ?? systemSnapshot.memory.statusLabel}
							reason={systemSnapshot.memory.reason}
						/>
						{#if systemSnapshot.swap.notConfigured}
							<p class="text-sm text-muted-foreground">No swap configured.</p>
						{:else}
							<UsageBar
								label="Swap used"
								value={systemSnapshot.swap.value?.used_percent.value ?? null}
								status={systemSnapshot.swap.status}
								detail={systemSnapshot.swap.formatted ?? systemSnapshot.swap.statusLabel}
								reason={systemSnapshot.swap.reason}
							/>
						{/if}
					</CardContent>
				</Card>

				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<HardDrive class="size-4" />
							Configured disks
						</CardTitle>
						<CardDescription>
							Capacity measured independently for each configured absolute mount path.
						</CardDescription>
					</CardHeader>
					<CardContent class="space-y-5">
						{#if systemSnapshot.mounts.length === 0}
							<p class="text-sm text-muted-foreground">No mount points are configured.</p>
						{:else}
							{#each systemSnapshot.mounts as mount (mount.path)}
								<div class="space-y-1">
									<p class="font-mono text-xs break-all">{mount.path}</p>
									<UsageBar
										label={`Disk used on ${mount.path}`}
										value={mount.usage.value?.used_percent ?? null}
										status={mount.usage.status}
										detail={mount.usage.formatted ?? mount.usage.statusLabel}
										reason={mount.usage.reason}
									/>
								</div>
							{/each}
						{/if}
					</CardContent>
				</Card>
			</div>

			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<Server class="size-4" />
						Collector connectivity and freshness
					</CardTitle>
					<CardDescription>
						Each source uses its own collector cache, freshness threshold, and provenance.
					</CardDescription>
				</CardHeader>
				<CardContent class="space-y-2 text-sm">
					<div
						class="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/30 px-3 py-2"
					>
						<span class="font-medium">Backend API</span>
						<div class="flex flex-wrap items-center gap-2">
							<Badge
								variant={model.backend.availability === 'available' ? 'secondary' : 'destructive'}
							>
								{model.backend.label}
							</Badge>
							{#if health.lastCheckedAt}
								<span class="text-xs text-muted-foreground">
									Last checked {health.lastCheckedAt.toLocaleTimeString()}
								</span>
							{/if}
						</div>
					</div>
					{#each model.infrastructure.sources as sourceStatus (sourceStatus.key)}
						<div
							class="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/30 px-3 py-2"
						>
							<div class="min-w-0 space-y-1">
								<a
									href={sourceStatus.href}
									class="font-medium text-primary underline-offset-4 hover:underline"
								>
									{sourceStatus.label}
								</a>
								<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
									{#if sourceStatus.provenance}
										<span>{environmentLabelFor(sourceStatus.provenance)}</span>
									{/if}
									{#if sourceStatus.snapshotAgeSeconds !== null}
										<span>Age: {sourceStatus.snapshotAgeSeconds}s</span>
									{/if}
									{#if sourceStatus.error}
										<span class="text-destructive">{sourceStatus.error}</span>
									{:else if sourceStatus.collectorError}
										<span class="text-destructive">{sourceStatus.collectorError}</span>
									{/if}
								</div>
							</div>
							<div class="flex flex-wrap items-center gap-1">
								<Badge
									variant={sourceStatus.connected === true
										? 'secondary'
										: sourceStatus.connected === false
											? 'destructive'
											: 'outline'}
								>
									{sourceStatus.connected === true
										? 'Connected'
										: sourceStatus.connected === false
											? 'Disconnected'
											: 'Unknown'}
								</Badge>
								<Badge variant={sourceStatus.freshness === 'stale' ? 'destructive' : 'outline'}>
									{freshnessLabel(sourceStatus.freshness)}
								</Badge>
								{#if sourceStatus.truncated}
									<Badge variant="destructive">Truncated</Badge>
								{/if}
							</div>
						</div>
					{/each}
				</CardContent>
			</Card>
		{/if}
	</div>
</div>

<script lang="ts">
	import { onMount } from 'svelte';
	import AlertTriangle from '@lucide/svelte/icons/alert-triangle';
	import BarChart3 from '@lucide/svelte/icons/bar-chart-3';
	import Bot from '@lucide/svelte/icons/bot';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Cpu from '@lucide/svelte/icons/cpu';
	import FileText from '@lucide/svelte/icons/file-text';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import HardDrive from '@lucide/svelte/icons/hard-drive';
	import ListTodo from '@lucide/svelte/icons/list-todo';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Server from '@lucide/svelte/icons/server';
	import Thermometer from '@lucide/svelte/icons/thermometer';
	import { Button } from '#lib/components/ui/button';
	import { Card, CardContent } from '#lib/components/ui/card';
	import UsageBar from '#lib/components/usage-bar.svelte';
	import {
		buildDashboardView,
		DASHBOARD_LINKS,
		environmentLabelFor,
		previewItems,
		type ActiveAgentItem,
		type DailyFocusTaskItem
	} from '#lib/dashboard';
	import { DAILY_FOCUS_PREVIEW_LIMIT } from '#lib/dashboard-focus';
	import { agents } from '#lib/agents.svelte';
	import { aiUsage, defaultAiUsageQuery } from '#lib/ai-usage.svelte';
	import { containers } from '#lib/containers.svelte';
	import { dashboardTasks } from '#lib/dashboard-tasks.svelte';
	import { health } from '#lib/health.svelte';
	import { formatTimestamp } from '#lib/infrastructure';
	import { openspec } from '#lib/openspec.svelte';
	import { projects } from '#lib/projects.svelte';
	import { system } from '#lib/system.svelte';
	import { taskPriorityLabel, taskStatusLabel } from '#lib/tasks';

	let now = $state(new Date());

	const model = $derived(
		buildDashboardView(
			{
				healthState: health.state,
				system: { status: system.status, error: system.error, loading: system.loading },
				containers: {
					status: containers.status,
					error: containers.error,
					loading: containers.loading
				},
				projects: { status: projects.status, error: projects.error, loading: projects.loading },
				agents: { status: agents.status, error: agents.error, loading: agents.loading },
				openspec: { status: openspec.status, error: openspec.error, loading: openspec.loading },
				tasks: {
					status: dashboardTasks.status,
					error: dashboardTasks.error,
					featureError: dashboardTasks.featureError,
					loading: dashboardTasks.loading,
					lastUpdatedAt: dashboardTasks.lastUpdatedAt
				},
				aiUsage: {
					status: aiUsage.status,
					error: aiUsage.error,
					loading: aiUsage.loading,
					lastUpdatedAt: aiUsage.lastUpdatedAt
				}
			},
			now
		)
	);

	onMount(() => {
		system.start();
		containers.start();
		projects.start();
		agents.start();
		openspec.start();
		dashboardTasks.start();
		aiUsage.start(defaultAiUsageQuery());
		const clock = setInterval(() => {
			now = new Date();
		}, 30_000);
		return () => {
			system.stop();
			containers.stop();
			projects.stop();
			agents.stop();
			openspec.stop();
			dashboardTasks.stop();
			aiUsage.stop();
			clearInterval(clock);
		};
	});

	async function refreshAll() {
		await Promise.allSettled([
			system.refresh(),
			containers.refresh(),
			projects.refresh(),
			agents.refresh(),
			openspec.refresh(),
			dashboardTasks.refresh(),
			aiUsage.refresh(defaultAiUsageQuery()),
			health.check()
		]);
	}

	const systemView = $derived(model.infrastructure.system);
	const systemSnapshot = $derived(systemView.snapshot);
	const branchesPreview = $derived(previewItems(model.activeDevelopment.branches.items));
	const agentsPreview = $derived(previewItems(model.activeDevelopment.agents.items));
	const openspecPreview = $derived(previewItems(model.activeDevelopment.openspec.items));

	function freshnessLabel(freshness: string): string {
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

	function agentStateClass(state: string): string {
		switch (state) {
			case 'working':
				return 'font-medium text-foreground';
			case 'stale':
				return 'font-medium text-destructive';
			default:
				return 'text-muted-foreground';
		}
	}

	function agentLocationLabel(item: ActiveAgentItem): string {
		if (item.matchKind === 'unmatched') {
			return 'Unassociated workspace';
		}
		if (item.branch) {
			return branchLabel(item.branch, false);
		}
		if (item.worktreePath) {
			return item.worktreePath;
		}
		return item.projectName ?? 'Unknown project';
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

	function dueClass(item: DailyFocusTaskItem): string {
		if (item.dueDeltaDays !== null && item.dueDeltaDays < 0) {
			return 'text-destructive';
		}
		if (item.dueDeltaDays !== null && item.dueDeltaDays <= 1) {
			return 'text-amber-700 dark:text-amber-300';
		}
		return 'text-muted-foreground';
	}

	function serviceStatusClass(availability: string): string {
		switch (availability) {
			case 'available':
				return 'text-emerald-700 dark:text-emerald-400';
			case 'unavailable':
				return 'text-destructive';
			case 'stale':
				return 'text-amber-700 dark:text-amber-300';
			default:
				return 'text-muted-foreground';
		}
	}

	function providerStatusClass(availability: string): string {
		return availability === 'unavailable' ? 'text-destructive' : 'text-muted-foreground';
	}
</script>

<div class="space-y-3">
	<header class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Overview</h1>
			<p class="mt-0.5 text-xs text-muted-foreground">
				{now.toLocaleDateString(undefined, {
					weekday: 'short',
					year: 'numeric',
					month: 'short',
					day: 'numeric'
				})}
			</p>
		</div>
		<Button variant="outline" size="sm" onclick={refreshAll} disabled={model.anyLoading}>
			<RefreshCw class={model.anyLoading ? 'size-3.5 animate-spin' : 'size-3.5'} />
			Refresh all
		</Button>
	</header>

	{#if model.provenance.containsContainerData}
		<div
			class="flex flex-wrap items-center gap-2 rounded-lg border border-amber-500/40 bg-card px-3 py-2 text-xs text-amber-800 dark:text-amber-300"
			role="status"
		>
			<AlertTriangle class="size-4 shrink-0" />
			<span>
				Contains container-collected data; container-scoped values are not native host measurements.
			</span>
			{#if model.provenance.hasMixedProvenance}
				<span class="text-muted-foreground">Mixed host and container provenance</span>
			{/if}
		</div>
	{/if}

	{#if model.attention.items.length > 0}
		<section aria-labelledby="warnings-heading" class="space-y-1.5">
			<h2 id="warnings-heading" class="flex items-center gap-2 text-base font-semibold">
				<AlertTriangle class="size-4 text-amber-600 dark:text-amber-400" />
				Warnings
				<span class="text-xs font-normal text-muted-foreground">
					({model.attention.items.length})
				</span>
			</h2>
			<Card class="border-amber-500/40" size="sm">
				<CardContent class="divide-y p-0">
					{#each model.attention.items as item, index (`${item.kind}:${item.title}:${index}`)}
						<div class="flex items-start justify-between gap-3 px-3 py-2 text-xs">
							<div class="min-w-0 space-y-0.5">
								<p class="font-medium break-words">{item.title}</p>
								<p class="break-words text-muted-foreground">{item.detail}</p>
							</div>
							{#if item.href}
								<a
									href={item.href}
									class="shrink-0 rounded-sm text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
								>
									View
								</a>
							{/if}
						</div>
					{/each}
				</CardContent>
			</Card>
		</section>
	{/if}

	<section aria-labelledby="daily-focus-heading" class="space-y-1.5">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<div class="flex flex-wrap items-center gap-2">
				<h2 id="daily-focus-heading" class="flex items-center gap-2 text-base font-semibold">
					<ListTodo class="size-4" />
					Daily Focus
				</h2>
				{#if model.dailyFocus.partial}
					<span class="text-xs text-amber-700 dark:text-amber-300">Partial results</span>
				{/if}
				{#if model.dailyFocus.lastUpdatedAt}
					<span class="text-xs text-muted-foreground">
						Updated {model.dailyFocus.lastUpdatedAt.toLocaleTimeString()}
					</span>
				{/if}
			</div>
			<a
				href={DASHBOARD_LINKS.tasks}
				class="rounded-sm text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
			>
				View tasks
			</a>
		</div>
		<Card size="sm">
			<CardContent class="pt-3">
				{#if model.dailyFocus.loading && model.dailyFocus.totalActive === null && !model.dailyFocus.featureErrorCode}
					<p class="flex items-center gap-2 text-xs text-muted-foreground">
						<LoaderCircle class="size-4 animate-spin" />
						Loading tasks…
					</p>
				{:else if model.dailyFocus.featureErrorCode}
					<div class="space-y-1.5" role="status">
						<p class="text-sm font-medium">{model.dailyFocus.featureErrorTitle}</p>
						<p class="text-xs text-muted-foreground">{model.dailyFocus.featureErrorMessage}</p>
						{#if model.dailyFocus.canRetry}
							<Button
								variant="outline"
								size="xs"
								disabled={dashboardTasks.loading}
								onclick={() => dashboardTasks.refresh()}
							>
								Retry
							</Button>
						{/if}
					</div>
				{:else if model.dailyFocus.totalActive === null}
					<div class="space-y-1.5">
						<p class="flex items-start gap-2 text-xs text-destructive">
							<CircleX class="mt-0.5 size-4 shrink-0" />
							<span>{model.dailyFocus.detail}</span>
						</p>
						{#if model.dailyFocus.canRetry}
							<Button
								variant="outline"
								size="xs"
								disabled={dashboardTasks.loading}
								onclick={() => dashboardTasks.refresh()}
							>
								Retry
							</Button>
						{/if}
					</div>
				{:else}
					{#if model.dailyFocus.error}
						<div
							class="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-md border border-destructive/40 p-2 text-xs text-destructive"
							role="alert"
						>
							<span>{model.dailyFocus.error}</span>
							<Button
								variant="outline"
								size="xs"
								disabled={dashboardTasks.loading}
								onclick={() => dashboardTasks.refresh()}
							>
								Retry
							</Button>
						</div>
					{/if}
					{#if model.dailyFocus.availability === 'empty'}
						<p class="text-xs text-muted-foreground">
							No active tasks.
							<a
								href={DASHBOARD_LINKS.tasks}
								class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							>
								Open Tasks
							</a>
						</p>
					{:else}
						<div class="grid items-start gap-x-4 gap-y-3 sm:grid-cols-2 xl:grid-cols-4">
							{#each model.dailyFocus.groups as group (group.key)}
								<div class="min-w-0 space-y-1">
									<div class="flex items-center justify-between gap-2">
										<h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
											{group.label}
										</h3>
										<span class="text-xs text-muted-foreground tabular-nums">{group.total}</span>
									</div>
									{#if group.items.length === 0}
										<p class="text-xs text-muted-foreground">{group.detail}</p>
									{:else}
										<ul class="divide-y">
											{#each previewItems(group.items) as item (item.id)}
												<li class="min-w-0 py-1.5 text-xs first:pt-0 last:pb-0">
													<a
														href={DASHBOARD_LINKS.tasks}
														class="rounded-sm font-medium break-words hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
													>
														{item.title}
													</a>
													<div
														class="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px]"
													>
														<span class="text-muted-foreground">
															{taskStatusLabel(item.status)} · {taskPriorityLabel(item.priority)}
														</span>
														<span class={dueClass(item)}>{item.dueLabel}</span>
													</div>
												</li>
											{/each}
										</ul>
										{#if group.items.length > DAILY_FOCUS_PREVIEW_LIMIT}
											<p class="text-[11px] text-muted-foreground">
												Showing {DAILY_FOCUS_PREVIEW_LIMIT} of {group.total} ·
												<a
													href={DASHBOARD_LINKS.tasks}
													class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
												>
													View all
												</a>
											</p>
										{/if}
									{/if}
								</div>
							{/each}
						</div>
						{#if model.dailyFocus.partial}
							<p class="mt-2 text-[11px] text-amber-700 dark:text-amber-300">
								{model.dailyFocus.detail}
							</p>
						{/if}
					{/if}
				{/if}
			</CardContent>
		</Card>
	</section>

	<section aria-labelledby="active-development-heading" class="space-y-1.5">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<h2 id="active-development-heading" class="text-base font-semibold">Active Development</h2>
			<div class="flex flex-wrap items-center gap-3 text-xs">
				<a
					href={DASHBOARD_LINKS.projects}
					class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					View projects
				</a>
				<a
					href={DASHBOARD_LINKS.worktrees}
					class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					View worktrees
				</a>
				<a
					href={DASHBOARD_LINKS.agents}
					class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					View agents
				</a>
				<a
					href={DASHBOARD_LINKS.openspec}
					class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					View OpenSpec
				</a>
			</div>
		</div>
		<Card size="sm">
			<CardContent class="p-0">
				<div class="grid items-start divide-y lg:grid-cols-3 lg:divide-x lg:divide-y-0">
					<div class="min-w-0 space-y-2 p-3">
						<div class="flex items-center justify-between gap-2">
							<h3 class="flex items-center gap-2 text-sm font-semibold">
								<FolderKanban class="size-4" />
								Worktrees
							</h3>
							<span class="text-[11px] text-muted-foreground">
								{model.summary.projects.projects ?? '—'} projects · {model.summary.projects
									.linkedWorktrees ?? '—'} worktrees
							</span>
						</div>
						{#if model.summary.projects.loading && model.summary.projects.projects === null}
							<p class="flex items-center gap-2 text-xs text-muted-foreground">
								<LoaderCircle class="size-4 animate-spin" />
								Loading projects…
							</p>
						{:else if model.summary.projects.projects === null}
							<div class="space-y-1.5">
								<p class="flex items-start gap-2 text-xs text-destructive">
									<CircleX class="mt-0.5 size-4 shrink-0" />
									<span>{model.summary.projects.detail}</span>
								</p>
								<Button
									variant="outline"
									size="xs"
									disabled={projects.loading}
									onclick={() => projects.refresh()}
								>
									Retry
								</Button>
							</div>
						{:else if model.activeDevelopment.branches.items.length === 0}
							<p class="text-xs text-muted-foreground">
								{model.activeDevelopment.branches.detail}
							</p>
						{:else}
							<p class="text-[11px] text-muted-foreground">
								{model.activeDevelopment.branches.detail}
							</p>
							<ul class="divide-y">
								{#each branchesPreview as item (`${item.kind}:${item.path}`)}
									<li class="min-w-0 space-y-0.5 py-1.5 text-xs first:pt-0 last:pb-0">
										<div class="flex min-w-0 items-center justify-between gap-2">
											<span class="flex min-w-0 items-center gap-1.5 font-mono font-medium">
												<GitBranch class="size-3 shrink-0" />
												<span class="truncate">{branchLabel(item.branch, item.detachedHead)}</span>
											</span>
											<span class="shrink-0 text-[11px]">
												{#if item.hasConflicts || item.conflicted > 0}
													<span class="font-medium text-destructive">Conflicted</span>
												{:else if item.dirty}
													<span class="font-medium text-amber-700 dark:text-amber-300">Dirty</span>
												{:else}
													<span class="text-muted-foreground">Clean</span>
												{/if}
											</span>
										</div>
										<p
											class="flex flex-wrap items-center gap-x-2 text-[11px] text-muted-foreground"
										>
											<span>{item.kind === 'worktree' ? 'worktree' : 'main'}</span>
											{#if item.activeAgents > 0}
												<span>
													{item.activeAgents} active agent{item.activeAgents === 1 ? '' : 's'}
												</span>
											{/if}
											<span class="min-w-0 truncate font-mono" title={item.path}>{item.path}</span>
										</p>
									</li>
								{/each}
							</ul>
							{#if model.activeDevelopment.branches.items.length > branchesPreview.length}
								<p class="text-[11px] text-muted-foreground">
									Showing {branchesPreview.length} of {model.activeDevelopment.branches.items
										.length} ·
									<a
										href={DASHBOARD_LINKS.worktrees}
										class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
									>
										View all
									</a>
								</p>
							{/if}
						{/if}
					</div>

					<div class="min-w-0 space-y-2 p-3">
						<div class="flex flex-wrap items-center justify-between gap-2">
							<h3 class="flex items-center gap-2 text-sm font-semibold">
								<Bot class="size-4" />
								Agents
							</h3>
							{#if model.summary.agents.working !== null}
								<div class="flex flex-wrap items-center gap-x-2.5 text-[11px]">
									<span class="font-medium text-foreground">
										{model.summary.agents.working} working
									</span>
									<span class="text-muted-foreground">
										{model.summary.agents.idle ?? 0} idle
									</span>
									<span
										class={(model.summary.agents.stale ?? 0) > 0
											? 'font-medium text-destructive'
											: 'text-muted-foreground'}
									>
										{model.summary.agents.stale ?? 0} stale
									</span>
									<span class="text-muted-foreground">
										{model.summary.agents.total ?? 0} total
									</span>
								</div>
							{/if}
						</div>
						{#if model.activeDevelopment.agents.loading && model.activeDevelopment.agents.provenance === null}
							<p class="flex items-center gap-2 text-xs text-muted-foreground">
								<LoaderCircle class="size-4 animate-spin" />
								Loading agents…
							</p>
						{:else if model.activeDevelopment.agents.availability === 'unavailable' || model.activeDevelopment.agents.availability === 'disabled' || model.activeDevelopment.agents.availability === 'unsupported'}
							<div class="space-y-1.5">
								<p class="flex items-start gap-2 text-xs text-muted-foreground">
									<CircleX class="mt-0.5 size-4 shrink-0 text-destructive" />
									<span>{model.activeDevelopment.agents.detail}</span>
								</p>
								{#if model.activeDevelopment.agents.availability === 'unavailable'}
									<Button
										variant="outline"
										size="xs"
										disabled={agents.loading}
										onclick={() => agents.refresh()}
									>
										Retry
									</Button>
								{/if}
							</div>
						{:else if model.activeDevelopment.agents.items.length === 0}
							<p class="text-xs text-muted-foreground">
								{model.activeDevelopment.agents.detail}
							</p>
						{:else}
							<ul class="divide-y">
								{#each agentsPreview as item (`${item.agentType}:${item.sessionId}`)}
									<li class="min-w-0 space-y-0.5 py-1.5 text-xs first:pt-0 last:pb-0">
										<div class="flex min-w-0 items-center justify-between gap-2">
											<span class="flex min-w-0 items-center gap-1.5 font-mono font-medium">
												<GitBranch class="size-3 shrink-0" />
												<span class="truncate">{agentLocationLabel(item)}</span>
											</span>
											<span class={`shrink-0 text-[11px] ${agentStateClass(item.state)}`}>
												{agentStateLabel(item.state)}
											</span>
										</div>
										<p
											class="truncate text-[11px] text-muted-foreground"
											title={item.workspacePath}
										>
											{item.agentType} · {item.matchKind === 'worktree'
												? 'worktree'
												: item.matchKind === 'project'
													? 'project'
													: 'unassociated'}
											{#if item.projectName && item.matchKind !== 'unmatched'}
												· {item.projectName}
											{/if}
										</p>
									</li>
								{/each}
							</ul>
							{#if model.activeDevelopment.agents.items.length > agentsPreview.length}
								<p class="text-[11px] text-muted-foreground">
									Showing {agentsPreview.length} of {model.activeDevelopment.agents.items.length} ·
									<a
										href={DASHBOARD_LINKS.agents}
										class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
									>
										View all
									</a>
								</p>
							{/if}
						{/if}
					</div>

					<div class="min-w-0 space-y-2 p-3">
						<div class="flex items-center justify-between gap-2">
							<h3 class="flex items-center gap-2 text-sm font-semibold">
								<FileText class="size-4" />
								OpenSpec
							</h3>
							<span class="text-[11px] text-muted-foreground">
								{model.activeDevelopment.openspec.detail}
							</span>
						</div>
						{#if model.activeDevelopment.openspec.loading && model.activeDevelopment.openspec.provenance === null}
							<p class="flex items-center gap-2 text-xs text-muted-foreground">
								<LoaderCircle class="size-4 animate-spin" />
								Loading OpenSpec changes…
							</p>
						{:else if model.activeDevelopment.openspec.availability === 'unavailable'}
							<div class="space-y-1.5">
								<p class="flex items-start gap-2 text-xs text-destructive">
									<CircleX class="mt-0.5 size-4 shrink-0" />
									<span>{model.activeDevelopment.openspec.detail}</span>
								</p>
								<Button
									variant="outline"
									size="xs"
									disabled={openspec.loading}
									onclick={() => openspec.refresh()}
								>
									Retry
								</Button>
							</div>
						{:else if model.activeDevelopment.openspec.items.length === 0}
							<p class="text-xs text-muted-foreground">
								{model.activeDevelopment.openspec.detail}
							</p>
						{:else}
							<ul class="divide-y">
								{#each openspecPreview as item (item.name)}
									<li class="min-w-0 space-y-1 py-1.5 text-xs first:pt-0 last:pb-0">
										<div class="flex min-w-0 items-center justify-between gap-2">
											<span class="truncate font-medium">{item.name}</span>
											<span class="shrink-0 text-[11px] text-muted-foreground">
												{openspecStateLabel(item.state)}
											</span>
										</div>
										{#if item.divergentProgress}
											<div class="space-y-1">
												<div
													class="flex items-center justify-between gap-2 text-[11px] text-muted-foreground"
												>
													<span>{item.taskSummaryLabel}</span>
													<span>{item.progressSummaryLabel}</span>
												</div>
												<div
													class="relative h-1.5 w-full overflow-hidden rounded-full bg-muted"
													role="img"
													aria-label={`${item.name} task progress varies from ${item.minProgressPercent}% to ${item.maxProgressPercent}% across worktrees`}
												>
													<div
														class="absolute h-full rounded-full bg-primary/60"
														style={`left: ${item.minProgressPercent}%; width: ${Math.max(2, item.maxProgressPercent - item.minProgressPercent)}%`}
													></div>
												</div>
												<p class="text-[11px] text-muted-foreground">
													Progress varies across worktrees.
												</p>
											</div>
										{:else}
											<div class="space-y-1">
												<div
													class="flex items-center justify-between gap-2 text-[11px] text-muted-foreground"
												>
													<span>{item.taskSummaryLabel}</span>
													<span>{item.progressSummaryLabel}</span>
												</div>
												<div
													class="h-1.5 w-full overflow-hidden rounded-full bg-muted"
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
										{/if}
										<ul class="space-y-0.5 text-[11px] text-muted-foreground">
											{#each item.workspaces.slice(0, 2) as workspace (workspace.workspaceQualifiedId)}
												<li class="flex min-w-0 items-center gap-1">
													<GitBranch class="size-3 shrink-0" />
													<span class="truncate font-mono text-foreground">
														{branchLabel(workspace.branch, workspace.detachedHead)}
													</span>
													<span class="shrink-0">
														· {workspace.workspaceKind === 'linked_worktree' ? 'worktree' : 'main'}
														{#if item.divergentProgress}
															· {workspace.completedTasks}/{workspace.totalTasks} ({workspace.progressPercent}%)
														{/if}
													</span>
												</li>
											{/each}
											{#if item.workspaces.length > 2}
												<li>+{item.workspaces.length - 2} more worktrees</li>
											{/if}
										</ul>
									</li>
								{/each}
							</ul>
							{#if model.activeDevelopment.openspec.items.length > openspecPreview.length}
								<p class="text-[11px] text-muted-foreground">
									Showing {openspecPreview.length} of {model.activeDevelopment.openspec.items
										.length} ·
									<a
										href={DASHBOARD_LINKS.openspec}
										class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
									>
										View all
									</a>
								</p>
							{/if}
						{/if}
					</div>
				</div>
			</CardContent>
		</Card>
	</section>

	<div class="grid items-start gap-3 lg:grid-cols-2">
		<section aria-labelledby="ai-usage-heading" class="space-y-1.5">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<div class="flex flex-wrap items-center gap-2">
					<h2 id="ai-usage-heading" class="flex items-center gap-2 text-base font-semibold">
						<BarChart3 class="size-4" />
						AI Usage
					</h2>
					{#if model.aiUsage.metadataSource}
						<span class="text-[11px] text-muted-foreground">{model.aiUsage.metadataSource}</span>
					{/if}
					{#if model.aiUsage.freshness === 'stale'}
						<span class="text-[11px] text-destructive">Stale</span>
					{/if}
				</div>
				<a
					href={model.aiUsage.href}
					class="rounded-sm text-xs font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					View AI Usage
				</a>
			</div>
			<Card size="sm">
				<CardContent class="space-y-2.5 pt-3">
					{#if model.aiUsage.loading && aiUsage.status === null && !model.aiUsage.error}
						<p class="flex items-center gap-2 text-xs text-muted-foreground">
							<LoaderCircle class="size-4 animate-spin" />
							Loading AI usage…
						</p>
					{:else if model.aiUsage.error}
						<div class="space-y-1.5">
							<p class="flex items-start gap-2 text-xs text-destructive">
								<CircleX class="mt-0.5 size-4 shrink-0" />
								<span>{model.aiUsage.error}</span>
							</p>
							<Button
								variant="outline"
								size="xs"
								disabled={aiUsage.loading}
								onclick={() => aiUsage.refresh(defaultAiUsageQuery())}
							>
								Retry
							</Button>
						</div>
					{:else}
						{#if model.aiUsage.state !== 'available' && model.aiUsage.state !== 'empty'}
							<div
								class={model.aiUsage.availability === 'unavailable'
									? 'rounded-md border border-destructive/40 p-2 text-xs'
									: 'rounded-md border border-amber-500/40 p-2 text-xs'}
							>
								<p class="font-medium">{model.aiUsage.stateLabel}</p>
								<p class="mt-0.5 text-muted-foreground">{model.aiUsage.stateMessage}</p>
							</div>
						{/if}
						{#if model.aiUsage.freshness === 'stale' || model.aiUsage.availability === 'partial'}
							<p class="text-[11px] text-amber-700 dark:text-amber-300">
								{model.aiUsage.freshness === 'stale'
									? `Snapshot stale${model.aiUsage.snapshotAgeSeconds !== null ? ` (${model.aiUsage.snapshotAgeSeconds}s old)` : ''}.`
									: 'AI usage data is partial or truncated.'}
							</p>
						{/if}
						<div class="space-y-1">
							<h3 class="text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">
								{model.aiUsage.accountWideLabel}
							</h3>
							<ul class="divide-y">
								{#each model.aiUsage.providers as provider (provider.provider)}
									<li class="space-y-1.5 py-1.5 text-xs first:pt-0 last:pb-0">
										<div class="flex flex-wrap items-center justify-between gap-2">
											<span class="font-medium">{provider.label}</span>
											<span class={`text-[11px] ${providerStatusClass(provider.availability)}`}>
												{provider.availabilityLabel} · {freshnessLabel(provider.freshness)}
											</span>
										</div>
										<p class="text-[11px] text-muted-foreground">{provider.detail}</p>
										{#if provider.error}
											<p class="text-[11px] text-destructive">{provider.error}</p>
										{/if}
										{#if provider.windows.length === 0}
											<p class="text-[11px] text-muted-foreground">No limit windows reported.</p>
										{:else}
											{#each provider.windows as window (window.key)}
												<div class="space-y-1">
													<div
														class="flex flex-wrap items-center justify-between gap-2 text-[11px]"
													>
														<span class="font-medium">{window.label}</span>
														<span class="text-muted-foreground">
															{window.usedLabel} · {window.remainingLabel} · {window.resetCountdown}
														</span>
													</div>
													<div
														class="h-1.5 w-full overflow-hidden rounded-full bg-muted"
														role="progressbar"
														aria-label={window.ariaLabel}
														aria-valuemin="0"
														aria-valuemax="100"
														aria-valuenow={window.usedPercent ?? 0}
														aria-valuetext={window.usedPercent === null
															? 'Usage unavailable'
															: `${window.usedLabel}, ${window.remainingLabel}`}
													>
														{#if window.usedPercent !== null}
															<div
																class="h-full rounded-full bg-primary"
																style={`width: ${Math.min(100, Math.max(0, window.usedPercent))}%`}
															></div>
														{/if}
													</div>
													<p class="text-[11px] text-muted-foreground">
														Status {window.status}{#if window.windowDurationMinutes !== null}
															· {window.windowDurationMinutes}m window{/if}
													</p>
												</div>
											{/each}
										{/if}
										{#if provider.unsupportedFields.length > 0}
											<p class="text-[11px] text-muted-foreground">
												Unsupported: {provider.unsupportedFields.join(', ')}
											</p>
										{/if}
									</li>
								{/each}
							</ul>
						</div>
						<div class="space-y-1 border-t pt-2 text-xs">
							<div class="flex flex-wrap items-center justify-between gap-2">
								<h3 class="text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">
									Local observed
								</h3>
								<span class="text-[11px] text-muted-foreground">
									{model.aiUsage.localScope.stateLabel}
								</span>
							</div>
							<p class="text-[11px] text-muted-foreground">{model.aiUsage.localScope.detail}</p>
							{#if model.aiUsage.localScope.summary}
								<p class="font-medium tabular-nums">
									{model.aiUsage.localScope.summary.totalTokensLabel} tokens ·
									{model.aiUsage.localScope.summary.requestCountLabel} requests ·
									{model.aiUsage.localScope.summary.costLabel} est. API cost
								</p>
							{/if}
						</div>
						<p class="text-[11px] text-muted-foreground">
							Account-wide and local scopes are separate and never summed.
						</p>
					{/if}
				</CardContent>
			</Card>
		</section>

		<section aria-labelledby="infrastructure-heading" class="space-y-1.5">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<div class="flex flex-wrap items-center gap-2">
					<h2 id="infrastructure-heading" class="flex items-center gap-2 text-base font-semibold">
						<Server class="size-4" />
						Infrastructure
					</h2>
					<span class="text-[11px] text-muted-foreground">
						{#if systemView.provenance}
							{environmentLabelFor(systemView.provenance)}
						{/if}
						{#if systemView.connected !== null}
							· {systemView.connected ? 'Collector connected' : 'Collector disconnected'}
						{/if}
						{#if systemView.freshness !== 'unavailable'}
							· {freshnessLabel(systemView.freshness)}
						{/if}
					</span>
				</div>
				<div class="flex flex-wrap items-center gap-3 text-xs">
					<a
						href={DASHBOARD_LINKS.server}
						class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					>
						View server
					</a>
					<a
						href={DASHBOARD_LINKS.containers}
						class="rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					>
						View containers
					</a>
				</div>
			</div>
			<Card size="sm">
				<CardContent class="space-y-2.5 pt-3">
					{#if systemView.error}
						<div
							class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-destructive/40 p-2 text-xs text-destructive"
							role="alert"
						>
							<span>System request failed: {systemView.error}</span>
							<Button
								variant="outline"
								size="xs"
								disabled={system.loading}
								onclick={() => system.refresh()}
							>
								Retry
							</Button>
						</div>
					{/if}
					{#if systemView.loading && systemSnapshot === null}
						<p class="flex items-center gap-2 text-xs text-muted-foreground">
							<LoaderCircle class="size-4 animate-spin" />
							Loading system metrics…
						</p>
					{:else if systemSnapshot === null}
						<div class="space-y-1.5">
							<p class="flex items-start gap-2 text-xs text-destructive">
								<CircleX class="mt-0.5 size-4 shrink-0" />
								<span>
									{systemView.collectorError ??
										'No system snapshot is available from the collector yet.'}
								</span>
							</p>
							<Button
								variant="outline"
								size="xs"
								disabled={system.loading}
								onclick={() => system.refresh()}
							>
								Retry
							</Button>
						</div>
					{:else}
						{#if systemView.cacheWarning === 'disconnected'}
							<p class="text-[11px] text-amber-700 dark:text-amber-300">
								Collector disconnected; showing cached system snapshot
								{#if systemView.collectorError}after error: {systemView.collectorError}{/if}.
							</p>
						{:else if systemView.cacheWarning === 'stale'}
							<p class="text-[11px] text-destructive">
								Stale system snapshot
								{#if systemView.snapshotAgeSeconds !== null}({systemView.snapshotAgeSeconds}s old){/if}.
							</p>
						{/if}
						{#if systemView.truncated}
							<p class="text-[11px] text-amber-700 dark:text-amber-300">
								System results were truncated; resource results may be partial.
							</p>
						{/if}
						<p class="text-[11px] text-muted-foreground">
							{systemSnapshot.hostname} · {systemSnapshot.osName}{systemSnapshot.osVersion
								? ` ${systemSnapshot.osVersion}`
								: ''} · Uptime {systemSnapshot.uptimeFormatted} · Collected {formatTimestamp(
								systemSnapshot.collectedAtUnixMs
							)}
						</p>
						<div class="grid items-start gap-x-4 gap-y-2 sm:grid-cols-2">
							<div class="space-y-1.5">
								<h3
									class="flex items-center gap-2 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase"
								>
									<Cpu class="size-3.5" />
									CPU
								</h3>
								<UsageBar
									label="CPU utilization"
									value={systemSnapshot.cpuUsagePercent.value}
									status={systemSnapshot.cpuUsagePercent.status}
									detail={systemSnapshot.cpuUsagePercent.formatted ??
										systemSnapshot.cpuUsagePercent.statusLabel}
									reason={systemSnapshot.cpuUsagePercent.reason}
								/>
								<p class="text-[11px] text-muted-foreground">
									Load: {systemSnapshot.loadAverages.formatted ??
										systemSnapshot.loadAverages.statusLabel}
								</p>
								<p class="flex items-center gap-1 text-[11px] text-muted-foreground">
									<Thermometer class="size-3" />
									CPU temp:
									{#if systemSnapshot.temperatureCelsius.value !== null}
										<span class="font-medium text-foreground">
											{systemSnapshot.temperatureCelsius.formatted}
										</span>
									{:else}
										<span>
											{systemSnapshot.temperatureCelsius.statusLabel}
											{#if systemSnapshot.temperatureCelsius.reason}
												· {systemSnapshot.temperatureCelsius.reason}
											{/if}
										</span>
									{/if}
								</p>
							</div>
							<div class="space-y-1.5">
								<h3
									class="flex items-center gap-2 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase"
								>
									<HardDrive class="size-3.5" />
									Memory
								</h3>
								<UsageBar
									label="RAM used"
									value={systemSnapshot.memory.value?.used_percent ?? null}
									status={systemSnapshot.memory.status}
									detail={systemSnapshot.memory.formatted ?? systemSnapshot.memory.statusLabel}
									reason={systemSnapshot.memory.reason}
								/>
								{#if systemSnapshot.swap.notConfigured}
									<p class="text-[11px] text-muted-foreground">No swap configured.</p>
								{:else}
									<UsageBar
										label="Swap used"
										value={systemSnapshot.swap.value?.used_percent.value ?? null}
										status={systemSnapshot.swap.status}
										detail={systemSnapshot.swap.formatted ?? systemSnapshot.swap.statusLabel}
										reason={systemSnapshot.swap.reason}
									/>
								{/if}
							</div>
						</div>
						<div class="space-y-1.5 border-t pt-2">
							<h3 class="text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">
								Disks
							</h3>
							{#if systemSnapshot.mounts.length === 0}
								<p class="text-[11px] text-muted-foreground">No mount points are configured.</p>
							{:else}
								<div class="grid items-start gap-x-4 gap-y-2 sm:grid-cols-2">
									{#each systemSnapshot.mounts as mount (mount.path)}
										<UsageBar
											label={mount.path}
											value={mount.usage.value?.used_percent ?? null}
											status={mount.usage.status}
											detail={mount.usage.formatted ?? mount.usage.statusLabel}
											reason={mount.usage.reason}
										/>
									{/each}
								</div>
							{/if}
						</div>
					{/if}

					<div class="space-y-1.5 border-t pt-2">
						<div class="flex flex-wrap items-center justify-between gap-2">
							<h3 class="text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">
								Containers
							</h3>
							{#if model.summary.containers.provenance}
								<span class="text-[11px] text-muted-foreground">
									{environmentLabelFor(model.summary.containers.provenance)}
								</span>
							{/if}
						</div>
						{#if model.summary.containers.loading && model.summary.containers.running === null}
							<p class="flex items-center gap-2 text-[11px] text-muted-foreground">
								<LoaderCircle class="size-3.5 animate-spin" />
								Loading containers…
							</p>
						{:else if model.summary.containers.running === null}
							<div class="flex flex-wrap items-center justify-between gap-2 text-[11px]">
								<p class="text-muted-foreground">{model.summary.containers.detail}</p>
								{#if containers.error || model.summary.containers.dockerStatus === 'unavailable'}
									<Button
										variant="outline"
										size="xs"
										disabled={containers.loading}
										onclick={() => containers.refresh()}
									>
										Retry
									</Button>
								{/if}
							</div>
						{:else}
							<p class="text-xs">
								<span class="font-medium">{model.summary.containers.running} running</span>
								<span class="text-muted-foreground">
									· {model.summary.containers.stopped ?? 0} stopped · {model.summary.containers
										.unhealthy ?? 0} unhealthy
								</span>
							</p>
							{#if model.summary.containers.dockerMetadataFreshness === 'stale'}
								<p class="text-[11px] text-amber-700 dark:text-amber-300">
									Docker metadata is stale.
								</p>
							{/if}
						{/if}
					</div>

					<div class="space-y-1.5 border-t pt-2">
						<h3 class="text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">
							Service health
						</h3>
						<ul class="divide-y">
							{#each model.infrastructure.serviceHealth.items as item (item.key)}
								<li
									class="flex items-start justify-between gap-2 py-1.5 text-xs first:pt-0 last:pb-0"
								>
									<div class="min-w-0">
										<p class="font-medium">{item.label}</p>
										<p class="text-[11px] text-muted-foreground">{item.detail}</p>
									</div>
									<div class="flex shrink-0 items-center gap-2">
										<span class={`text-[11px] ${serviceStatusClass(item.availability)}`}>
											{item.statusLabel}
										</span>
										{#if item.href}
											<a
												href={item.href}
												class="rounded-sm text-[11px] font-medium text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
											>
												View
											</a>
										{/if}
									</div>
								</li>
							{/each}
						</ul>
					</div>
				</CardContent>
			</Card>
		</section>
	</div>
</div>

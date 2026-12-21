<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import ArrowUpDown from '@lucide/svelte/icons/arrow-up-down';
	import Bot from '@lucide/svelte/icons/bot';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FolderKanban from '@lucide/svelte/icons/folder-kanban';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Search from '@lucide/svelte/icons/search';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import {
		agents,
		type AgentIntegrationKind,
		type AgentIntegrationStatus,
		type AgentRecord,
		type AgentState
	} from '#lib/agents.svelte';
	import { lifecycle } from '#lib/lifecycle.svelte';
	import {
		AGENT_LIFECYCLE_STATES,
		defaultAgentFilters,
		defaultAgentSort,
		filterAgents,
		lifecycleLabel,
		parseAgentDeepLink,
		searchAgents,
		sortAgents,
		summarizeAgents,
		tasksHref,
		worktreesHref,
		type AgentAssociationFilter,
		type AgentCleanupImpact,
		type AgentFilters,
		type AgentSort,
		type AgentSortField
	} from '#lib/lifecycle';
	import {
		workspaceDomainState,
		workspaceStateLabel,
		workspaceStateMessage,
		workspaceUiState
	} from '#lib/workspace-metadata';

	let filters = $state<AgentFilters>(defaultAgentFilters());
	let deepLinkInvalid = $state(false);
	let searchQuery = $state('');
	let sort = $state<AgentSort>(defaultAgentSort());
	let expanded = $state<Record<string, boolean>>({});

	const snapshot = $derived(agents.status?.snapshot ?? null);
	const freshness = $derived(agents.status?.freshness ?? 'unavailable');
	const connected = $derived(agents.status?.collector.connected ?? false);
	const initialLoading = $derived(
		agents.loading && agents.status === null && agents.error === null
	);
	const agentList = $derived(snapshot?.agents ?? []);
	const piBridge = $derived(integrationFor('pi_project_status_bridge'));
	const workspace = $derived(agents.status?.workspace_metadata ?? null);
	const workspaceState = $derived(
		workspace
			? workspaceUiState(
					workspace,
					snapshot !== null,
					agentList.length,
					snapshot?.truncated ?? false
				)
			: null
	);
	const workspaceMessage = $derived(workspaceStateMessage(workspaceState, workspace));
	const agentsWorkspaceDomain = $derived(workspaceDomainState(workspace, 'agents'));
	const lifecycleSnapshot = $derived(lifecycle.status);
	const lifecycleAgents = $derived(lifecycleSnapshot?.agents ?? []);
	const filteredLifecycleAgents = $derived(
		sortAgents(searchAgents(filterAgents(lifecycleAgents, filters), searchQuery), sort)
	);
	const displayedAgents = $derived(lifecycleSnapshot ? filteredLifecycleAgents : agentList);
	const agentSummary = $derived(summarizeAgents(lifecycleAgents));
	const summaryItems = $derived(
		lifecycleSnapshot
			? [
					{ label: 'Total', value: agentSummary.total },
					{ label: 'Working', value: agentSummary.working },
					{ label: 'Idle', value: agentSummary.idle },
					{ label: 'Waiting', value: agentSummary.waiting },
					{ label: 'Stale', value: agentSummary.stale },
					{ label: 'Unknown', value: agentSummary.unknown },
					{ label: 'Completed', value: agentSummary.completed },
					{ label: 'Error', value: agentSummary.error },
					{ label: 'Blocking cleanup', value: agentSummary.blocking },
					{ label: 'Unassociated', value: agentSummary.unassociated }
				]
			: []
	);
	const allVisibleExpanded = $derived(
		displayedAgents.length > 0 &&
			displayedAgents.every((agent) => expanded[`${agent.agent_type}:${agent.session_id}`] === true)
	);
	const hasAgentFilters = $derived(
		searchQuery.trim() !== '' ||
			filters.lifecycle !== '' ||
			filters.association !== '' ||
			filters.workspace !== ''
	);
	const lifecycleById = $derived(
		new Map(
			lifecycleAgents.map((agent) => [`${agent.agent_type}:${agent.session_id}`, agent.cleanup])
		)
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
		if (context.tasks.availability !== 'available')
			warnings.push(`Task context is ${context.tasks.availability}.`);
		if (context.tasks.truncated) warnings.push('Task association context is truncated.');
		return warnings;
	});

	onMount(() => {
		const deepLink = parseAgentDeepLink(page.url.search);
		filters = {
			lifecycle: deepLink.lifecycle,
			association: deepLink.association,
			workspace: deepLink.workspace
		};
		deepLinkInvalid = deepLink.invalid;
		agents.start();
		lifecycle.start();
		return () => {
			agents.stop();
			lifecycle.stop();
		};
	});

	function integrationFor(kind: AgentIntegrationKind) {
		return snapshot?.integrations.find((integration) => integration.kind === kind) ?? null;
	}

	function formatTimestamp(unixMs: number): string {
		return new Date(unixMs).toLocaleString();
	}

	function secondsAgo(unixMs: number): string {
		const age = Math.max(0, Math.floor((Date.now() - unixMs) / 1000));
		return `${age}s ago`;
	}

	function stateLabel(state: AgentState): string {
		switch (state) {
			case 'working':
				return 'Working';
			case 'idle':
				return 'Idle';
			case 'waiting':
				return 'Waiting';
			case 'completed':
				return 'Completed';
			case 'error':
				return 'Error';
			case 'stale':
				return 'Stale';
			default:
				return 'Unknown';
		}
	}

	function stateBadgeClass(state: AgentState): string {
		switch (state) {
			case 'idle':
				return 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400';
			case 'working':
				return 'border-sky-500/40 text-sky-700 dark:text-sky-400';
			case 'waiting':
				return 'border-amber-500/40 text-amber-700 dark:text-amber-400';
			case 'completed':
				return 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400';
			case 'stale':
				return 'border-destructive/40 text-destructive';
			case 'error':
				return 'border-destructive/40 text-destructive';
			default:
				return 'border-amber-500/40 text-amber-700 dark:text-amber-400';
		}
	}

	function integrationLabel(kind: AgentIntegrationKind): string {
		switch (kind) {
			case 'pi_project_status_bridge':
				return 'Pi project status bridge';
			case 'workmux_native_status':
				return 'Workmux native status';
		}
	}

	function integrationStatusLabel(status: AgentIntegrationStatus): string {
		switch (status) {
			case 'active':
				return 'Active';
			case 'disabled':
				return 'Disabled';
			case 'unavailable':
				return 'Unavailable';
			case 'unsupported':
				return 'Unsupported';
		}
	}

	function integrationBadgeClass(status: AgentIntegrationStatus): string {
		switch (status) {
			case 'active':
				return 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400';
			case 'disabled':
				return 'border-muted-foreground/40 text-muted-foreground';
			case 'unavailable':
				return 'border-amber-500/40 text-amber-700 dark:text-amber-400';
			case 'unsupported':
				return 'border-destructive/40 text-destructive';
		}
	}

	function workspaceBranch(agent: AgentRecord): string {
		if (agent.workspace.match_kind === 'unmatched') {
			return '';
		}
		return agent.workspace.branch ?? 'Detached HEAD';
	}

	function workspaceMatchLabel(agent: AgentRecord): string {
		switch (agent.workspace.match_kind) {
			case 'project':
				return 'Project';
			case 'worktree':
				return 'Linked worktree';
			default:
				return 'Unassociated';
		}
	}

	function cleanupImpact(agent: AgentRecord): AgentCleanupImpact | null {
		return lifecycleById.get(`${agent.agent_type}:${agent.session_id}`) ?? null;
	}

	function cleanupBadgeLabel(agent: AgentRecord): string {
		if (agent.state === 'idle') return 'Idle — not safe to terminate';
		const impact = cleanupImpact(agent);
		if (impact?.blocks_cleanup) return 'Blocks cleanup; manual review required';
		if (impact) return 'Terminal agent context';
		return 'Cleanup impact unavailable';
	}

	function toggleSort(field: AgentSortField): void {
		if (sort.field === field) {
			sort = { field, direction: sort.direction === 'asc' ? 'desc' : 'asc' };
		} else {
			sort = { field, direction: field === 'heartbeat' ? 'desc' : 'asc' };
		}
	}

	function ariaSort(field: AgentSortField): 'ascending' | 'descending' | 'none' {
		if (sort.field !== field) return 'none';
		return sort.direction === 'asc' ? 'ascending' : 'descending';
	}

	function rowKey(agent: AgentRecord): string {
		return `${agent.agent_type}:${agent.session_id}`;
	}

	function toggleRow(key: string): void {
		expanded = { ...expanded, [key]: expanded[key] !== true };
	}

	function toggleAllVisible(): void {
		const next = { ...expanded };
		for (const agent of displayedAgents) {
			next[rowKey(agent)] = !allVisibleExpanded;
		}
		expanded = next;
	}

	function clearAgentFilters(): void {
		filters = defaultAgentFilters();
		searchQuery = '';
		sort = defaultAgentSort();
		expanded = {};
		deepLinkInvalid = false;
	}

	function refreshAll(): void {
		void agents.refresh();
		void lifecycle.refresh();
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Agents</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only Pi agent lifecycle metadata associated with discovered projects and worktrees.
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
			{#if agents.status}
				<Badge
					variant={freshness === 'stale' ? 'destructive' : 'secondary'}
					title={freshness === 'stale' ? 'Cached agent snapshot is stale' : undefined}
				>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={agents.loading || lifecycle.loading}
				onclick={refreshAll}
			>
				<RefreshCw
					class={agents.loading || lifecycle.loading ? 'size-3.5 animate-spin' : 'size-3.5'}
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
				{#if agentsWorkspaceDomain?.error}
					<p class="mt-1 text-xs text-muted-foreground">{agentsWorkspaceDomain.error}</p>
				{/if}
			</CardContent>
		</Card>
	{/if}

	{#if agents.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					Agents request failed
				</CardTitle>
				<CardDescription>{agents.error}</CardDescription>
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
					{lifecycle.error} Existing agent metadata remains visible below; cleanup impact is not inferred.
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
					Agent and cleanup-impact states retain their stale, disabled, unavailable, or truncated
					context.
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

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading agent status…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					Agent monitoring unavailable
				</CardTitle>
				<CardDescription>
					{#if workspaceState === 'disabled'}
						Workspace metadata bridge is not configured; agent visibility is unavailable and not
						equivalent to zero agents running.
					{:else if workspaceState === 'unavailable'}
						The workspace publisher metadata is unavailable. No inference is made that zero agents
						are running.
					{:else}
						Pi agent visibility is opt-in and limited to projects using the status bridge extension.
						Projects that have not opted in are not claimed to have zero agents.
					{/if}
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if agents.status?.collector.last_error}
					<p class="text-destructive">
						{agents.status.collector.last_error}
					</p>
				{:else if agents.status}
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
					disabled={agents.loading}
					onclick={() => agents.refresh()}
				>
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else}
		<div class="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
			<span>
				{agentList.length}
				{agentList.length === 1 ? 'agent' : 'agents'} reported
			</span>
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			{#if agents.status?.snapshot_age_seconds !== null && agents.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {agents.status.snapshot_age_seconds}s</span>
			{/if}
			<span>Stale after: {snapshot.stale_after_seconds}s</span>
			<span>Retention: {snapshot.retention_seconds}s</span>
		</div>

		{#if snapshot.environment === 'container'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container provenance: this agent data was collected inside a container. It is not actual
					host agent data.
				</CardContent>
			</Card>
		{/if}

		{#if !connected}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing the last cached agent snapshot
						{#if agents.status?.collector.last_error}
							after error: {agents.status.collector.last_error}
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
					<p class="font-medium text-destructive">Stale agent snapshot</p>
					<p class="mt-1 text-muted-foreground">
						The last successful refresh was
						{agents.status?.snapshot_age_seconds ?? 'several'} seconds ago, beyond the configured stale
						threshold. Agent states below may no longer reflect current activity.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if snapshot.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Agent results were truncated by collector record, size, time, or response-size bounds. Not
					all agents may be listed.
				</CardContent>
			</Card>
		{/if}

		<details class="rounded-lg border bg-card">
			<summary
				class="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-base font-semibold"
			>
				<span>Monitoring integrations</span>
				<Badge variant="outline">
					{snapshot.integrations.length}
					{snapshot.integrations.length === 1 ? 'integration' : 'integrations'}
				</Badge>
			</summary>
			<div class="space-y-2 border-t px-4 py-3 text-sm">
				<p class="text-xs text-muted-foreground">
					Native Workmux status is unsupported in this containerized architecture; the opt-in Pi
					bridge reports lifecycle metadata only.
				</p>
				{#each snapshot.integrations as integration (integration.kind)}
					<div
						class="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/30 px-3 py-2"
					>
						<span>{integrationLabel(integration.kind)}</span>
						<Badge variant="outline" class={integrationBadgeClass(integration.status)}>
							{integrationStatusLabel(integration.status)}
						</Badge>
					</div>
				{/each}
				{#if piBridge && piBridge.status !== 'active'}
					<div class="rounded-md border border-amber-500/40 p-3 text-sm">
						<p class="font-medium">Agent monitoring is not currently reporting</p>
						<p class="mt-1 text-muted-foreground">
							The Pi status bridge integration is
							{integrationStatusLabel(piBridge.status).toLowerCase()}. No live agent activity can be
							inferred from an inactive bridge.
						</p>
					</div>
				{/if}
			</div>
		</details>

		{#if summaryItems.length > 0}
			<div
				class="grid grid-cols-2 gap-2 sm:grid-cols-4 xl:grid-cols-5"
				aria-label="Agent summary counts"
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
					<CardTitle class="text-base">Agent lifecycle filters</CardTitle>
					<CardDescription>
						Showing {filteredLifecycleAgents.length} of {lifecycleAgents.length} agent records by effective
						lifecycle and exact association.
					</CardDescription>
				</CardHeader>
				<CardContent class="space-y-3">
					<div class="flex flex-wrap items-end gap-2">
						<label class="min-w-[14rem] flex-1 space-y-1 text-xs font-medium text-muted-foreground">
							Search agents
							<span class="relative block">
								<Search
									class="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
								/>
								<input
									class="h-9 w-full rounded-md border bg-background pr-2 pl-7 text-sm text-foreground"
									type="search"
									placeholder="Agent, session, state, workspace, branch, or cleanup impact"
									value={searchQuery}
									oninput={(event) => (searchQuery = event.currentTarget.value)}
									aria-label="Search agents"
								/>
							</span>
						</label>
						<Button
							variant="outline"
							size="sm"
							onclick={toggleAllVisible}
							disabled={displayedAgents.length === 0}
						>
							{allVisibleExpanded ? 'Collapse visible rows' : 'Expand visible rows'}
						</Button>
						<Button
							variant="outline"
							size="sm"
							onclick={clearAgentFilters}
							disabled={!hasAgentFilters}
						>
							Clear lifecycle filters
						</Button>
						{#if filters.workspace}<Badge variant="outline">
								Workspace: {filters.workspace}
							</Badge>{/if}
					</div>
					<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
						<label class="space-y-1 text-xs font-medium text-muted-foreground">
							Lifecycle state
							<select
								class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
								value={filters.lifecycle}
								onchange={(event) =>
									(filters.lifecycle = event.currentTarget.value as AgentState | '')}
								aria-label="Filter agents by lifecycle state"
							>
								<option value="">All lifecycle states</option>
								{#each AGENT_LIFECYCLE_STATES as state (state)}
									<option value={state}>{lifecycleLabel(state)}</option>
								{/each}
							</select>
						</label>
						<label class="space-y-1 text-xs font-medium text-muted-foreground">
							Association
							<select
								class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
								value={filters.association}
								onchange={(event) =>
									(filters.association = event.currentTarget.value as AgentAssociationFilter)}
								aria-label="Filter agents by workspace association"
							>
								<option value="">All associations</option>
								<option value="associated">Associated</option>
								<option value="unassociated">Unassociated</option>
							</select>
						</label>
					</div>
				</CardContent>
			</Card>
		{/if}

		{#if lifecycleSnapshot && displayedAgents.length === 0 && agentList.length > 0}
			<Card>
				<CardHeader>
					<CardTitle class="text-base">No agents match lifecycle filters</CardTitle>
					<CardDescription>
						Unknown canonical targets never fabricate agent matches. Clear the filters to see
						reported agents.
					</CardDescription>
				</CardHeader>
				<CardContent>
					<Button variant="outline" size="sm" onclick={clearAgentFilters}>
						Clear lifecycle filters
					</Button>
				</CardContent>
			</Card>
		{:else if agentList.length === 0}
			{#if piBridge?.status === 'active'}
				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<Bot class="size-4" />
							No agents reporting
						</CardTitle>
						<CardDescription>
							The Pi status bridge is active but no agent metadata records are present in the
							restricted runtime directory yet.
						</CardDescription>
					</CardHeader>
				</Card>
			{:else}
				<Card>
					<CardHeader>
						<CardTitle class="flex items-center gap-2 text-base">
							<CircleX class="size-4 text-amber-600" />
							Monitoring not reporting
						</CardTitle>
						<CardDescription>
							No agents are listed because the Pi status bridge is
							{piBridge ? integrationStatusLabel(piBridge.status).toLowerCase() : 'unavailable'},
							not because zero agents are running.
						</CardDescription>
					</CardHeader>
				</Card>
			{/if}
		{:else if lifecycleSnapshot}
			<div
				class="overflow-x-auto rounded-lg border"
				role="region"
				aria-label="Agent lifecycle table"
			>
				<table class="w-full min-w-[46rem] border-collapse text-left text-xs">
					<caption class="sr-only">
						Observed agents with read-only lifecycle states, canonical workspace associations, and
						cleanup impact
					</caption>
					<thead class="bg-muted/40 text-muted-foreground">
						<tr class="border-b">
							<th scope="col" class="w-8 px-2 py-2">
								<span class="sr-only">Details</span>
							</th>
							<th scope="col" class="px-2 py-2" aria-sort={ariaSort('agent')}>
								<button
									type="button"
									class="inline-flex items-center gap-1 font-medium hover:text-foreground"
									onclick={() => toggleSort('agent')}
									aria-label="Sort agents by agent type"
								>
									Agent <ArrowUpDown class="size-3" />
								</button>
							</th>
							<th scope="col" class="px-2 py-2" aria-sort={ariaSort('state')}>
								<button
									type="button"
									class="inline-flex items-center gap-1 font-medium hover:text-foreground"
									onclick={() => toggleSort('state')}
									aria-label="Sort agents by state"
								>
									State <ArrowUpDown class="size-3" />
								</button>
							</th>
							<th scope="col" class="px-2 py-2" aria-sort={ariaSort('association')}>
								<button
									type="button"
									class="inline-flex items-center gap-1 font-medium hover:text-foreground"
									onclick={() => toggleSort('association')}
									aria-label="Sort agents by workspace association"
								>
									Association <ArrowUpDown class="size-3" />
								</button>
							</th>
							<th
								scope="col"
								class="hidden px-2 py-2 md:table-cell"
								aria-sort={ariaSort('heartbeat')}
							>
								<button
									type="button"
									class="inline-flex items-center gap-1 font-medium hover:text-foreground"
									onclick={() => toggleSort('heartbeat')}
									aria-label="Sort agents by heartbeat"
								>
									Heartbeat <ArrowUpDown class="size-3" />
								</button>
							</th>
							<th scope="col" class="px-2 py-2" aria-sort={ariaSort('cleanup')}>
								<button
									type="button"
									class="inline-flex items-center gap-1 font-medium hover:text-foreground"
									onclick={() => toggleSort('cleanup')}
									aria-label="Sort agents by cleanup impact"
								>
									Cleanup impact <ArrowUpDown class="size-3" />
								</button>
							</th>
						</tr>
					</thead>
					<tbody>
						{#each filteredLifecycleAgents as agent, index (`${agent.agent_type}:${agent.session_id}`)}
							{@const key = rowKey(agent)}
							{@const expandedNow = expanded[key] === true}
							{@const detailsId = `agent-details-${index}`}
							<tr class="border-b align-top last:border-b-0 hover:bg-muted/30">
								<td class="px-2 py-2">
									<button
										type="button"
										class="inline-flex size-7 items-center justify-center rounded-md border text-muted-foreground hover:bg-muted hover:text-foreground"
										aria-expanded={expandedNow}
										aria-controls={detailsId}
										aria-label={`${expandedNow ? 'Collapse' : 'Expand'} details for ${agent.agent_type} ${agent.session_id}`}
										onclick={() => toggleRow(key)}
									>
										{#if expandedNow}
											<ChevronDown class="size-3.5" />
										{:else}
											<ChevronRight class="size-3.5" />
										{/if}
									</button>
								</td>
								<td class="max-w-[15rem] px-2 py-2">
									<div class="flex items-center gap-1 font-medium">
										<Bot class="size-3.5" />
										<span>{agent.agent_type}</span>
									</div>
									<div class="mt-1 font-mono text-[11px] break-all text-muted-foreground">
										{agent.session_id}
									</div>
								</td>
								<td class="px-2 py-2">
									<div class="flex flex-wrap gap-1">
										<Badge variant="outline" class={stateBadgeClass(agent.state)}>
											{stateLabel(agent.state)}
										</Badge>
										{#if agent.reported_state !== agent.state}
											<Badge variant="secondary">
												Reported: {stateLabel(agent.reported_state)}
											</Badge>
										{/if}
									</div>
								</td>
								<td class="max-w-[20rem] px-2 py-2">
									<div class="flex flex-wrap items-center gap-1">
										<Badge variant="outline">{workspaceMatchLabel(agent)}</Badge>
										{#if agent.workspace.match_kind !== 'unmatched'}
											<span class="inline-flex items-center gap-1 text-muted-foreground">
												<GitBranch class="size-3" />
												{workspaceBranch(agent)}
											</span>
										{/if}
									</div>
									<div
										class="mt-1 truncate font-mono text-[11px] text-muted-foreground"
										title={agent.workspace.workspace_path}
									>
										{agent.workspace.workspace_path}
									</div>
									{#if agent.workspace.project_name}
										<div class="mt-1 text-[11px] text-muted-foreground">
											{agent.workspace.project_name}
										</div>
									{/if}
								</td>
								<td class="hidden px-2 py-2 md:table-cell">
									<div>{secondsAgo(agent.heartbeat_unix_ms)}</div>
									<div class="text-[11px] text-muted-foreground">
										{formatTimestamp(agent.heartbeat_unix_ms)}
									</div>
								</td>
								<td class="px-2 py-2">
									<Badge variant={agent.state === 'idle' ? 'destructive' : 'outline'}>
										{cleanupBadgeLabel(agent)}
									</Badge>
								</td>
							</tr>
							{#if expandedNow}
								<tr id={detailsId} class="border-b bg-muted/15 last:border-b-0">
									<td colspan="6" class="px-3 py-3">
										<div class="space-y-3 text-sm">
											<div class="grid gap-2 text-xs text-muted-foreground md:grid-cols-2">
												<p>
													Workspace:
													<code class="font-mono break-all text-foreground">
														{agent.workspace.workspace_path}
													</code>
												</p>
												<p>
													Status: {formatTimestamp(agent.status_updated_at_unix_ms)} · Heartbeat:
													{formatTimestamp(agent.heartbeat_unix_ms)}
													({secondsAgo(agent.heartbeat_unix_ms)})
												</p>
												<p>
													Effective state: {stateLabel(agent.state)} · Reported state:
													{stateLabel(agent.reported_state)}
												</p>
											</div>

											<div class="rounded-md border bg-background/60 p-3 text-xs">
												<div class="flex flex-wrap items-center gap-2">
													<span class="font-medium">Cleanup impact (read-only)</span>
													<Badge variant="outline">{cleanupBadgeLabel(agent)}</Badge>
												</div>
												<p class="mt-1 text-muted-foreground">
													{cleanupImpact(agent)?.reason ??
														'Lifecycle evidence is unavailable. Idle, stale, and unknown agents are never assumed safe to terminate or ignore for cleanup.'}
												</p>
											</div>

											{#if agent.workspace.match_kind === 'unmatched'}
												<p class="text-xs text-amber-700 dark:text-amber-400">
													Unassociated: this workspace path did not exactly match any discovered
													project or linked worktree.
												</p>
											{:else}
												<div class="rounded-md border bg-background/60 p-3 text-xs">
													<div class="flex flex-wrap items-center gap-2">
														<FolderKanban class="size-3.5" />
														<span class="font-medium">
															{agent.workspace.project_name ?? 'Unknown project'}
														</span>
														{#if agent.workspace.project_path}
															<span class="font-mono break-all text-muted-foreground">
																{agent.workspace.project_path}
															</span>
														{/if}
													</div>
													{#if agent.workspace.worktree_path}
														<p class="mt-2 font-mono break-all text-muted-foreground">
															Worktree: {agent.workspace.worktree_path}
														</p>
													{/if}
													{#if agent.workspace.branch}
														<p class="mt-1 text-muted-foreground">
															Branch: {agent.workspace.branch}
														</p>
													{/if}
												</div>
												<div class="flex flex-wrap gap-3 text-xs">
													<a
														class="font-medium text-primary hover:underline"
														href={worktreesHref({
															worktree: agent.workspace.worktree_path ?? undefined,
															project: agent.workspace.project_path ?? undefined
														})}
													>
														View associated worktree
													</a>
													<a
														class="font-medium text-primary hover:underline"
														href={tasksHref({
															worktree: agent.workspace.worktree_path ?? undefined,
															project: agent.workspace.project_path ?? undefined
														})}
													>
														View associated tasks
													</a>
												</div>
											{/if}
										</div>
									</td>
								</tr>
							{/if}
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<div
				class="overflow-x-auto rounded-lg border"
				role="region"
				aria-label="Published agent metadata table"
			>
				<table class="w-full min-w-[40rem] border-collapse text-left text-xs">
					<caption class="sr-only">Published agent metadata without lifecycle assessment</caption>
					<thead class="bg-muted/40 text-muted-foreground">
						<tr class="border-b">
							<th scope="col" class="w-8 px-2 py-2">
								<span class="sr-only">Details</span>
							</th>
							<th scope="col" class="px-2 py-2">Agent</th>
							<th scope="col" class="px-2 py-2">State</th>
							<th scope="col" class="px-2 py-2">Association</th>
							<th scope="col" class="px-2 py-2">Heartbeat</th>
							<th scope="col" class="px-2 py-2">Workspace</th>
						</tr>
					</thead>
					<tbody>
						{#each agentList as agent, index (`${agent.agent_type}:${agent.session_id}`)}
							{@const key = rowKey(agent)}
							{@const expandedNow = expanded[key] === true}
							{@const detailsId = `agent-base-details-${index}`}
							<tr class="border-b align-top last:border-b-0">
								<td class="px-2 py-2">
									<button
										type="button"
										class="inline-flex size-7 items-center justify-center rounded-md border text-muted-foreground hover:bg-muted hover:text-foreground"
										aria-expanded={expandedNow}
										aria-controls={detailsId}
										aria-label={`${expandedNow ? 'Collapse' : 'Expand'} details for ${agent.agent_type} ${agent.session_id}`}
										onclick={() => toggleRow(key)}
									>
										{#if expandedNow}
											<ChevronDown class="size-3.5" />
										{:else}
											<ChevronRight class="size-3.5" />
										{/if}
									</button>
								</td>
								<td class="px-2 py-2">
									<div class="font-medium">{agent.agent_type}</div>
									<div class="font-mono text-[11px] break-all text-muted-foreground">
										{agent.session_id}
									</div>
								</td>
								<td class="px-2 py-2">
									<Badge variant="outline" class={stateBadgeClass(agent.state)}>
										{stateLabel(agent.state)}
									</Badge>
								</td>
								<td class="px-2 py-2">
									<Badge variant="outline">{workspaceMatchLabel(agent)}</Badge>
									{#if agent.workspace.project_name}
										<div class="mt-1 text-[11px] text-muted-foreground">
											{agent.workspace.project_name}
										</div>
									{/if}
								</td>
								<td class="px-2 py-2">
									{secondsAgo(agent.heartbeat_unix_ms)}
									<div class="text-[11px] text-muted-foreground">
										{formatTimestamp(agent.heartbeat_unix_ms)}
									</div>
								</td>
								<td
									class="max-w-[18rem] truncate px-2 py-2 font-mono text-[11px] text-muted-foreground"
								>
									{agent.workspace.workspace_path}
								</td>
							</tr>
							{#if expandedNow}
								<tr id={detailsId} class="border-b bg-muted/15 last:border-b-0">
									<td colspan="6" class="px-3 py-3">
										<div class="grid gap-2 text-xs text-muted-foreground md:grid-cols-2">
											<p>
												Workspace:
												<code class="font-mono break-all text-foreground">
													{agent.workspace.workspace_path}
												</code>
											</p>
											<p>
												Status: {formatTimestamp(agent.status_updated_at_unix_ms)} · Heartbeat:
												{formatTimestamp(agent.heartbeat_unix_ms)}
											</p>
											<p>
												Effective state: {stateLabel(agent.state)} · Reported state: {stateLabel(
													agent.reported_state
												)}
											</p>
											{#if agent.workspace.project_path}
												<p>Project: {agent.workspace.project_path}</p>
											{/if}
											{#if agent.workspace.worktree_path}
												<p>Worktree: {agent.workspace.worktree_path}</p>
											{/if}
											{#if agent.workspace.branch}
												<p>Branch: {agent.workspace.branch}</p>
											{/if}
										</div>
										<p class="mt-2 text-xs text-amber-700 dark:text-amber-400">
											Lifecycle assessment is unavailable; cleanup impact is not inferred. Idle,
											stale, and unknown agents are never assumed safe to terminate or ignore for
											cleanup.
										</p>
									</td>
								</tr>
							{/if}
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	{/if}
</div>

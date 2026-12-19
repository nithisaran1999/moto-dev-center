<script lang="ts">
	import { onMount } from 'svelte';
	import Bot from '@lucide/svelte/icons/bot';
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
	import {
		agents,
		type AgentIntegrationKind,
		type AgentIntegrationStatus,
		type AgentRecord,
		type AgentState
	} from '#lib/agents.svelte';
	import {
		workspaceDomainState,
		workspaceStateLabel,
		workspaceStateMessage,
		workspaceUiState
	} from '#lib/workspace-metadata';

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

	onMount(() => {
		agents.start();
		return () => agents.stop();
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
				disabled={agents.loading}
				onclick={() => agents.refresh()}
			>
				<RefreshCw class={agents.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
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

		<Card>
			<CardHeader>
				<CardTitle class="text-base">Monitoring integrations</CardTitle>
				<CardDescription>
					Native Workmux status is unsupported in this containerized architecture; the opt-in Pi
					bridge reports lifecycle metadata only.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-2 text-sm">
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
					<Card class="border-amber-500/40">
						<CardContent class="py-4 text-sm">
							<p class="font-medium">Agent monitoring is not currently reporting</p>
							<p class="mt-1 text-muted-foreground">
								The Pi status bridge integration is
								{integrationStatusLabel(piBridge.status).toLowerCase()}. No live agent activity can
								be inferred from an inactive bridge.
							</p>
						</CardContent>
					</Card>
				{/if}
			</CardContent>
		</Card>

		{#if agentList.length === 0}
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
		{:else}
			<div class="grid gap-4">
				{#each agentList as agent (`${agent.agent_type}:${agent.session_id}`)}
					<Card>
						<CardHeader>
							<div class="flex flex-wrap items-start justify-between gap-3">
								<div class="min-w-0">
									<CardTitle class="flex flex-wrap items-center gap-2 text-base">
										<Bot class="size-4" />
										<span>{agent.agent_type}</span>
										<Badge variant="outline" class={stateBadgeClass(agent.state)}>
											{stateLabel(agent.state)}
										</Badge>
										{#if agent.state === 'stale'}
											<Badge variant="secondary">
												Reported: {stateLabel(agent.reported_state)}
											</Badge>
										{/if}
									</CardTitle>
									<CardDescription class="mt-1 font-mono text-xs break-all">
										Session: {agent.session_id}
									</CardDescription>
								</div>
								<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
									<span>Status: {formatTimestamp(agent.status_updated_at_unix_ms)}</span>
									<span>
										Heartbeat: {formatTimestamp(agent.heartbeat_unix_ms)}
										({secondsAgo(agent.heartbeat_unix_ms)})
									</span>
								</div>
							</div>
						</CardHeader>
						<CardContent class="space-y-3 text-sm">
							<div class="flex flex-wrap items-center gap-2 text-xs">
								<Badge variant="outline">{workspaceMatchLabel(agent)}</Badge>
								{#if agent.workspace.match_kind !== 'unmatched'}
									<span class="flex items-center gap-1 text-muted-foreground">
										<GitBranch class="size-3.5" />
										{workspaceBranch(agent)}
									</span>
								{/if}
							</div>

							<p class="text-xs text-muted-foreground">
								Workspace:
								<code class="font-mono break-all">{agent.workspace.workspace_path}</code>
							</p>

							{#if agent.workspace.match_kind === 'unmatched'}
								<p class="text-xs text-amber-700 dark:text-amber-400">
									Unassociated: this workspace path did not exactly match any discovered project or
									linked worktree.
								</p>
							{:else}
								<div class="rounded-lg border bg-muted/30 p-3 text-xs">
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
								</div>
							{/if}
						</CardContent>
					</Card>
				{/each}
			</div>
		{/if}
	{/if}
</div>

<script lang="ts">
	import { onMount } from 'svelte';
	import Boxes from '@lucide/svelte/icons/boxes';
	import CircleX from '@lucide/svelte/icons/circle-x';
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
	import UsageBar from '#lib/components/usage-bar.svelte';
	import {
		cacheWarning,
		environmentLabel,
		formatBytes,
		formatDuration,
		formatPercent,
		formatTimestamp,
		dockerMetadataSourceLabel,
		portLabel,
		type ContainerHealth,
		type ContainerState,
		type SharedServiceKind
	} from '#lib/infrastructure';
	import { containers } from '#lib/containers.svelte';

	const snapshot = $derived(containers.status?.snapshot ?? null);
	const freshness = $derived(containers.status?.freshness ?? 'unavailable');
	const dockerMetadata = $derived(containers.status?.docker_metadata ?? null);
	const connected = $derived(containers.status?.collector.connected ?? false);
	const initialLoading = $derived(
		containers.loading && containers.status === null && containers.error === null
	);
	const currentCacheWarning = $derived(cacheWarning(connected, freshness));

	onMount(() => {
		containers.start();
		return () => containers.stop();
	});

	function sharedServiceLabel(kind: SharedServiceKind): string {
		switch (kind) {
			case 'postgresql':
				return 'PostgreSQL';
			case 'redis':
				return 'Redis';
			default:
				return 'Shared service';
		}
	}

	function stateLabel(state: ContainerState): string {
		return state.charAt(0).toUpperCase() + state.slice(1);
	}

	function healthLabel(health: ContainerHealth): string {
		switch (health) {
			case 'none':
				return 'No health check';
			case 'starting':
				return 'Health starting';
			case 'healthy':
				return 'Healthy';
			case 'unhealthy':
				return 'Unhealthy';
			default:
				return 'Health unknown';
		}
	}

	function stateVariant(
		state: ContainerState
	): 'default' | 'secondary' | 'destructive' | 'outline' {
		switch (state) {
			case 'running':
				return 'default';
			case 'dead':
				return 'destructive';
			case 'paused':
			case 'restarting':
				return 'secondary';
			default:
				return 'outline';
		}
	}

	function healthVariant(
		health: ContainerHealth
	): 'default' | 'secondary' | 'destructive' | 'outline' {
		switch (health) {
			case 'healthy':
				return 'default';
			case 'unhealthy':
				return 'destructive';
			case 'starting':
				return 'secondary';
			default:
				return 'outline';
		}
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Containers</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only Docker inventory and container-scoped usage from the host collector.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			{#if snapshot}
				<Badge variant="outline">{snapshot.docker.status}</Badge>
				<Badge
					variant="outline"
					class={snapshot.environment === 'container'
						? 'border-amber-500/40 text-amber-700 dark:text-amber-400'
						: 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400'}
				>
					{environmentLabel(snapshot.environment)}
				</Badge>
			{/if}
			{#if containers.status}
				<Badge variant={freshness === 'stale' ? 'destructive' : 'secondary'}>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			{#if dockerMetadata}
				<Badge variant="outline">{dockerMetadataSourceLabel(dockerMetadata.source)}</Badge>
				{#if dockerMetadata.source === 'bridge'}
					<Badge variant={dockerMetadata.freshness === 'stale' ? 'destructive' : 'secondary'}>
						Bridge {dockerMetadata.freshness}
					</Badge>
				{/if}
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={containers.loading}
				onclick={() => containers.refresh()}
			>
				<RefreshCw class={containers.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
				Refresh
			</Button>
		</div>
	</div>

	{#if containers.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					Containers request failed
				</CardTitle>
				<CardDescription>{containers.error}</CardDescription>
			</CardHeader>
		</Card>
	{/if}

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading Docker inventory…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					Container inventory unavailable
				</CardTitle>
				<CardDescription>
					No container snapshot is available from the collector. Start the collector and retry.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if containers.status?.collector.last_error}
					<p class="text-destructive">{containers.status.collector.last_error}</p>
				{/if}
				<Button
					variant="outline"
					size="sm"
					disabled={containers.loading}
					onclick={() => containers.refresh()}
				>
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else}
		{#if snapshot.environment === 'container'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container provenance: this snapshot was collected inside a container and is not native
					host Docker data.
				</CardContent>
			</Card>
		{/if}

		{#if currentCacheWarning === 'disconnected'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing the last cached Docker snapshot
						{#if containers.status?.collector.last_error}
							after error: {containers.status.collector.last_error}
						{/if}.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if currentCacheWarning === 'stale'}
			<Card class="border-destructive/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium text-destructive">Stale Docker snapshot</p>
					<p class="mt-1 text-muted-foreground">
						Last successful collector refresh was
						{containers.status?.snapshot_age_seconds ?? 'several'} seconds ago.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if dockerMetadata?.source === 'bridge' && dockerMetadata.freshness === 'stale'}
			<Card class="border-destructive/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium text-destructive">Docker metadata stale</p>
					<p class="mt-1 text-muted-foreground">
						The Docker metadata snapshot is {dockerMetadata.snapshot_age_seconds ?? 'several'} seconds
						old. Last validated inventory is retained but is not live Docker data.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if dockerMetadata?.partial}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Docker metadata partial: optional Docker collection work did not complete for all
					containers or metrics.
				</CardContent>
			</Card>
		{/if}

		{#if dockerMetadata?.error && snapshot.docker.status === 'available'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Docker metadata warning: {dockerMetadata.error}
				</CardContent>
			</Card>
		{/if}

		{#if snapshot.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Container inventory or optional enrichment was truncated by configured bounds. Not all
					containers or metrics may be shown.
				</CardContent>
			</Card>
		{/if}

		<div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			{#if containers.status?.snapshot_age_seconds !== null && containers.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {containers.status.snapshot_age_seconds}s</span>
			{/if}
		</div>

		{#if snapshot.docker.status === 'available'}
			<div class="grid gap-3 sm:grid-cols-2">
				<Card>
					<CardHeader class="pb-2">
						<CardDescription>Running containers</CardDescription>
						<CardTitle class="text-2xl">
							{snapshot.running_count !== null ? snapshot.running_count : 'Not reported'}
						</CardTitle>
						{#if snapshot.truncated}
							<p class="text-xs text-muted-foreground">Collected lower bound (truncated)</p>
						{/if}
					</CardHeader>
				</Card>
				<Card>
					<CardHeader class="pb-2">
						<CardDescription>Stopped containers</CardDescription>
						<CardTitle class="text-2xl">
							{snapshot.stopped_count !== null ? snapshot.stopped_count : 'Not reported'}
						</CardTitle>
						{#if snapshot.truncated}
							<p class="text-xs text-muted-foreground">Collected lower bound (truncated)</p>
						{/if}
					</CardHeader>
				</Card>
			</div>
		{/if}

		{#if dockerMetadata?.source === 'bridge'}
			<div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
				<span>Docker metadata source: {dockerMetadataSourceLabel(dockerMetadata.source)}</span>
				{#if dockerMetadata.published_at_unix_ms !== null}
					<span>Published {formatTimestamp(dockerMetadata.published_at_unix_ms)}</span>
				{/if}
				{#if dockerMetadata.snapshot_age_seconds !== null}
					<span>Docker metadata age: {dockerMetadata.snapshot_age_seconds}s</span>
				{/if}
				{#if dockerMetadata.sequence !== null}
					<span>Sequence {dockerMetadata.sequence}</span>
				{/if}
			</div>
		{/if}

		{#if snapshot.docker.status === 'disabled'}
			<Card>
				<CardHeader>
					<CardTitle>Docker monitoring disabled</CardTitle>
					<CardDescription>
						Docker inventory is not enabled on the native host collector. This does not mean that no
						containers exist.
					</CardDescription>
				</CardHeader>
			</Card>
		{:else if snapshot.docker.status === 'unsupported'}
			<Card class="border-amber-500/40">
				<CardHeader>
					<CardTitle>Docker monitoring unsupported here</CardTitle>
					<CardDescription>
						Docker integration requires an explicitly enabled native host collector. No Docker
						socket was accessed from this container.
					</CardDescription>
				</CardHeader>
			</Card>
		{:else if snapshot.docker.status === 'unavailable'}
			<Card class="border-destructive/40">
				<CardHeader>
					<CardTitle class="text-destructive">Docker unavailable</CardTitle>
					<CardDescription>
						The collector is reachable, but Docker could not be queried.
						{snapshot.docker.reason ?? 'No Docker error detail is available.'}
					</CardDescription>
				</CardHeader>
			</Card>
		{:else if snapshot.containers.length === 0}
			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2">
						<Boxes class="size-4" />
						No containers found
					</CardTitle>
					<CardDescription>
						Docker is available and returned an empty running and stopped container inventory.
					</CardDescription>
				</CardHeader>
			</Card>
		{:else}
			<div class="space-y-4">
				{#each snapshot.containers as container (container.id)}
					<Card>
						<CardHeader>
							<div class="flex flex-wrap items-start justify-between gap-3">
								<div class="min-w-0">
									<CardTitle class="flex flex-wrap items-center gap-2 text-base">
										<Boxes class="size-4" />
										<span class="break-all">{container.name}</span>
										{#if container.devcontainer}
											<Badge variant="secondary">DevContainer</Badge>
										{/if}
										{#if container.shared_service}
											<Badge variant="secondary">
												{sharedServiceLabel(container.shared_service)}
											</Badge>
										{/if}
									</CardTitle>
									<CardDescription class="mt-1 font-mono text-xs break-all">
										{container.image}
									</CardDescription>
								</div>
								<div class="flex flex-wrap gap-2">
									<Badge variant={stateVariant(container.state)}>
										{stateLabel(container.state)}
									</Badge>
									<Badge variant={healthVariant(container.health)}>
										{healthLabel(container.health)}
									</Badge>
								</div>
							</div>
						</CardHeader>
						<CardContent class="space-y-4 text-sm">
							<div class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
								<span>ID {container.id.slice(0, 12)}</span>
								<span>
									Created {container.created_at_unix_ms !== null
										? formatTimestamp(container.created_at_unix_ms)
										: 'unavailable'}
								</span>
								<span>
									Uptime {container.uptime_seconds !== null
										? formatDuration(container.uptime_seconds)
										: container.state === 'running'
											? 'unavailable'
											: 'not applicable'}
								</span>
								{#if container.statistics.sampled_at_unix_ms !== null}
									<span>
										Stats sampled {formatTimestamp(container.statistics.sampled_at_unix_ms)}
									</span>
								{/if}
							</div>
							<div class="text-xs text-muted-foreground">
								{#if container.ports === null}
									<span>Port data not reported</span>
								{:else if container.ports.length === 0}
									<span>No ports reported</span>
								{:else}
									<span class="font-medium text-foreground">Ports:</span>
									<span>{container.ports.map(portLabel).join(', ')}</span>
								{/if}
							</div>
							<div class="grid gap-4 md:grid-cols-2">
								<UsageBar
									label={`Container CPU on ${container.name}`}
									value={container.statistics.cpu_percent.value}
									status={container.statistics.cpu_percent.status}
									detail={container.statistics.cpu_percent.value !== null
										? formatPercent(container.statistics.cpu_percent.value)
										: 'Unavailable'}
									reason={container.statistics.cpu_percent.reason}
								/>
								<UsageBar
									label={`Container memory on ${container.name}`}
									value={container.statistics.memory_usage_percent.value}
									status={container.statistics.memory_usage_percent.status}
									detail={container.statistics.memory_usage_percent.value !== null &&
									container.statistics.memory_used_bytes.value !== null &&
									container.statistics.memory_limit_bytes.value !== null
										? `${formatBytes(container.statistics.memory_used_bytes.value)} of ${formatBytes(container.statistics.memory_limit_bytes.value)} (${formatPercent(container.statistics.memory_usage_percent.value)})`
										: 'Unavailable'}
									reason={container.statistics.memory_usage_percent.reason}
								/>
							</div>
						</CardContent>
					</Card>
				{/each}
			</div>
		{/if}
	{/if}
</div>

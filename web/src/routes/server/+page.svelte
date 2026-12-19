<script lang="ts">
	import { onMount } from 'svelte';
	import Activity from '@lucide/svelte/icons/activity';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Cpu from '@lucide/svelte/icons/cpu';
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
		formatBytes,
		formatDuration,
		formatPercent,
		formatTimestamp,
		metricStatusLabel,
		environmentLabel,
		cacheWarning
	} from '#lib/infrastructure';
	import { system } from '#lib/system.svelte';

	const snapshot = $derived(system.status?.snapshot ?? null);
	const freshness = $derived(system.status?.freshness ?? 'unavailable');
	const connected = $derived(system.status?.collector.connected ?? false);
	const initialLoading = $derived(
		system.loading && system.status === null && system.error === null
	);
	const memory = $derived(snapshot?.memory.value ?? null);
	const swap = $derived(snapshot?.swap.value ?? null);
	const load = $derived(snapshot?.cpu.load_averages.value ?? null);
	const currentCacheWarning = $derived(cacheWarning(connected, freshness));

	onMount(() => {
		system.start();
		return () => system.stop();
	});
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Server</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Read-only resource metrics collected through the native collector boundary.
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
					{environmentLabel(snapshot.environment)}
				</Badge>
			{/if}
			{#if system.status}
				<Badge variant={freshness === 'stale' ? 'destructive' : 'secondary'}>
					{freshness === 'fresh' ? 'Fresh' : freshness === 'stale' ? 'Stale' : 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={system.loading}
				onclick={() => system.refresh()}
			>
				<RefreshCw class={system.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
				Refresh
			</Button>
		</div>
	</div>

	{#if system.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					System request failed
				</CardTitle>
				<CardDescription>{system.error}</CardDescription>
			</CardHeader>
		</Card>
	{/if}

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" />
				Loading system resource metrics…
			</CardContent>
		</Card>
	{:else if snapshot === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" />
					System metrics unavailable
				</CardTitle>
				<CardDescription>
					No system snapshot is available from the collector. Start the collector and retry.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm">
				{#if system.status?.collector.last_error}
					<p class="text-destructive">{system.status.collector.last_error}</p>
				{/if}
				<Button
					variant="outline"
					size="sm"
					disabled={system.loading}
					onclick={() => system.refresh()}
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
					Container provenance: CPU, memory, swap, and disk values describe this container's view,
					not actual native host resources.
				</CardContent>
			</Card>
		{/if}

		{#if currentCacheWarning === 'disconnected'}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing the last cached system snapshot
						{#if system.status?.collector.last_error}
							after error: {system.status.collector.last_error}
						{/if}.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if currentCacheWarning === 'stale'}
			<Card class="border-destructive/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium text-destructive">Stale system snapshot</p>
					<p class="mt-1 text-muted-foreground">
						Last successful refresh was {system.status?.snapshot_age_seconds ?? 'several'} seconds ago.
					</p>
				</CardContent>
			</Card>
		{/if}

		{#if snapshot.truncated}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm text-amber-800 dark:text-amber-300">
					Mount results were truncated by collection or protocol limits.
				</CardContent>
			</Card>
		{/if}

		<div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
			<span>Collected {formatTimestamp(snapshot.collected_at_unix_ms)}</span>
			<span>
				Sampled {formatTimestamp(snapshot.sample_started_at_unix_ms)} –
				{formatTimestamp(snapshot.sample_completed_at_unix_ms)}
			</span>
			{#if system.status?.snapshot_age_seconds !== null && system.status?.snapshot_age_seconds !== undefined}
				<span>Snapshot age: {system.status.snapshot_age_seconds}s</span>
			{/if}
		</div>

		<div class="grid gap-4 lg:grid-cols-2">
			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<Server class="size-4" />
						Host identity
					</CardTitle>
					<CardDescription>Identity and uptime captured with this resource sample.</CardDescription>
				</CardHeader>
				<CardContent class="space-y-3 text-sm">
					<div class="flex justify-between gap-4">
						<span class="text-muted-foreground">Hostname</span>
						<span class="font-medium break-all">{snapshot.hostname}</span>
					</div>
					<div class="flex justify-between gap-4">
						<span class="text-muted-foreground">Operating system</span>
						<span class="text-right">
							{snapshot.os_name}{snapshot.os_version ? ` ${snapshot.os_version}` : ''}
						</span>
					</div>
					<div class="flex justify-between gap-4">
						<span class="text-muted-foreground">Uptime</span>
						<span>{formatDuration(snapshot.uptime_seconds)}</span>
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
						{snapshot.cpu.model ?? 'CPU model unavailable'} ·
						{#if snapshot.cpu.logical_cores.value !== null}
							{snapshot.cpu.logical_cores.value} logical cores
						{:else}
							Logical core count {metricStatusLabel(
								snapshot.cpu.logical_cores.status
							).toLowerCase()}
						{/if}
					</CardDescription>
				</CardHeader>
				<CardContent class="space-y-4">
					<UsageBar
						label="Overall CPU utilization"
						value={snapshot.cpu.usage_percent.value}
						status={snapshot.cpu.usage_percent.status}
						detail={snapshot.cpu.usage_percent.value !== null
							? formatPercent(snapshot.cpu.usage_percent.value)
							: 'Unavailable'}
						reason={snapshot.cpu.usage_percent.reason}
					/>
					<div class="text-sm">
						<span class="text-muted-foreground">Load averages (1 / 5 / 15 min)</span>
						{#if load}
							<p class="mt-1 font-medium">{load.one} / {load.five} / {load.fifteen}</p>
						{:else}
							<p class="mt-1 text-muted-foreground">
								{metricStatusLabel(snapshot.cpu.load_averages.status)}
							</p>
						{/if}
					</div>
					<div class="flex items-center gap-2 text-sm">
						<Thermometer class="size-4 text-muted-foreground" />
						<span class="text-muted-foreground">CPU temperature</span>
						{#if snapshot.temperature_celsius.value !== null}
							<span class="font-medium">{snapshot.temperature_celsius.value.toFixed(1)} °C</span>
						{:else}
							<span class="text-muted-foreground">
								{metricStatusLabel(snapshot.temperature_celsius.status)}
							</span>
						{/if}
					</div>
					{#if snapshot.temperature_celsius.value === null && snapshot.temperature_celsius.reason}
						<p class="text-xs text-muted-foreground">{snapshot.temperature_celsius.reason}</p>
					{/if}
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<Activity class="size-4" />
						Memory and swap
					</CardTitle>
					<CardDescription>Kernel-reported physical memory and swap counters.</CardDescription>
				</CardHeader>
				<CardContent class="space-y-5">
					{#if memory}
						<UsageBar
							label="RAM used"
							value={memory.used_percent}
							status="available"
							detail={`${formatBytes(memory.used_bytes)} of ${formatBytes(memory.total_bytes)} (${formatPercent(memory.used_percent)})`}
						/>
						<p class="text-sm text-muted-foreground">
							{formatBytes(memory.available_bytes)} available
						</p>
					{:else}
						<UsageBar
							label="RAM used"
							value={null}
							status={snapshot.memory.status}
							detail="Unavailable"
							reason={snapshot.memory.reason}
						/>
					{/if}

					{#if swap && swap.total_bytes === 0}
						<p class="text-sm text-muted-foreground">No swap configured.</p>
					{:else if swap}
						<UsageBar
							label="Swap used"
							value={swap.used_percent.value}
							status={swap.used_percent.status}
							detail={swap.used_percent.value !== null
								? `${formatBytes(swap.used_bytes)} of ${formatBytes(swap.total_bytes)} (${formatPercent(swap.used_percent.value)})`
								: 'Unavailable'}
							reason={swap.used_percent.reason}
						/>
					{:else}
						<UsageBar
							label="Swap used"
							value={null}
							status={snapshot.swap.status}
							detail="Unavailable"
							reason={snapshot.swap.reason}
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
					{#if snapshot.mounts.length === 0}
						<p class="text-sm text-muted-foreground">No mount points are configured.</p>
					{:else}
						{#each snapshot.mounts as mount (mount.path)}
							<div class="space-y-1">
								<p class="font-mono text-xs break-all">{mount.path}</p>
								<UsageBar
									label={`Disk used on ${mount.path}`}
									value={mount.usage.value?.used_percent ?? null}
									status={mount.usage.status}
									detail={mount.usage.value
										? `${formatBytes(mount.usage.value.used_bytes)} of ${formatBytes(mount.usage.value.total_bytes)} (${formatPercent(mount.usage.value.used_percent)})`
										: 'Unavailable'}
									reason={mount.usage.reason}
								/>
								{#if mount.usage.value}
									<p class="text-xs text-muted-foreground">
										{formatBytes(mount.usage.value.available_bytes)} available
									</p>
								{/if}
							</div>
						{/each}
					{/if}
				</CardContent>
			</Card>
		</div>
	{/if}
</div>

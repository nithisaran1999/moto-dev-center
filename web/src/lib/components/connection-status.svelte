<script lang="ts">
	import CircleCheck from '@lucide/svelte/icons/circle-check';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import { health } from '#lib/health.svelte';
	import { Badge } from '#lib/components/ui/badge';
	import { cn } from '#lib/utils';

	const label = $derived(
		health.state === 'connected'
			? 'Backend connected'
			: health.state === 'checking'
				? 'Checking backend…'
				: 'Backend unavailable'
	);
</script>

<Badge
	variant="outline"
	class={cn(
		'gap-1.5 py-1',
		health.state === 'connected' && 'border-emerald-500/40 text-emerald-700 dark:text-emerald-400',
		health.state === 'unavailable' && 'border-destructive/40 text-destructive',
		health.state === 'checking' && 'text-muted-foreground'
	)}
	title={health.lastCheckedAt
		? `Last checked ${health.lastCheckedAt.toLocaleTimeString()}`
		: 'Checking backend health'}
>
	{#if health.state === 'connected'}
		<CircleCheck class="size-3.5" />
	{:else if health.state === 'unavailable'}
		<CircleX class="size-3.5" />
	{:else}
		<LoaderCircle class="size-3.5 animate-spin" />
	{/if}
	<span>{label}</span>
</Badge>

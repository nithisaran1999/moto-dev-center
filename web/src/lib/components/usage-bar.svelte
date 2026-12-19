<script lang="ts">
	import { metricStatusLabel, usageBarWidth, type MetricStatus } from '#lib/infrastructure';

	interface Props {
		label: string;
		value: number | null;
		status: MetricStatus;
		detail: string;
		reason?: string | null;
	}

	let { label, value, status, detail, reason = null }: Props = $props();
	const width = $derived(usageBarWidth(value ?? 0));
</script>

<div class="space-y-2">
	<div class="flex flex-wrap items-center justify-between gap-2 text-sm">
		<span class="font-medium">{label}</span>
		{#if value !== null && status === 'available'}
			<span class="text-muted-foreground">{detail}</span>
		{:else}
			<span class="text-muted-foreground">{metricStatusLabel(status)}</span>
		{/if}
	</div>
	{#if value !== null && status === 'available'}
		<div
			class="h-2 overflow-hidden rounded-full bg-muted"
			role="progressbar"
			aria-label={label}
			aria-valuemin={0}
			aria-valuemax={100}
			aria-valuenow={width}
			aria-valuetext={detail}
		>
			<div
				class="h-full rounded-full bg-primary transition-[width]"
				style:width={`${width}%`}
			></div>
		</div>
	{:else if reason}
		<p class="text-xs text-muted-foreground">{reason}</p>
	{/if}
</div>

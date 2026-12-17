<script lang="ts">
	import { Badge } from '#lib/components/ui/badge';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import DemoBadge from '#lib/components/demo-badge.svelte';

	export interface DemoMetric {
		label: string;
		value: string;
		hint: string;
	}

	let {
		title,
		description,
		metrics,
		items
	}: {
		title: string;
		description: string;
		metrics: DemoMetric[];
		items: string[];
	} = $props();
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">{title}</h1>
			<p class="mt-1 text-sm text-muted-foreground">{description}</p>
		</div>
		<DemoBadge />
	</div>

	<div class="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
		{#each metrics as metric (metric.label)}
			<Card>
				<CardHeader>
					<CardDescription class="flex items-center justify-between gap-2">
						<span>{metric.label}</span>
						<Badge variant="outline">Demo</Badge>
					</CardDescription>
					<CardTitle class="text-2xl tabular-nums">{metric.value}</CardTitle>
				</CardHeader>
				<CardContent>
					<p class="text-xs text-muted-foreground">{metric.hint}</p>
				</CardContent>
			</Card>
		{/each}
	</div>

	<Card>
		<CardHeader>
			<CardTitle class="flex items-center gap-2">
				Placeholder list
				<Badge variant="outline">Demo data</Badge>
			</CardTitle>
			<CardDescription>
				This list is illustrative only until the real integration is implemented.
			</CardDescription>
		</CardHeader>
		<CardContent>
			<ul class="space-y-2 text-sm">
				{#each items as item (item)}
					<li
						class="flex items-center justify-between gap-3 rounded-md border bg-muted/40 px-3 py-2"
					>
						<span>{item}</span>
						<Badge variant="secondary">Demo</Badge>
					</li>
				{/each}
			</ul>
		</CardContent>
	</Card>
</div>

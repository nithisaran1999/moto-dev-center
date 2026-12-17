<script lang="ts">
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import DemoBadge from '#lib/components/demo-badge.svelte';
	import ConnectionStatus from '#lib/components/connection-status.svelte';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import { health } from '#lib/health.svelte';

	const demoMetrics = [
		{ label: 'Projects', value: '4', hint: 'Placeholder project count' },
		{ label: 'Open tasks', value: '12', hint: 'Placeholder task count' },
		{ label: 'Agents', value: '3', hint: 'Placeholder agent count' },
		{ label: 'Worktrees', value: '7', hint: 'Placeholder worktree count' }
	];

	const demoActivity = [
		'Demo: project scaffold task queued',
		'Demo: agent session finished',
		'Demo: OpenSpec change validated',
		'Demo: worktree created'
	];

	async function refreshHealth() {
		await health.check();
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Overview</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Private, self-hosted developer control plane for projects, agents, and server resources.
			</p>
		</div>
	</div>

	<div class="grid gap-4 lg:grid-cols-3">
		<Card class="lg:col-span-2">
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					Backend connection
					<Badge variant="secondary">Live</Badge>
				</CardTitle>
				<CardDescription>
					Status is read from the real <code class="font-mono text-xs">GET /api/health</code> endpoint.
				</CardDescription>
			</CardHeader>
			<CardContent class="flex flex-wrap items-center gap-3">
				<ConnectionStatus />
				<Button variant="outline" size="sm" onclick={refreshHealth}>
					<RefreshCw class="size-3.5" />
					Refresh
				</Button>
				<span class="text-xs text-muted-foreground">
					{#if health.lastCheckedAt}
						Last checked {health.lastCheckedAt.toLocaleTimeString()}
					{:else}
						Waiting for first check
					{/if}
				</span>
			</CardContent>
		</Card>

		<Card>
			<CardHeader>
				<CardTitle class="text-base">Foundation scope</CardTitle>
				<CardDescription>Bootstrap only</CardDescription>
			</CardHeader>
			<CardContent class="space-y-2 text-sm text-muted-foreground">
				<p>Rust Axum API, SvelteKit static SPA, and Just workflow.</p>
				<p>No host collectors, Docker socket access, or auth yet.</p>
			</CardContent>
		</Card>
	</div>

	<div class="flex items-center justify-between gap-3">
		<h2 class="text-lg font-semibold">Demo dashboard data</h2>
		<DemoBadge />
	</div>

	<div class="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
		{#each demoMetrics as metric (metric.label)}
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
				Recent activity
				<Badge variant="outline">Demo data</Badge>
			</CardTitle>
			<CardDescription>Mock activity shown only to preview the dashboard layout.</CardDescription>
		</CardHeader>
		<CardContent>
			<ul class="space-y-2 text-sm">
				{#each demoActivity as item (item)}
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

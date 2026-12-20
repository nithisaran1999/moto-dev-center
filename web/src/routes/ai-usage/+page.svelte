<script lang="ts">
	import { onMount } from 'svelte';
	import BarChart3 from '@lucide/svelte/icons/bar-chart-3';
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
	import {
		aiUsage,
		aiUsageStateLabel,
		aiUsageStateMessage,
		aiUsageUiState,
		availabilityLabel,
		costBasisLabel,
		formatCacheHitRatio,
		formatDurationSec,
		formatInteger,
		formatNanoUsd,
		formatPercent,
		formatResetCountdown,
		formatTimestamp,
		formatTokenCount,
		providerLabel,
		type AiUsageBreakdown,
		type AiUsageCostSummary,
		type AiUsagePeriod,
		type AiUsageQueryParams
	} from '#lib/ai-usage.svelte';

	const status = $derived(aiUsage.status);
	const metadata = $derived(status?.metadata ?? null);
	const subscriptions = $derived(status?.subscriptions.providers ?? []);
	const accountProviders = $derived(status?.account_usage.providers ?? []);
	const project = $derived(status?.project_usage ?? null);
	const projectSummary = $derived(project?.summary ?? null);
	const buckets = $derived(project?.buckets ?? []);
	const filters = $derived(project?.available_filters ?? null);
	const integrations = $derived(status?.integrations ?? []);
	const viewState = $derived(aiUsageUiState(status));
	const message = $derived(aiUsageStateMessage(status));
	const initialLoading = $derived(
		aiUsage.loading && aiUsage.status === null && aiUsage.error === null
	);
	const connected = $derived(status?.collector.connected ?? false);
	let nowMs = $state(Date.now());

	onMount(() => {
		aiUsage.start();
		const timer = setInterval(() => (nowMs = Date.now()), 1000);
		return () => {
			aiUsage.stop();
			clearInterval(timer);
		};
	});

	function updateQuery(patch: Partial<AiUsageQueryParams>): void {
		aiUsage.updateQuery(patch);
	}
	function costText(cost: AiUsageCostSummary): string {
		if (cost.status === 'unavailable' || cost.total_nano_usd === null) return 'Unavailable';
		return formatNanoUsd(cost.total_nano_usd);
	}
	function percentWidth(value: number | null): string {
		if (value === null || !Number.isFinite(value)) return '0%';
		return `${Math.min(100, Math.max(0, value))}%`;
	}
	function maxOf(values: number[]): number {
		return Math.max(1, ...values);
	}
	function accountDailyTokens(row: {
		total_tokens: number | null;
		input_tokens: number | null;
		output_tokens: number | null;
		cache_read_tokens: number | null;
		cache_write_tokens: number | null;
	}): number {
		if (row.total_tokens !== null) return row.total_tokens;
		return (
			(row.input_tokens ?? 0) +
			(row.output_tokens ?? 0) +
			(row.cache_read_tokens ?? 0) +
			(row.cache_write_tokens ?? 0)
		);
	}
	function breakdownLabel(row: AiUsageBreakdown): string {
		if (row.provider || row.model)
			return `${row.provider ?? 'Unattributed provider'} / ${row.model ?? 'Unattributed model'}`;
		if (row.project_name || row.project_path)
			return row.project_name ?? row.project_path ?? 'Project';
		if (row.worktree_path) return row.worktree_path;
		if (row.session_key) return `Session ${row.session_key.slice(0, 8)}`;
		if (row.workspace_path) return `Unmatched: ${row.workspace_path}`;
		return 'Unattributed';
	}
	function periodLabel(period: AiUsagePeriod): string {
		return period === 'daily' ? 'Daily' : period === 'weekly' ? 'Weekly' : 'Monthly';
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">AI Usage</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Account-wide provider subscriptions/usage and locally observed Pi project usage, kept in
				separate accounting scopes.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			{#if metadata}
				<Badge variant="outline">
					{metadata.source === 'bridge' ? 'AI usage bridge' : 'Disabled'}
				</Badge>
				<Badge variant={viewState === 'unavailable' ? 'destructive' : 'secondary'}>
					{aiUsageStateLabel(viewState)}
				</Badge>
			{/if}
			{#if status?.freshness}
				<Badge variant={status.freshness === 'stale' ? 'destructive' : 'secondary'}>
					{status.freshness === 'fresh'
						? 'Fresh'
						: status.freshness === 'stale'
							? 'Stale'
							: 'Unavailable'}
				</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={aiUsage.loading}
				onclick={() => aiUsage.refresh()}
			>
				<RefreshCw class={aiUsage.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
				Refresh
			</Button>
		</div>
	</div>

	{#if aiUsage.error}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					AI usage request failed
				</CardTitle>
				<CardDescription>{aiUsage.error}</CardDescription>
			</CardHeader>
			<CardContent>
				<Button variant="outline" size="sm" onclick={() => aiUsage.refresh()}>
					<RefreshCw class="size-3.5" /> Retry
				</Button>
			</CardContent>
		</Card>
	{/if}

	<Card>
		<CardHeader>
			<CardTitle class="text-base">Filters</CardTitle>
			<CardDescription>
				Filters apply to local project usage; account-wide sections retain their scope with
				capability labels.
			</CardDescription>
		</CardHeader>
		<CardContent>
			<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Period
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.period}
						onchange={(event) =>
							updateQuery({ period: event.currentTarget.value as AiUsagePeriod })}
					>
						{#each ['daily', 'weekly', 'monthly'] as const as option (option)}
							<option value={option}>{periodLabel(option)}</option>
						{/each}
					</select>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					From (UTC)
					<input
						type="date"
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.from}
						onchange={(event) => updateQuery({ from: event.currentTarget.value })}
					/>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					To (UTC)
					<input
						type="date"
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.to}
						onchange={(event) => updateQuery({ to: event.currentTarget.value })}
					/>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Provider
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.provider}
						onchange={(event) => updateQuery({ provider: event.currentTarget.value })}
					>
						<option value="">All providers</option>
						{#each filters?.providers ?? [] as value (value)}<option {value}>{value}</option>{/each}
					</select>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Model
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.model}
						onchange={(event) => updateQuery({ model: event.currentTarget.value })}
					>
						<option value="">All models</option>
						{#each filters?.models ?? [] as value (value)}<option {value}>{value}</option>{/each}
					</select>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Project
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.project}
						onchange={(event) => updateQuery({ project: event.currentTarget.value })}
					>
						<option value="">All projects</option>
						{#each filters?.projects ?? [] as value (value)}<option {value}>{value}</option>{/each}
					</select>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Worktree
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.worktree}
						onchange={(event) => updateQuery({ worktree: event.currentTarget.value })}
					>
						<option value="">All worktrees</option>
						{#each filters?.worktrees ?? [] as value (value)}<option {value}>{value}</option>{/each}
					</select>
				</label>
				<label class="space-y-1 text-xs font-medium text-muted-foreground">
					Session
					<select
						class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
						value={aiUsage.query.session}
						onchange={(event) => updateQuery({ session: event.currentTarget.value })}
					>
						<option value="">All sessions</option>
						{#each filters?.sessions ?? [] as value (value)}<option {value}>
								Session {value.slice(0, 8)}
							</option>{/each}
					</select>
				</label>
			</div>
		</CardContent>
	</Card>

	{#if initialLoading}
		<Card>
			<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
				<LoaderCircle class="size-4 animate-spin" /> Loading AI usage…
			</CardContent>
		</Card>
	{:else if status === null}
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2">
					<CircleX class="size-4 text-destructive" /> AI usage unavailable
				</CardTitle>
				<CardDescription>
					No AI usage response is available from the API. Start the collector and publisher and
					retry.
				</CardDescription>
			</CardHeader>
		</Card>
	{:else}
		{#if !connected}
			<Card class="border-amber-500/40">
				<CardContent class="py-4 text-sm">
					<p class="font-medium">Collector disconnected</p>
					<p class="mt-1 text-muted-foreground">
						Showing cached AI usage data{status.collector.last_error
							? ` after error: ${status.collector.last_error}`
							: ''}.
					</p>
				</CardContent>
			</Card>
		{/if}
		{#if viewState !== 'available' && viewState !== 'empty'}
			<Card class={viewState === 'unavailable' ? 'border-destructive/40' : 'border-amber-500/40'}>
				<CardContent class="py-4 text-sm">
					<p class="font-medium">{aiUsageStateLabel(viewState)}</p>
					<p class="mt-1 text-muted-foreground">{message}</p>
				</CardContent>
			</Card>
		{/if}
		{#if status.warnings.length > 0 || metadata?.history_truncated}
			<Card class="border-amber-500/40">
				<CardContent class="space-y-1 py-4 text-sm text-amber-800 dark:text-amber-300">
					{#each status.warnings as warning (warning)}<p>{warning}</p>{/each}
					{#if metadata?.history_truncated}<p>
							Published history is truncated by retention or snapshot bounds.
						</p>{/if}
				</CardContent>
			</Card>
		{/if}
		<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
			{#if metadata?.published_at_unix_ms}<span>
					Published {formatTimestamp(metadata.published_at_unix_ms)}
				</span>{/if}
			{#if status.snapshot_age_seconds !== null}<span>
					Snapshot age: {status.snapshot_age_seconds}s
				</span>{/if}
			{#if metadata?.retention_days}<span>
					Retention: {metadata.retention_days} days (UTC buckets)
				</span>{/if}
			<span>
				Account-wide provider usage and locally observed project usage are separate scopes and are
				never summed.
			</span>
		</div>

		<!-- A. Subscriptions -->
		<Card>
			<CardHeader>
				<CardTitle class="text-base">A. Subscriptions</CardTitle>
				<CardDescription>
					OpenCode Go Plus and ChatGPT Plus provider usage limits, reset countdowns, and
					connection/freshness status.
				</CardDescription>
			</CardHeader>
			<CardContent>
				{#if subscriptions.length === 0}
					<p class="text-sm text-muted-foreground">
						Subscription limit monitoring is unavailable or disabled.
					</p>
				{:else}
					<div class="grid gap-4 lg:grid-cols-2">
						{#each subscriptions as provider (provider.provider)}
							<div class="space-y-3 rounded-lg border p-4">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div>
										<p class="font-medium">{providerLabel(provider.provider)}</p>
										<p class="text-xs text-muted-foreground">
											Plan: {provider.plan ?? 'Unavailable'} · Last sync: {formatTimestamp(
												provider.last_sync_unix_ms
											)}
										</p>
									</div>
									<div class="flex flex-wrap gap-2">
										<Badge variant={provider.enabled ? 'secondary' : 'outline'}>
											{provider.enabled ? 'Enabled' : 'Disabled'}
										</Badge>
										<Badge
											variant={provider.availability === 'unavailable' ? 'destructive' : 'outline'}
										>
											{availabilityLabel(provider.availability)}
										</Badge>
										<Badge variant="outline">{provider.freshness}</Badge>
									</div>
								</div>
								{#if provider.error}<p class="text-xs text-destructive">{provider.error}</p>{/if}
								{#if provider.windows.length === 0}
									<p class="text-sm text-muted-foreground">
										No subscription limit windows reported for this provider.
									</p>
								{:else}
									<div class="space-y-3">
										{#each provider.windows as window (window.key)}
											<div class="space-y-1">
												<div class="flex flex-wrap justify-between gap-2 text-xs">
													<span class="font-medium">{window.label}</span>
													<span class="text-muted-foreground">
														{window.used_percent !== null
															? `${formatPercent(window.used_percent)} used`
															: 'Usage unavailable'}
														{#if window.remaining_percent !== null}
															· {formatPercent(window.remaining_percent)} remaining{/if}
														· {formatResetCountdown(window.resets_at_unix_sec, nowMs)}
														{#if window.window_duration_minutes !== null}
															· {window.window_duration_minutes}m window{/if}
													</span>
												</div>
												<div
													class="h-2 overflow-hidden rounded-full bg-muted"
													role="progressbar"
													aria-label={`${providerLabel(provider.provider)} ${window.label}`}
													aria-valuemin={0}
													aria-valuemax={100}
													aria-valuenow={window.used_percent ?? 0}
												>
													<div
														class="h-full rounded-full bg-primary"
														style:width={percentWidth(window.used_percent)}
													></div>
												</div>
												<p class="text-[11px] text-muted-foreground">
													Status: {window.status}{window.resets_at_unix_sec !== null
														? ` · Reset at ${formatTimestamp(window.resets_at_unix_sec * 1000)}`
														: ''}
												</p>
											</div>
										{/each}
									</div>
								{/if}
								{#if provider.unsupported_fields.length > 0}
									<p class="text-xs text-muted-foreground">
										Unsupported: {provider.unsupported_fields.join(', ')}
									</p>
								{/if}
							</div>
						{/each}
					</div>
				{/if}
			</CardContent>
		</Card>

		<!-- B. Account Usage -->
		<Card>
			<CardHeader>
				<CardTitle class="text-base">B. Account Usage</CardTitle>
				<CardDescription>
					Account-wide provider daily usage. Provider/model, requests, cache, and reported costs
					appear only where officially supported.
				</CardDescription>
			</CardHeader>
			<CardContent>
				{#if accountProviders.length === 0}
					<p class="text-sm text-muted-foreground">
						Account-wide usage monitoring is unavailable or disabled.
					</p>
				{:else}
					<div class="space-y-5">
						{#each accountProviders as provider (provider.provider)}
							{@const maxTokens = maxOf(provider.daily.map(accountDailyTokens))}
							<div class="space-y-3 rounded-lg border p-4">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div>
										<p class="font-medium">
											{providerLabel(provider.provider)}
											<span class="text-xs font-normal text-muted-foreground">account-wide</span>
										</p>
										<p class="text-xs text-muted-foreground">
											Last sync: {formatTimestamp(provider.last_sync_unix_ms)}
										</p>
									</div>
									<div class="flex flex-wrap gap-2">
										<Badge variant={provider.enabled ? 'secondary' : 'outline'}>
											{provider.enabled ? 'Enabled' : 'Disabled'}
										</Badge>
										<Badge
											variant={provider.availability === 'unavailable' ? 'destructive' : 'outline'}
										>
											{availabilityLabel(provider.availability)}
										</Badge>
										<Badge variant="outline">{provider.freshness}</Badge>
									</div>
								</div>
								{#if provider.error}<p class="text-xs text-destructive">{provider.error}</p>{/if}
								{#if provider.unsupported_fields.length > 0}
									<p class="text-xs text-muted-foreground">
										Unsupported for this provider: {provider.unsupported_fields.join(', ')}
									</p>
								{/if}
								{#if provider.summary}
									<div class="grid gap-2 text-xs sm:grid-cols-2 lg:grid-cols-5">
										<div class="rounded border p-2">
											<p class="text-muted-foreground">Lifetime tokens</p>
											<p class="font-medium tabular-nums">
												{formatTokenCount(provider.summary.lifetime_tokens)}
											</p>
										</div>
										<div class="rounded border p-2">
											<p class="text-muted-foreground">Peak daily tokens</p>
											<p class="font-medium tabular-nums">
												{formatTokenCount(provider.summary.peak_daily_tokens)}
											</p>
										</div>
										<div class="rounded border p-2">
											<p class="text-muted-foreground">Longest turn</p>
											<p class="font-medium tabular-nums">
												{formatDurationSec(provider.summary.longest_running_turn_sec)}
											</p>
										</div>
										<div class="rounded border p-2">
											<p class="text-muted-foreground">Current streak</p>
											<p class="font-medium tabular-nums">
												{formatInteger(provider.summary.current_streak_days)} days
											</p>
										</div>
										<div class="rounded border p-2">
											<p class="text-muted-foreground">Longest streak</p>
											<p class="font-medium tabular-nums">
												{formatInteger(provider.summary.longest_streak_days)} days
											</p>
										</div>
									</div>
								{/if}
								{#if provider.daily.length === 0}
									<p class="text-sm text-muted-foreground">
										No account-wide daily usage rows are available for this provider/range.
									</p>
								{:else}
									<div
										class="space-y-2"
										role="list"
										aria-label={`${providerLabel(provider.provider)} account usage`}
									>
										{#each provider.daily.slice(0, 60) as row (`${provider.provider}-${row.day}-${row.provider_name ?? ''}-${row.model ?? ''}`)}
											<div class="space-y-1" role="listitem">
												<div class="flex flex-wrap justify-between gap-2 text-xs">
													<span class="font-medium">
														{row.day}
														{#if row.provider_name || row.model}
															· {row.provider_name ?? 'Unknown provider'} / {row.model ??
																'Unknown model'}{/if}
													</span>
													<span class="text-muted-foreground">
														{formatTokenCount(accountDailyTokens(row))} tokens
														{row.requests !== null
															? ` · ${formatInteger(row.requests)} requests`
															: ' · requests unavailable'}
														{row.cache_read_tokens !== null || row.cache_write_tokens !== null
															? ` · cache read ${formatTokenCount(row.cache_read_tokens)} / write ${formatTokenCount(row.cache_write_tokens)}`
															: ' · cache unavailable'}
														· {row.cost_status !== 'unavailable'
															? `${formatNanoUsd(row.cost_nano_usd)} (${costBasisLabel(row.cost_basis)})`
															: 'cost unavailable'}
													</span>
												</div>
												<div class="h-2 overflow-hidden rounded-full bg-muted" aria-hidden="true">
													<div
														class="h-full rounded-full bg-primary"
														style:width={percentWidth((accountDailyTokens(row) / maxTokens) * 100)}
													></div>
												</div>
											</div>
										{/each}
									</div>
								{/if}
							</div>
						{/each}
					</div>
				{/if}
			</CardContent>
		</Card>

		<!-- C. Project Usage -->
		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<BarChart3 class="size-4" /> C. Project Usage
				</CardTitle>
				<CardDescription>
					Locally observed Pi usage limited to opted-in participating projects, with exact
					project/worktree/session attribution.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-4">
				<div class="flex flex-wrap items-center gap-2">
					<Badge variant={project?.availability === 'unavailable' ? 'destructive' : 'outline'}>
						{project ? availabilityLabel(project.availability) : 'Unavailable'}
					</Badge>
					<span class="text-xs text-muted-foreground">
						{periodLabel(status.query.period)} · {project?.coverage ??
							'opt_in_participating_projects'} · only projects running the opted-in Pi extension are represented
					</span>
				</div>
				{#if projectSummary === null}
					<p class="text-sm text-muted-foreground">
						Local project usage is unavailable or disabled; values are not zero usage.
					</p>
				{:else}
					<div class="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
						<Card>
							<CardHeader>
								<CardDescription>Local total tokens</CardDescription><CardTitle
									class="text-2xl tabular-nums"
								>
									{formatTokenCount(projectSummary.total_tokens)}
								</CardTitle>
							</CardHeader><CardContent class="text-xs text-muted-foreground">
								Input {formatTokenCount(projectSummary.input_tokens)} · Output {formatTokenCount(
									projectSummary.output_tokens
								)}
							</CardContent>
						</Card>
						<Card>
							<CardHeader>
								<CardDescription>Local cache tokens</CardDescription><CardTitle
									class="text-2xl tabular-nums"
								>
									{formatTokenCount(
										projectSummary.cache_read_tokens + projectSummary.cache_write_tokens
									)}
								</CardTitle>
							</CardHeader><CardContent class="text-xs text-muted-foreground">
								Read {formatTokenCount(projectSummary.cache_read_tokens)} · Write {formatTokenCount(
									projectSummary.cache_write_tokens
								)}
							</CardContent>
						</Card>
						<Card>
							<CardHeader>
								<CardDescription>Local model requests</CardDescription><CardTitle
									class="text-2xl tabular-nums"
								>
									{formatInteger(projectSummary.request_count)}
								</CardTitle>
							</CardHeader><CardContent class="text-xs text-muted-foreground">
								Finalized Pi response/summary records; tool-result usage has 0 requests
							</CardContent>
						</Card>
						<Card>
							<CardHeader>
								<CardDescription>
									Estimated API cost (local, not subscription charge)
								</CardDescription><CardTitle class="text-2xl tabular-nums">
									{costText(projectSummary.cost)}
								</CardTitle>
							</CardHeader><CardContent class="text-xs text-muted-foreground">
								{costBasisLabel(projectSummary.cost.basis)} · cache hit {formatCacheHitRatio(
									projectSummary.cache_hit_ratio
								)}
							</CardContent>
						</Card>
					</div>
					{#if buckets.length > 0}
						{@const maxBucketTokens = maxOf(buckets.map((bucket) => bucket.total_tokens))}
						<div class="space-y-2" role="list" aria-label="Local AI usage time series">
							{#each buckets as bucket (bucket.bucket_start)}
								<div class="space-y-1" role="listitem">
									<div class="flex flex-wrap justify-between gap-2 text-xs">
										<span class="font-medium">{bucket.label}</span>
										<span class="text-muted-foreground">
											{formatTokenCount(bucket.total_tokens)} tokens · {formatInteger(
												bucket.request_count
											)} requests · cache hit {formatCacheHitRatio(bucket.cache_hit_ratio)} · {costText(
												bucket.cost
											)}
										</span>
									</div>
									<div class="h-2 overflow-hidden rounded-full bg-muted" aria-hidden="true">
										<div
											class="h-full rounded-full bg-primary"
											style:width={percentWidth((bucket.total_tokens / maxBucketTokens) * 100)}
										></div>
									</div>
								</div>
							{/each}
						</div>
					{:else}
						<p class="text-sm text-muted-foreground">
							No local usage was recorded in the selected range for participating projects.
						</p>
					{/if}
					<div class="grid gap-4 lg:grid-cols-2">
						<div class="overflow-x-auto rounded-lg border p-3">
							<p class="mb-2 text-sm font-medium">Provider / model breakdown</p>
							{#if (project?.models ?? []).length === 0}
								<p class="text-xs text-muted-foreground">
									No model usage rows for selected filters.
								</p>
							{:else}
								<table class="w-full text-left text-xs">
									<thead class="text-muted-foreground">
										<tr>
											<th class="py-1 pr-2">Provider / model</th><th class="py-1 pr-2 text-right">
												Tokens
											</th><th class="py-1 pr-2 text-right">Requests</th><th
												class="py-1 text-right"
											>
												Cost
											</th>
										</tr>
									</thead>
									<tbody>
										{#each project?.models ?? [] as row, index (`model-${index}`)}
											<tr class="border-t">
												<td class="py-1 pr-2">{breakdownLabel(row)}</td><td
													class="py-1 pr-2 text-right tabular-nums"
												>
													{formatTokenCount(row.total_tokens)}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatInteger(row.request_count)}
												</td><td class="py-1 text-right tabular-nums">{costText(row.cost)}</td>
											</tr>
										{/each}
									</tbody>
								</table>
							{/if}
						</div>
						<div class="overflow-x-auto rounded-lg border p-3">
							<p class="mb-2 text-sm font-medium">Project / worktree / session breakdown</p>
							{#if (project?.projects ?? []).length === 0 && (project?.worktrees ?? []).length === 0 && (project?.sessions ?? []).length === 0}
								<p class="text-xs text-muted-foreground">
									No project, worktree, or session rows for selected filters.
								</p>
							{:else}
								<table class="w-full text-left text-xs">
									<thead class="text-muted-foreground">
										<tr>
											<th class="py-1 pr-2">Scope</th><th class="py-1 pr-2 text-right">
												Tokens
											</th><th class="py-1 pr-2 text-right">Requests</th><th
												class="py-1 text-right"
											>
												Cost
											</th>
										</tr>
									</thead>
									<tbody>
										{#each project?.projects ?? [] as row, index (`project-${index}`)}
											<tr class="border-t">
												<td class="py-1 pr-2">
													{row.project_name ??
														row.workspace_path ??
														'Unmatched workspace'}{#if row.worktree_path}<span
															class="block text-[11px] text-muted-foreground"
														>
															{row.worktree_path}
														</span>{/if}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatTokenCount(row.total_tokens)}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatInteger(row.request_count)}
												</td><td class="py-1 text-right tabular-nums">{costText(row.cost)}</td>
											</tr>
										{/each}
										{#each project?.worktrees ?? [] as row, index (`worktree-${index}`)}
											<tr class="border-t">
												<td class="py-1 pr-2">
													{row.worktree_path ??
														row.workspace_path ??
														'Unmatched workspace'}{#if row.branch}<span
															class="block text-[11px] text-muted-foreground"
														>
															{row.branch}
														</span>{/if}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatTokenCount(row.total_tokens)}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatInteger(row.request_count)}
												</td><td class="py-1 text-right tabular-nums">{costText(row.cost)}</td>
											</tr>
										{/each}
										{#each project?.sessions ?? [] as row, index (`session-${index}`)}
											<tr class="border-t">
												<td class="py-1 pr-2">
													{row.session_key
														? `Session ${row.session_key.slice(0, 8)}`
														: 'Unknown session'}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatTokenCount(row.total_tokens)}
												</td><td class="py-1 pr-2 text-right tabular-nums">
													{formatInteger(row.request_count)}
												</td><td class="py-1 text-right tabular-nums">{costText(row.cost)}</td>
											</tr>
										{/each}
									</tbody>
								</table>
							{/if}
						</div>
					</div>
				{/if}
			</CardContent>
		</Card>

		<!-- D. Integrations -->
		<Card>
			<CardHeader>
				<CardTitle class="text-base">D. Integrations</CardTitle>
				<CardDescription>
					Provider and local Pi integration support, freshness, synchronization, and sanitized
					errors. No credentials are exposed.
				</CardDescription>
			</CardHeader>
			<CardContent>
				{#if integrations.length === 0}
					<p class="text-sm text-muted-foreground">No integration metadata is available.</p>
				{:else}
					<div class="grid gap-4 lg:grid-cols-3">
						{#each integrations as integration (integration.id)}
							<div class="space-y-2 rounded-lg border p-3 text-sm">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<p class="font-medium">{providerLabel(integration.id)}</p>
									<div class="flex gap-2">
										<Badge variant={integration.enabled ? 'secondary' : 'outline'}>
											{integration.enabled ? 'Enabled' : 'Disabled'}
										</Badge>
										<Badge
											variant={integration.status === 'unavailable' ? 'destructive' : 'outline'}
										>
											{availabilityLabel(integration.status)}
										</Badge>
									</div>
								</div>
								<p class="text-xs text-muted-foreground">
									Freshness: {integration.freshness} · Last attempt: {formatTimestamp(
										integration.last_attempt_unix_ms
									)} · Last success: {formatTimestamp(integration.last_success_unix_ms)}
								</p>
								{#if integration.backoff_until_unix_ms !== null}<p
										class="text-xs text-muted-foreground"
									>
										Backoff until: {formatTimestamp(integration.backoff_until_unix_ms)}
									</p>{/if}
								{#if integration.error}<p class="text-xs text-destructive">
										{integration.error}
									</p>{/if}
								{#if integration.unsupported_fields.length > 0}<p
										class="text-xs text-muted-foreground"
									>
										Unsupported: {integration.unsupported_fields.join(', ')}
									</p>{/if}
								{#if integration.supported_fields.length > 0}<p
										class="text-xs text-muted-foreground"
									>
										Supported: {integration.supported_fields.join(', ')}
									</p>{/if}
							</div>
						{/each}
					</div>
				{/if}
				<p class="mt-3 text-xs text-muted-foreground">
					Actual subscription charges: {status.subscription_charges.status} ({status
						.subscription_charges.reason}). No provider login, reset-credit, or credential controls
					exist here.
				</p>
			</CardContent>
		</Card>
	{/if}
</div>

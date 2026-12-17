<script lang="ts">
	import Monitor from '@lucide/svelte/icons/monitor';
	import Moon from '@lucide/svelte/icons/moon';
	import Sun from '@lucide/svelte/icons/sun';
	import { setMode, userPrefersMode } from 'mode-watcher';
	import { cn } from '#lib/utils';

	const options = [
		{ value: 'light', label: 'Light theme', icon: Sun },
		{ value: 'dark', label: 'Dark theme', icon: Moon },
		{ value: 'system', label: 'System theme', icon: Monitor }
	] as const;
</script>

<div
	class="inline-flex items-center gap-0.5 rounded-lg border bg-muted/60 p-0.5"
	role="group"
	aria-label="Theme"
>
	{#each options as option (option.value)}
		{@const Icon = option.icon}
		{@const active = userPrefersMode.current === option.value}
		<button
			type="button"
			aria-label={option.label}
			aria-pressed={active}
			title={option.label}
			onclick={() => setMode(option.value)}
			class={cn(
				'inline-flex size-7 items-center justify-center rounded-md transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
				active
					? 'bg-background text-foreground shadow-sm'
					: 'text-muted-foreground hover:text-foreground'
			)}
		>
			<Icon class="size-3.5" />
		</button>
	{/each}
</div>

<script lang="ts">
	import { page } from '$app/state';
	import Activity from '@lucide/svelte/icons/activity';
	import { navItems } from '#lib/navigation';
	import { cn } from '#lib/utils';

	let { onNavigate }: { onNavigate?: () => void } = $props();
</script>

<div class="flex h-full flex-col bg-sidebar text-sidebar-foreground">
	<a
		href="/"
		onclick={() => onNavigate?.()}
		class="flex h-14 shrink-0 items-center gap-2 border-b border-sidebar-border px-4"
	>
		<span
			class="flex size-8 items-center justify-center rounded-md bg-primary text-primary-foreground"
		>
			<Activity class="size-4" />
		</span>
		<span class="flex min-w-0 flex-col leading-tight">
			<span class="truncate text-sm font-semibold">Moto Dev Center</span>
			<span class="truncate text-[11px] text-muted-foreground">Developer Control Plane</span>
		</span>
	</a>

	<nav class="flex-1 space-y-1 overflow-y-auto p-3" aria-label="Dashboard navigation">
		{#each navItems as item (item.href)}
			{@const Icon = item.icon}
			{@const active =
				item.href === '/'
					? page.url.pathname === '/'
					: page.url.pathname === item.href || page.url.pathname.startsWith(`${item.href}/`)}
			<a
				href={item.href}
				onclick={() => onNavigate?.()}
				aria-current={active ? 'page' : undefined}
				class={cn(
					'flex items-center gap-2 rounded-md px-3 py-2 text-sm transition-colors',
					active
						? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
						: 'text-muted-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground'
				)}
			>
				<Icon class="size-4 shrink-0" />
				<span>{item.label}</span>
			</a>
		{/each}
	</nav>

	<div class="border-t border-sidebar-border p-3 text-xs text-muted-foreground">
		Modular monolith · Bootstrap
	</div>
</div>

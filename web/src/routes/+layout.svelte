<script lang="ts">
	import './layout.css';
	import favicon from '#lib/assets/favicon.svg';
	import { onMount } from 'svelte';
	import { ModeWatcher } from 'mode-watcher';
	import MenuIcon from '@lucide/svelte/icons/menu';
	import AppSidebar from '#lib/components/app-sidebar.svelte';
	import ConnectionStatus from '#lib/components/connection-status.svelte';
	import Toaster from '#lib/components/toaster.svelte';
	import ThemeSwitcher from '#lib/components/theme-switcher.svelte';
	import { Button } from '#lib/components/ui/button';
	import * as Sheet from '#lib/components/ui/sheet';
	import { health } from '#lib/health.svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let mobileOpen = $state(false);

	onMount(() => {
		health.start();
		return () => health.stop();
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>Moto Dev Center</title>
</svelte:head>

<ModeWatcher disableHeadScriptInjection />

<div class="flex min-h-screen bg-background">
	<aside class="hidden w-64 shrink-0 border-r lg:block">
		<div class="sticky top-0 h-screen">
			<AppSidebar />
		</div>
	</aside>

	<Sheet.Root bind:open={mobileOpen}>
		<Sheet.Content side="left" class="w-72 p-0">
			<Sheet.Title class="sr-only">Navigation</Sheet.Title>
			<Sheet.Description class="sr-only">Dashboard sections</Sheet.Description>
			<AppSidebar onNavigate={() => (mobileOpen = false)} />
		</Sheet.Content>
	</Sheet.Root>

	<div class="flex min-w-0 flex-1 flex-col">
		<header
			class="sticky top-0 z-30 flex h-14 items-center gap-3 border-b bg-background/95 px-4 backdrop-blur supports-[backdrop-filter]:bg-background/80 lg:px-6"
		>
			<Button
				variant="outline"
				size="icon-sm"
				class="lg:hidden"
				aria-label="Open navigation"
				onclick={() => (mobileOpen = true)}
			>
				<MenuIcon class="size-4" />
			</Button>
			<div class="min-w-0 flex-1">
				<p class="truncate text-sm font-medium">Moto Dev Center</p>
			</div>
			<ConnectionStatus />
			<ThemeSwitcher />
		</header>

		<main class="mx-auto w-full max-w-7xl flex-1 p-4 lg:p-6">
			{@render children()}
		</main>
	</div>
	<Toaster />
</div>

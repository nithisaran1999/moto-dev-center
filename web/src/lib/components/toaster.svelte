<script lang="ts">
	import CheckCircle2 from '@lucide/svelte/icons/check-circle-2';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Info from '@lucide/svelte/icons/info';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
	import X from '@lucide/svelte/icons/x';
	import { Button } from '#lib/components/ui/button';
	import { toast, toastKindLabel, type ToastKind } from '#lib/toast.svelte';

	function kindClasses(kind: ToastKind): string {
		switch (kind) {
			case 'success':
				return 'border-emerald-500/50 bg-card text-card-foreground';
			case 'error':
				return 'border-destructive/60 bg-card text-card-foreground';
			case 'warning':
				return 'border-amber-500/60 bg-card text-card-foreground';
			case 'info':
				return 'border-sky-500/50 bg-card text-card-foreground';
		}
	}

	function iconClasses(kind: ToastKind): string {
		switch (kind) {
			case 'success':
				return 'text-emerald-600 dark:text-emerald-400';
			case 'error':
				return 'text-destructive';
			case 'warning':
				return 'text-amber-600 dark:text-amber-400';
			case 'info':
				return 'text-sky-600 dark:text-sky-400';
		}
	}
</script>

<div
	class="pointer-events-none fixed inset-x-0 bottom-0 z-50 flex flex-col items-end gap-2 p-4 sm:top-16 sm:right-0 sm:bottom-auto sm:left-auto sm:max-w-md"
	role="region"
	aria-label="Notifications"
	aria-live="polite"
>
	{#each toast.toasts as item (item.id)}
		{@const Label = toastKindLabel(item.kind)}
		<div
			class={`pointer-events-auto flex w-full items-start gap-3 rounded-lg border p-3 shadow-lg ${kindClasses(item.kind)}`}
			role={item.kind === 'error' ? 'alert' : 'status'}
			aria-atomic="true"
			data-toast-kind={item.kind}
		>
			<span class={`mt-0.5 shrink-0 ${iconClasses(item.kind)}`} aria-hidden="true">
				{#if item.kind === 'success'}
					<CheckCircle2 class="size-4" />
				{:else if item.kind === 'error'}
					<CircleX class="size-4" />
				{:else if item.kind === 'warning'}
					<TriangleAlert class="size-4" />
				{:else}
					<Info class="size-4" />
				{/if}
			</span>
			<div class="min-w-0 flex-1">
				<p class="text-sm font-medium">
					<span class="sr-only">{Label}: </span>
					{item.title}
				</p>
				{#if item.message}
					<p class="mt-0.5 text-xs text-muted-foreground">{item.message}</p>
				{/if}
			</div>
			<Button
				variant="ghost"
				size="icon-xs"
				aria-label={`Dismiss ${Label.toLowerCase()} notification: ${item.title}`}
				onclick={() => toast.dismiss(item.id)}
			>
				<X class="size-3.5" />
			</Button>
		</div>
	{/each}
</div>

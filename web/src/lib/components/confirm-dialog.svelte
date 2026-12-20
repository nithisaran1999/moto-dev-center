<script lang="ts" module>
	let nextConfirmDialogId = 1;

	function reserveConfirmDialogId(): number {
		const id = nextConfirmDialogId;
		nextConfirmDialogId += 1;
		return id;
	}
</script>

<script lang="ts">
	import { Button } from '#lib/components/ui/button';

	let {
		open = $bindable(false),
		title,
		description,
		confirmLabel = 'Confirm',
		cancelLabel = 'Cancel',
		destructive = false,
		onconfirm,
		oncancel
	}: {
		open?: boolean;
		title: string;
		description: string;
		confirmLabel?: string;
		cancelLabel?: string;
		destructive?: boolean;
		onconfirm?: () => void | Promise<void>;
		oncancel?: () => void;
	} = $props();

	const instanceId = reserveConfirmDialogId();
	const titleId = `confirm-dialog-title-${instanceId}`;
	const descriptionId = `confirm-dialog-description-${instanceId}`;
	let dialog: HTMLDialogElement | undefined = $state();

	$effect(() => {
		const element = dialog;
		if (!element) return;
		if (open) {
			if (!element.open) element.showModal();
		} else if (element.open) {
			element.close();
		}
	});

	function cancel(): void {
		open = false;
		oncancel?.();
	}

	function confirm(): void {
		open = false;
		void Promise.resolve(onconfirm?.());
	}

	function handleCancel(event: Event): void {
		event.preventDefault();
		cancel();
	}
</script>

<dialog
	bind:this={dialog}
	class="m-auto w-[min(92vw,28rem)] rounded-xl border bg-card p-0 text-card-foreground shadow-xl backdrop:bg-black/50"
	aria-labelledby={titleId}
	aria-describedby={descriptionId}
	oncancel={handleCancel}
	onclose={() => {
		if (open) open = false;
	}}
>
	<div class="space-y-4 p-5">
		<div class="space-y-1">
			<h2 id={titleId} class="text-base font-semibold">{title}</h2>
			<p id={descriptionId} class="text-sm text-muted-foreground">{description}</p>
		</div>
		<div class="flex flex-wrap justify-end gap-2">
			<Button variant="outline" size="sm" onclick={cancel}>{cancelLabel}</Button>
			<Button variant={destructive ? 'destructive' : 'default'} size="sm" onclick={confirm}>
				{confirmLabel}
			</Button>
		</div>
	</div>
</dialog>

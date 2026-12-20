import { SvelteMap } from 'svelte/reactivity';
import {
	TOAST_MAX_VISIBLE,
	resolveToastDuration,
	type ToastKind,
	type ToastOptions
} from './toast';

export * from './toast';

export interface ToastItem {
	id: number;
	kind: ToastKind;
	title: string;
	message: string | null;
	durationMs: number | null;
}

let nextToastId = 1;

/** Global toast notifications mounted once by the root layout. */
export class ToastStore {
	toasts = $state<ToastItem[]>([]);
	#timers = new SvelteMap<number, ReturnType<typeof setTimeout>>();

	#push(kind: ToastKind, title: string, message?: string, options?: ToastOptions): number {
		const id = nextToastId;
		nextToastId += 1;
		const durationMs = resolveToastDuration(kind, options);
		const item: ToastItem = {
			id,
			kind,
			title,
			message: message?.trim() ? message : null,
			durationMs
		};
		this.toasts = [...this.toasts, item];
		while (this.toasts.length > TOAST_MAX_VISIBLE) {
			const oldest = this.toasts[0];
			this.dismiss(oldest.id);
		}
		if (durationMs !== null && durationMs > 0) {
			const timer = setTimeout(() => this.dismiss(id), durationMs);
			this.#timers.set(id, timer);
		}
		return id;
	}

	success(title: string, message?: string, options?: ToastOptions): number {
		return this.#push('success', title, message, options);
	}

	error(title: string, message?: string, options?: ToastOptions): number {
		return this.#push('error', title, message, options);
	}

	warning(title: string, message?: string, options?: ToastOptions): number {
		return this.#push('warning', title, message, options);
	}

	info(title: string, message?: string, options?: ToastOptions): number {
		return this.#push('info', title, message, options);
	}

	dismiss(id: number): void {
		const timer = this.#timers.get(id);
		if (timer !== undefined) {
			clearTimeout(timer);
			this.#timers.delete(id);
		}
		this.toasts = this.toasts.filter((item) => item.id !== id);
	}

	clear(): void {
		for (const timer of this.#timers.values()) {
			clearTimeout(timer);
		}
		this.#timers.clear();
		this.toasts = [];
	}
}

export const toast = new ToastStore();

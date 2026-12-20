export type ToastKind = 'success' | 'error' | 'warning' | 'info';

export interface ToastOptions {
	/** Override auto-dismiss duration; null keeps the notification visible until dismissed. */
	durationMs?: number | null;
}

export const TOAST_MAX_VISIBLE = 5;
export const TOAST_DEFAULT_DURATION_MS: Record<ToastKind, number> = {
	success: 5000,
	info: 5000,
	warning: 7000,
	error: 8000
};

export function resolveToastDuration(kind: ToastKind, options?: ToastOptions): number | null {
	if (options?.durationMs === undefined) {
		return TOAST_DEFAULT_DURATION_MS[kind];
	}
	return options.durationMs;
}

export function toastKindLabel(kind: ToastKind): string {
	switch (kind) {
		case 'success':
			return 'Success';
		case 'error':
			return 'Error';
		case 'warning':
			return 'Warning';
		case 'info':
			return 'Info';
	}
}

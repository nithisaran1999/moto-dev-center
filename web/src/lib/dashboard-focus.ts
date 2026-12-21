import {
	buildTaskQueryString,
	defaultTaskQuery,
	isFeatureStateError,
	taskFeatureErrorMessage,
	taskFeatureErrorTitle,
	type TaskApiError,
	type TaskListResponse,
	type TaskPriority,
	type TaskQueryParams,
	type TaskStatus,
	type TaskView
} from './tasks';
import type { AvailabilityKind } from './dashboard';

export const DAILY_FOCUS_PREVIEW_LIMIT = 5;
export const DUE_SOON_DAYS = 7;
export const DASHBOARD_TASKS_LIMIT = 200;
export const DASHBOARD_TASK_STATUSES = 'backlog,todo,in_progress,review';

export function dashboardTaskQuery(): TaskQueryParams {
	return {
		...defaultTaskQuery(),
		status: DASHBOARD_TASK_STATUSES,
		archived: 'exclude',
		sort: 'due_date',
		order: 'asc',
		limit: DASHBOARD_TASKS_LIMIT,
		offset: 0
	};
}

export function dashboardTaskQueryString(): string {
	return buildTaskQueryString(dashboardTaskQuery());
}

export type DailyFocusGroupKey = 'in_progress' | 'review' | 'overdue' | 'due_soon';

export interface DailyFocusSourceState {
	status: TaskListResponse | null;
	error: string | null;
	featureError?: TaskApiError | null;
	loading: boolean;
	lastUpdatedAt?: Date | null;
}

export interface DailyFocusTaskItem {
	id: string;
	title: string;
	status: TaskStatus;
	priority: TaskPriority;
	dueDate: string | null;
	projectPath: string | null;
	worktreePath: string | null;
	openspecChangeName: string | null;
	dueDeltaDays: number | null;
	dueLabel: string;
}

export interface DailyFocusGroup {
	key: DailyFocusGroupKey;
	label: string;
	items: DailyFocusTaskItem[];
	total: number;
	detail: string;
	href: string;
}

export interface DailyFocusView {
	availability: AvailabilityKind;
	loading: boolean;
	error: string | null;
	featureErrorCode: string | null;
	featureErrorTitle: string | null;
	featureErrorMessage: string | null;
	detail: string;
	partial: boolean;
	canRetry: boolean;
	totalActive: number | null;
	groups: DailyFocusGroup[];
	href: string;
	lastUpdatedAt: Date | null;
}

function localDateParts(now: Date): { year: number; month: number; day: number } {
	return {
		year: now.getFullYear(),
		month: now.getMonth() + 1,
		day: now.getDate()
	};
}

export function localTodayDayNumber(now: Date): number {
	const { year, month, day } = localDateParts(now);
	return Math.floor(Date.UTC(year, month - 1, day) / 86_400_000);
}

export function calendarDayNumber(dueDate: string | null): number | null {
	if (dueDate === null || !/^\d{4}-\d{2}-\d{2}$/.test(dueDate)) {
		return null;
	}
	const year = Number(dueDate.slice(0, 4));
	const month = Number(dueDate.slice(5, 7));
	const day = Number(dueDate.slice(8, 10));
	if (year === 0 || month < 1 || month > 12 || day < 1 || day > 31) {
		return null;
	}
	const timestamp = Date.UTC(year, month - 1, day);
	const check = new Date(timestamp);
	if (
		check.getUTCFullYear() !== year ||
		check.getUTCMonth() !== month - 1 ||
		check.getUTCDate() !== day
	) {
		return null;
	}
	return Math.floor(timestamp / 86_400_000);
}

export function taskDueDeltaDays(dueDate: string | null, now: Date): number | null {
	const dueDay = calendarDayNumber(dueDate);
	if (dueDay === null) {
		return null;
	}
	return dueDay - localTodayDayNumber(now);
}

export function formatDueLabel(dueDate: string | null, now: Date): string {
	const delta = taskDueDeltaDays(dueDate, now);
	if (dueDate === null || delta === null) {
		return 'No due date';
	}
	if (delta < 0) {
		const days = Math.abs(delta);
		return `Overdue by ${days} ${days === 1 ? 'day' : 'days'}`;
	}
	if (delta === 0) {
		return 'Due today';
	}
	if (delta === 1) {
		return 'Due tomorrow';
	}
	return `Due in ${delta} days`;
}

function priorityRank(priority: TaskPriority): number {
	switch (priority) {
		case 'urgent':
			return 0;
		case 'high':
			return 1;
		case 'medium':
			return 2;
		default:
			return 3;
	}
}

function sortFocusItems(items: DailyFocusTaskItem[]): DailyFocusTaskItem[] {
	return [...items].sort((left, right) => {
		const leftDue = left.dueDeltaDays;
		const rightDue = right.dueDeltaDays;
		if (leftDue === null && rightDue !== null) return 1;
		if (leftDue !== null && rightDue === null) return -1;
		if (leftDue !== null && rightDue !== null && leftDue !== rightDue) {
			return leftDue - rightDue;
		}
		const priority = priorityRank(left.priority) - priorityRank(right.priority);
		if (priority !== 0) return priority;
		return left.title.localeCompare(right.title);
	});
}

function toFocusItem(task: TaskView, now: Date): DailyFocusTaskItem {
	const dueDeltaDays = taskDueDeltaDays(task.due_date, now);
	return {
		id: task.id,
		title: task.title,
		status: task.status,
		priority: task.priority,
		dueDate: task.due_date,
		projectPath: task.project_path,
		worktreePath: task.worktree_path,
		openspecChangeName: task.openspec_change_name,
		dueDeltaDays,
		dueLabel: formatDueLabel(task.due_date, now)
	};
}

function emptyGroups(): DailyFocusGroup[] {
	const definitions: Array<{ key: DailyFocusGroupKey; label: string }> = [
		{ key: 'in_progress', label: 'In progress' },
		{ key: 'review', label: 'Awaiting review' },
		{ key: 'overdue', label: 'Overdue' },
		{ key: 'due_soon', label: 'Due soon' }
	];
	return definitions.map((definition) => ({
		...definition,
		items: [],
		total: 0,
		detail: 'No tasks',
		href: '/tasks'
	}));
}

function featureAvailability(code: string): AvailabilityKind {
	return code === 'tasks_disabled' ? 'disabled' : 'unavailable';
}

export function buildDailyFocus(
	input: DailyFocusSourceState | undefined,
	now: Date = new Date()
): DailyFocusView {
	const source = input ?? { status: null, error: null, loading: false };
	const featureError = source.featureError ?? null;
	const lastUpdatedAt = source.lastUpdatedAt ?? null;

	if (featureError !== null && isFeatureStateError(featureError.code)) {
		const message = taskFeatureErrorMessage(featureError.code, featureError.message);
		return {
			availability: featureAvailability(featureError.code),
			loading: source.loading,
			error: null,
			featureErrorCode: featureError.code,
			featureErrorTitle: taskFeatureErrorTitle(featureError.code),
			featureErrorMessage: message,
			detail: message,
			partial: false,
			canRetry: !source.loading && featureError.code === 'task_storage_unavailable',
			totalActive: null,
			groups: emptyGroups(),
			href: '/tasks',
			lastUpdatedAt
		};
	}

	const response = source.status;
	if (response === null) {
		return {
			availability: 'unavailable',
			loading: source.loading,
			error: source.error,
			featureErrorCode: null,
			featureErrorTitle: null,
			featureErrorMessage: null,
			detail: source.error ?? 'Tasks unavailable.',
			partial: false,
			canRetry: !source.loading,
			totalActive: null,
			groups: emptyGroups(),
			href: '/tasks',
			lastUpdatedAt
		};
	}

	const activeTasks = response.items.filter(
		(task) => task.archived_at_unix_ms === null && task.status !== 'done'
	);
	const focusItems = activeTasks.map((task) => toFocusItem(task, now));
	const partial = response.total > response.items.length;
	const inProgress = sortFocusItems(focusItems.filter((item) => item.status === 'in_progress'));
	const review = sortFocusItems(focusItems.filter((item) => item.status === 'review'));
	const overdue = sortFocusItems(
		focusItems.filter((item) => item.dueDeltaDays !== null && item.dueDeltaDays < 0)
	);
	const dueSoon = sortFocusItems(
		focusItems.filter(
			(item) =>
				item.dueDeltaDays !== null && item.dueDeltaDays >= 0 && item.dueDeltaDays <= DUE_SOON_DAYS
		)
	);

	const groups: DailyFocusGroup[] = [
		{
			key: 'in_progress',
			label: 'In progress',
			items: inProgress,
			total: inProgress.length,
			detail: inProgress.length === 0 ? 'No tasks' : `${inProgress.length} active`,
			href: '/tasks'
		},
		{
			key: 'review',
			label: 'Awaiting review',
			items: review,
			total: review.length,
			detail: review.length === 0 ? 'No tasks' : `${review.length} waiting`,
			href: '/tasks'
		},
		{
			key: 'overdue',
			label: 'Overdue',
			items: overdue,
			total: overdue.length,
			detail: overdue.length === 0 ? 'None' : `${overdue.length} overdue`,
			href: '/tasks'
		},
		{
			key: 'due_soon',
			label: 'Due soon',
			items: dueSoon,
			total: dueSoon.length,
			detail: dueSoon.length === 0 ? 'None' : `${dueSoon.length} due in ${DUE_SOON_DAYS} days`,
			href: '/tasks'
		}
	];

	const availability: AvailabilityKind = partial
		? 'partial'
		: response.total === 0
			? 'empty'
			: 'available';
	const detail = partial
		? `${response.total} active tasks (partial; showing ${response.items.length})`
		: `${response.total} active ${response.total === 1 ? 'task' : 'tasks'}`;

	return {
		availability,
		loading: source.loading,
		error: source.error,
		featureErrorCode: null,
		featureErrorTitle: null,
		featureErrorMessage: null,
		detail,
		partial,
		canRetry: !source.loading,
		totalActive: response.total,
		groups,
		href: '/tasks',
		lastUpdatedAt
	};
}

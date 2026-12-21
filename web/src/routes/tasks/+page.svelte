<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import Archive from '@lucide/svelte/icons/archive';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import LayoutGrid from '@lucide/svelte/icons/layout-grid';
	import List from '@lucide/svelte/icons/list';
	import ListTodo from '@lucide/svelte/icons/list-todo';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import Plus from '@lucide/svelte/icons/plus';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import Save from '@lucide/svelte/icons/save';
	import { Badge } from '#lib/components/ui/badge';
	import { Button } from '#lib/components/ui/button';
	import ConfirmDialog from '#lib/components/confirm-dialog.svelte';
	import {
		Card,
		CardContent,
		CardDescription,
		CardHeader,
		CardTitle
	} from '#lib/components/ui/card';
	import * as Sheet from '#lib/components/ui/sheet';
	import { agents } from '#lib/agents.svelte';
	import { openspec } from '#lib/openspec.svelte';
	import { projects } from '#lib/projects.svelte';
	import { AiUsageStore } from '#lib/ai-usage.svelte';
	import { parseTaskDeepLink } from '#lib/lifecycle';
	import { formatInteger, formatTokenCount } from '#lib/ai-usage';
	import {
		TASK_PRIORITIES,
		TASK_SORT_FIELDS,
		TASK_STATUSES,
		associationStateLabel,
		associationStateMessage,
		formatTaskTimestamp,
		taskContextWorkspacePath,
		taskFeatureErrorMessage,
		taskFeatureErrorTitle,
		taskPriorityLabel,
		taskStatusLabel,
		tasks,
		type TaskArchivedFilter,
		type TaskPriority,
		type TaskQueryParams,
		type TaskSortField,
		type TaskStatus,
		type TaskView
	} from '#lib/tasks.svelte';

	const taskAiUsage = new AiUsageStore();

	let view = $state<'board' | 'list'>('board');
	let filterQuery = $state<TaskQueryParams>({
		q: '',
		status: '',
		priority: '',
		project: '',
		worktree: '',
		archived: 'exclude',
		sort: 'updated_at',
		order: 'desc',
		limit: 50,
		offset: 0
	});
	let quickTitle = $state('');
	let quickStatus = $state<TaskStatus>('backlog');
	let quickPriority = $state<TaskPriority>('medium');
	let detailsOpen = $state(false);
	let selectedTask = $state<TaskView | null>(null);
	let editTitle = $state('');
	let editDescription = $state('');
	let editPriority = $state<TaskPriority>('medium');
	let editDueDate = $state('');
	let editProjectPath = $state('');
	let editWorktreePath = $state('');
	let editOpenSpecKey = $state('');
	let archiveConfirmOpen = $state(false);
	let discardConfirmOpen = $state(false);
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let deepLinkInvalid = $state(false);

	const projectSnapshot = $derived(projects.status?.snapshot ?? null);
	const projectList = $derived(projectSnapshot?.projects ?? []);
	const openSpecChanges = $derived(openspec.status?.snapshot?.changes ?? []);
	const agentSnapshot = $derived(agents.status?.snapshot ?? null);
	const initialLoading = $derived(
		tasks.loading && tasks.items.length === 0 && tasks.featureError === null && tasks.error === null
	);
	const hasActiveFilters = $derived(
		filterQuery.q.trim().length > 0 ||
			filterQuery.status !== '' ||
			filterQuery.priority !== '' ||
			filterQuery.project !== '' ||
			filterQuery.worktree !== '' ||
			filterQuery.archived !== 'exclude'
	);
	const pageStart = $derived(tasks.total === 0 ? 0 : tasks.offset + 1);
	const pageEnd = $derived(Math.min(tasks.offset + tasks.items.length, tasks.total));
	const totalPages = $derived(Math.max(1, Math.ceil(tasks.total / Math.max(1, tasks.limit))));
	const currentPage = $derived(Math.floor(tasks.offset / Math.max(1, tasks.limit)) + 1);
	const editWorktrees = $derived(
		projectList.find((project) => project.path === editProjectPath)?.worktrees ?? []
	);
	const editOpenSpecChanges = $derived.by(() => {
		if (editWorktreePath) {
			return openSpecChanges.filter(
				(change) => change.workspace.workspace_path === editWorktreePath
			);
		}
		if (editProjectPath) {
			return openSpecChanges.filter((change) => change.workspace.project_path === editProjectPath);
		}
		return openSpecChanges;
	});
	const selectedProject = $derived(
		selectedTask?.project_path
			? (projectList.find((project) => project.path === selectedTask?.project_path) ?? null)
			: null
	);
	const selectedWorktree = $derived(
		selectedTask?.worktree_path && selectedProject
			? (selectedProject.worktrees.find(
					(worktree) => worktree.path === selectedTask?.worktree_path
				) ?? null)
			: null
	);
	const linkedChange = $derived(
		selectedTask?.openspec_change_name && selectedTask?.openspec_workspace_path
			? (openSpecChanges.find(
					(change) =>
						change.name === selectedTask?.openspec_change_name &&
						change.workspace.workspace_path === selectedTask?.openspec_workspace_path
				) ?? null)
			: null
	);
	const relatedAgents = $derived.by(() => {
		const task = selectedTask;
		if (!agentSnapshot || !task) return [];
		const workspacePath = taskContextWorkspacePath(task);
		if (!workspacePath) return [];
		const projectPath = task.project_path;
		const hasWorktree = task.worktree_path !== null;
		return agentSnapshot.agents.filter(
			(agent) =>
				agent.workspace.workspace_path === workspacePath ||
				(!hasWorktree &&
					agent.workspace.project_path === projectPath &&
					agent.workspace.worktree_path === null)
		);
	});
	const projectAiUsage = $derived(taskAiUsage.status?.project_usage ?? null);
	const aiMetadata = $derived(taskAiUsage.status?.metadata ?? null);
	const unknownDeepLinkTarget = $derived(
		projectSnapshot !== null &&
			((filterQuery.project !== '' &&
				!projectList.some((project) => project.path === filterQuery.project)) ||
				(filterQuery.worktree !== '' &&
					!projectList.some((project) =>
						project.worktrees.some((worktree) => worktree.path === filterQuery.worktree)
					)))
	);

	onMount(() => {
		const deepLink = parseTaskDeepLink(page.url.search);
		filterQuery = {
			...filterQuery,
			project: deepLink.project,
			worktree: deepLink.worktree
		};
		deepLinkInvalid = deepLink.invalid;
		projects.start();
		agents.start();
		openspec.start();
		void tasks.refresh(filterQuery);
		return () => {
			projects.stop();
			agents.stop();
			openspec.stop();
			if (searchTimer !== undefined) clearTimeout(searchTimer);
		};
	});

	function openspecKey(workspacePath: string, name: string): string {
		return JSON.stringify([workspacePath, name]);
	}

	function parseOpenSpecKey(key: string): { name: string; workspace_path: string } | null {
		if (!key) return null;
		try {
			const parsed = JSON.parse(key) as unknown;
			if (
				Array.isArray(parsed) &&
				parsed.length === 2 &&
				typeof parsed[0] === 'string' &&
				typeof parsed[1] === 'string'
			) {
				return { workspace_path: parsed[0], name: parsed[1] };
			}
		} catch {
			return null;
		}
		return null;
	}

	function applyQuery(patch: Partial<TaskQueryParams>): void {
		filterQuery = { ...filterQuery, ...patch, offset: patch.offset ?? 0 };
		void tasks.refresh(filterQuery);
	}

	function updateSearch(value: string): void {
		filterQuery = { ...filterQuery, q: value, offset: 0 };
		if (searchTimer !== undefined) clearTimeout(searchTimer);
		searchTimer = setTimeout(() => void tasks.refresh({ ...filterQuery, offset: 0 }), 250);
	}

	function clearFilters(): void {
		deepLinkInvalid = false;
		filterQuery = {
			q: '',
			status: '',
			priority: '',
			project: '',
			worktree: '',
			archived: 'exclude',
			sort: 'updated_at',
			order: 'desc',
			limit: 50,
			offset: 0
		};
		void tasks.refresh(filterQuery);
	}

	function selectTask(task: TaskView | null): void {
		selectedTask = task;
		if (!task) return;
		editTitle = task.title;
		editDescription = task.description;
		editPriority = task.priority;
		editDueDate = task.due_date ?? '';
		editProjectPath = task.project_path ?? '';
		editWorktreePath = task.worktree_path ?? '';
		editOpenSpecKey =
			task.openspec_change_name && task.openspec_workspace_path
				? openspecKey(task.openspec_workspace_path, task.openspec_change_name)
				: '';
		syncAiContext(task);
	}

	function openTask(task: TaskView): void {
		selectTask(task);
		detailsOpen = true;
	}

	function syncAiContext(task: TaskView): void {
		taskAiUsage.query = {
			period: 'daily',
			from: '',
			to: '',
			provider: '',
			model: '',
			project: task.project_path ?? '',
			worktree: task.worktree_path ?? '',
			session: ''
		};
		if (task.project_path) {
			void taskAiUsage.refresh();
		}
	}

	async function submitQuickCreate(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		const title = quickTitle.trim();
		if (!title) return;
		const created = await tasks.createTask({
			title,
			status: quickStatus,
			priority: quickPriority
		});
		if (created) {
			quickTitle = '';
		}
	}

	async function saveEdits(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (!selectedTask || selectedTask.archived_at_unix_ms !== null) return;
		const openspecChange = parseOpenSpecKey(editOpenSpecKey);
		const updated = await tasks.editTask(selectedTask.id, {
			title: editTitle,
			description: editDescription,
			priority: editPriority,
			due_date: editDueDate || null,
			project_path: editProjectPath || null,
			worktree_path: editWorktreePath || null,
			openspec_change: openspecChange,
			expected_revision: selectedTask.revision
		});
		if (updated) {
			selectTask(updated);
		}
	}

	async function changeStatus(task: TaskView, target: TaskStatus): Promise<void> {
		if (task.archived_at_unix_ms !== null || target === task.status) return;
		const updated = await tasks.transitionTask(task.id, target, task.revision);
		if (updated) {
			if (selectedTask?.id === updated.id) selectTask(updated);
		}
	}

	function requestArchive(): void {
		if (selectedTask && selectedTask.archived_at_unix_ms === null) {
			archiveConfirmOpen = true;
		}
	}

	async function archiveSelected(): Promise<void> {
		if (!selectedTask) return;
		const updated = await tasks.archiveTask(selectedTask.id, selectedTask.revision);
		if (updated) selectTask(updated);
	}

	async function restoreSelected(): Promise<void> {
		if (!selectedTask) return;
		const updated = await tasks.restoreTask(selectedTask.id, selectedTask.revision);
		if (updated) selectTask(updated);
	}

	function changeEditProject(path: string): void {
		editProjectPath = path;
		const project = projectList.find((entry) => entry.path === path);
		if (!project || !project.worktrees.some((worktree) => worktree.path === editWorktreePath)) {
			editWorktreePath = '';
		}
		const currentChange = parseOpenSpecKey(editOpenSpecKey);
		if (
			currentChange &&
			((editWorktreePath && currentChange.workspace_path !== editWorktreePath) ||
				(!editWorktreePath &&
					path &&
					!openSpecChanges.some(
						(change) =>
							change.name === currentChange.name &&
							change.workspace.workspace_path === currentChange.workspace_path &&
							change.workspace.project_path === path
					)))
		) {
			editOpenSpecKey = '';
		}
	}

	function changeEditWorktree(path: string): void {
		editWorktreePath = path;
		const currentChange = parseOpenSpecKey(editOpenSpecKey);
		if (currentChange && path && currentChange.workspace_path !== path) {
			editOpenSpecKey = '';
		}
	}

	function statusColumnTasks(status: TaskStatus): TaskView[] {
		return tasks.items.filter((task) => task.status === status);
	}

	function adoptLatestRevision(): void {
		const current = tasks.conflict?.current;
		if (!current) return;
		// Update the server baseline without overwriting unsaved form drafts.
		selectedTask = current;
		syncAiContext(current);
		tasks.clearConflict();
		tasks.clearMutationError();
	}

	function requestDiscardConflict(): void {
		if (tasks.conflict?.current) {
			discardConfirmOpen = true;
		}
	}

	function discardConflictAndReload(): void {
		const current = tasks.conflict?.current;
		if (current) {
			selectTask(current);
			detailsOpen = true;
		}
		tasks.clearConflict();
		tasks.clearMutationError();
	}
</script>

<div class="space-y-6">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight">Tasks</h1>
			<p class="mt-1 text-sm text-muted-foreground">
				Manually managed development tasks, kept separate from OpenSpec tasks and AI usage storage.
				Single-operator deployment with no implicit user identity or multi-user authorization.
			</p>
		</div>
		<div class="flex flex-wrap items-center gap-2">
			<Badge variant="outline">Single-operator tasks</Badge>
			{#if tasks.featureError}
				<Badge variant="destructive">{taskFeatureErrorTitle(tasks.featureError.code)}</Badge>
			{:else}
				<Badge variant="secondary">Tasks enabled</Badge>
			{/if}
			<Button
				variant="outline"
				size="sm"
				disabled={tasks.loading || tasks.featureError !== null}
				onclick={() => tasks.refresh(filterQuery)}
			>
				<RefreshCw class={tasks.loading ? 'size-3.5 animate-spin' : 'size-3.5'} />
				Refresh
			</Button>
		</div>
	</div>

	{#if deepLinkInvalid || unknownDeepLinkTarget}
		<Card class="border-amber-500/40">
			<CardContent class="py-3 text-sm">
				{#if deepLinkInvalid}
					Invalid or unsupported task deep-link parameters were ignored safely.
				{:else}
					The requested project/worktree is not present in the current published snapshot. The exact
					filter may return an empty result; no matching path is guessed or fabricated.
				{/if}
				<Button variant="outline" size="sm" class="ml-2" onclick={clearFilters}>
					Clear filters
				</Button>
			</CardContent>
		</Card>
	{/if}

	{#if tasks.featureError}
		<Card class="border-destructive/40">
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<CircleX class="size-4 text-destructive" />
					{taskFeatureErrorTitle(tasks.featureError.code)}
				</CardTitle>
				<CardDescription>
					{taskFeatureErrorMessage(tasks.featureError.code, tasks.featureError.message)}
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3 text-sm text-muted-foreground">
				<p>
					Production task access is disabled by default and requires explicit operator opt-in with a
					dedicated owner-only state directory and a single trusted canonical origin.
					Origin/Content-Type checks provide CSRF protection, not authentication.
				</p>
				<Button variant="outline" size="sm" onclick={() => tasks.refresh(filterQuery)}>
					<RefreshCw class="size-3.5" />
					Retry
				</Button>
			</CardContent>
		</Card>
	{:else}
		{#if tasks.error}
			<Card class="border-destructive/40">
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<CircleX class="size-4 text-destructive" />
						Task request failed
					</CardTitle>
					<CardDescription>{tasks.error}</CardDescription>
				</CardHeader>
				<CardContent>
					<Button variant="outline" size="sm" onclick={() => tasks.refresh(filterQuery)}>
						<RefreshCw class="size-3.5" /> Retry
					</Button>
				</CardContent>
			</Card>
		{/if}

		{#if tasks.conflict}
			<Card class="border-amber-500/50">
				<CardHeader>
					<CardTitle class="text-base">Task changed elsewhere</CardTitle>
					<CardDescription>{tasks.conflict.message}</CardDescription>
				</CardHeader>
				<CardContent class="space-y-3 text-sm">
					{#if tasks.conflict.current}
						<p>
							Current state: <span class="font-medium">{tasks.conflict.current.title}</span> ·
							{taskStatusLabel(tasks.conflict.current.status)} · revision
							{tasks.conflict.current.revision}
						</p>
					{/if}
					<p class="text-muted-foreground">
						Your change was not applied. Review the current state before retrying; conflicts are
						never overwritten or silently retried. Unsaved edit drafts in task details are preserved
						until you choose to reuse the latest revision or explicitly discard them.
					</p>
					<div class="flex flex-wrap gap-2">
						<Button variant="outline" size="sm" onclick={adoptLatestRevision}>
							<RefreshCw class="size-3.5" /> Keep edits / use latest revision
						</Button>
						<Button variant="ghost" size="sm" onclick={requestDiscardConflict}>
							Discard edits / reload
						</Button>
					</div>
				</CardContent>
			</Card>
		{/if}

		{#if tasks.mutationError}
			<Card class="border-destructive/40">
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<CircleX class="size-4 text-destructive" />
						Task change failed
					</CardTitle>
					<CardDescription>{tasks.mutationError.message}</CardDescription>
				</CardHeader>
				<CardContent class="flex flex-wrap items-center gap-2">
					{#if tasks.mutationError.field}
						<Badge variant="outline">Field: {tasks.mutationError.field}</Badge>
					{/if}
					<Button variant="ghost" size="sm" onclick={() => tasks.clearMutationError()}>
						Dismiss
					</Button>
				</CardContent>
			</Card>
		{/if}

		<Card>
			<CardHeader>
				<CardTitle class="text-base">Filters</CardTitle>
				<CardDescription>
					Search, filter, and sort through the task API. Archived tasks are excluded by default.
				</CardDescription>
			</CardHeader>
			<CardContent class="space-y-3">
				<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Search
						<input
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							type="search"
							placeholder="Search title or description"
							value={filterQuery.q}
							oninput={(event) => updateSearch(event.currentTarget.value)}
							aria-label="Search tasks"
						/>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Status
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.status}
							onchange={(event) => applyQuery({ status: event.currentTarget.value })}
							aria-label="Filter by status"
						>
							<option value="">All statuses</option>
							{#each TASK_STATUSES as status (status)}
								<option value={status}>{taskStatusLabel(status)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Priority
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.priority}
							onchange={(event) => applyQuery({ priority: event.currentTarget.value })}
							aria-label="Filter by priority"
						>
							<option value="">All priorities</option>
							{#each TASK_PRIORITIES as priority (priority)}
								<option value={priority}>{taskPriorityLabel(priority)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Archived
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.archived}
							onchange={(event) =>
								applyQuery({ archived: event.currentTarget.value as TaskArchivedFilter })}
							aria-label="Filter archived tasks"
						>
							<option value="exclude">Exclude archived</option>
							<option value="include">Include archived</option>
							<option value="only">Archived only</option>
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Project
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.project}
							onchange={(event) => applyQuery({ project: event.currentTarget.value })}
							aria-label="Filter by project"
						>
							<option value="">All projects</option>
							{#each projectList as project (project.path)}
								<option value={project.path}>{project.name}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Worktree
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.worktree}
							onchange={(event) => applyQuery({ worktree: event.currentTarget.value })}
							aria-label="Filter by worktree"
						>
							<option value="">All worktrees</option>
							{#each projectList as project (project.path)}
								{#each project.worktrees as worktree (worktree.path)}
									<option value={worktree.path}>{worktree.path}</option>
								{/each}
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Sort
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.sort}
							onchange={(event) => applyQuery({ sort: event.currentTarget.value as TaskSortField })}
							aria-label="Sort tasks by"
						>
							{#each TASK_SORT_FIELDS as sortField (sortField)}
								<option value={sortField}>{sortField.replace('_', ' ')}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Order
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={filterQuery.order}
							onchange={(event) =>
								applyQuery({ order: event.currentTarget.value as 'asc' | 'desc' })}
							aria-label="Sort order"
						>
							<option value="desc">Descending</option>
							<option value="asc">Ascending</option>
						</select>
					</label>
				</div>
				<div class="flex flex-wrap items-center gap-2">
					<Button variant="outline" size="sm" onclick={clearFilters} disabled={!hasActiveFilters}>
						Clear filters
					</Button>
					<Button
						variant={view === 'board' ? 'default' : 'outline'}
						size="sm"
						aria-pressed={view === 'board'}
						onclick={() => (view = 'board')}
					>
						<LayoutGrid class="size-3.5" /> Kanban
					</Button>
					<Button
						variant={view === 'list' ? 'default' : 'outline'}
						size="sm"
						aria-pressed={view === 'list'}
						onclick={() => (view = 'list')}
					>
						<List class="size-3.5" /> List
					</Button>
					<span class="text-xs text-muted-foreground">{tasks.total} total</span>
				</div>
			</CardContent>
		</Card>

		<Card>
			<CardHeader>
				<CardTitle class="flex items-center gap-2 text-base">
					<Plus class="size-4" /> Quick create task
				</CardTitle>
				<CardDescription>
					Create a manually managed task in the selected initial status.
				</CardDescription>
			</CardHeader>
			<CardContent>
				<form class="grid gap-3 sm:grid-cols-[1fr_auto_auto_auto]" onsubmit={submitQuickCreate}>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Title
						<input
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							placeholder="New task title"
							value={quickTitle}
							oninput={(event) => (quickTitle = event.currentTarget.value)}
							required
							maxlength="200"
							aria-label="Quick create task title"
						/>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Status
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={quickStatus}
							onchange={(event) => (quickStatus = event.currentTarget.value as TaskStatus)}
							aria-label="Quick create initial status"
						>
							{#each TASK_STATUSES as status (status)}
								<option value={status}>{taskStatusLabel(status)}</option>
							{/each}
						</select>
					</label>
					<label class="space-y-1 text-xs font-medium text-muted-foreground">
						Priority
						<select
							class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
							value={quickPriority}
							onchange={(event) => (quickPriority = event.currentTarget.value as TaskPriority)}
							aria-label="Quick create priority"
						>
							{#each TASK_PRIORITIES as priority (priority)}
								<option value={priority}>{taskPriorityLabel(priority)}</option>
							{/each}
						</select>
					</label>
					<div class="flex items-end">
						<Button type="submit" disabled={tasks.mutating || quickTitle.trim().length === 0}>
							<Plus class="size-3.5" /> Create
						</Button>
					</div>
				</form>
			</CardContent>
		</Card>

		{#if initialLoading}
			<Card>
				<CardContent class="flex items-center gap-3 py-8 text-sm text-muted-foreground">
					<LoaderCircle class="size-4 animate-spin" />
					Loading tasks…
				</CardContent>
			</Card>
		{:else if tasks.items.length === 0}
			<Card>
				<CardHeader>
					<CardTitle class="flex items-center gap-2 text-base">
						<ListTodo class="size-4" />
						{hasActiveFilters ? 'No tasks match filters' : 'No tasks yet'}
					</CardTitle>
					<CardDescription>
						{#if hasActiveFilters}
							This is a successful empty result for the selected search and filters. Clear filters
							to see other tasks.
						{:else}
							No manual tasks have been created. Use Quick create task above to add one.
						{/if}
					</CardDescription>
				</CardHeader>
			</Card>
		{:else if view === 'board'}
			{#if tasks.total > tasks.items.length}
				<Card class="border-amber-500/40">
					<CardContent class="py-3 text-sm">
						Showing {tasks.items.length} of {tasks.total} matching tasks. Use List view for full pagination.
					</CardContent>
				</Card>
			{/if}
			<div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
				{#each TASK_STATUSES as status (status)}
					{@const columnTasks = statusColumnTasks(status)}
					<section
						class="rounded-lg border bg-muted/20 p-3"
						aria-label={`${taskStatusLabel(status)} column`}
					>
						<h2 class="mb-2 flex items-center justify-between text-sm font-semibold">
							{taskStatusLabel(status)}
							<Badge variant="outline">{columnTasks.length}</Badge>
						</h2>
						<div class="space-y-2">
							{#each columnTasks as task (task.id)}
								<article class="rounded-md border bg-background p-3 text-sm">
									<div class="flex flex-wrap items-start justify-between gap-2">
										<button
											type="button"
											class="text-left font-medium hover:underline"
											onclick={() => openTask(task)}
										>
											{task.title}
										</button>
										{#if task.archived_at_unix_ms !== null}
											<Badge variant="outline">
												<Archive class="size-3" /> Archived
											</Badge>
										{/if}
									</div>
									<div class="mt-2 flex flex-wrap items-center gap-1">
										<Badge variant={task.priority === 'urgent' ? 'destructive' : 'secondary'}>
											Priority: {taskPriorityLabel(task.priority)}
										</Badge>
										<Badge variant="outline">{taskStatusLabel(task.status)}</Badge>
										{#if task.due_date}
											<Badge variant="outline">Due {task.due_date}</Badge>
										{/if}
									</div>
									<p class="mt-2 font-mono text-xs break-all text-muted-foreground">
										{task.worktree_path ?? task.project_path ?? 'Unassociated'}
									</p>
									{#if task.openspec_change_name}
										<p class="mt-1 text-xs text-muted-foreground">
											OpenSpec: {task.openspec_change_name}
										</p>
									{/if}
									<div class="mt-2 flex flex-wrap items-center gap-2">
										<Button variant="outline" size="xs" onclick={() => openTask(task)}>
											Open details
										</Button>
										<label class="sr-only" for={`status-${task.id}`}>Status for {task.title}</label>
										<select
											id={`status-${task.id}`}
											class="h-6 rounded-md border bg-background px-1 text-xs text-foreground"
											value={task.status}
											disabled={task.archived_at_unix_ms !== null || tasks.mutating}
											aria-label={`Status for ${task.title}`}
											onchange={(event) => {
												const value = event.currentTarget.value as TaskStatus;
												void changeStatus(task, value);
											}}
										>
											{#each TASK_STATUSES as statusOption (statusOption)}
												<option value={statusOption}>{taskStatusLabel(statusOption)}</option>
											{/each}
										</select>
									</div>
								</article>
							{/each}
							{#if columnTasks.length === 0}
								<p class="text-xs text-muted-foreground">No tasks in this status.</p>
							{/if}
						</div>
					</section>
				{/each}
			</div>
		{:else}
			<div class="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
				<span>Showing {pageStart}–{pageEnd} of {tasks.total}</span>
				<div class="flex items-center gap-2">
					<Button
						variant="outline"
						size="sm"
						disabled={tasks.offset === 0 || tasks.loading}
						onclick={() => applyQuery({ offset: Math.max(0, tasks.offset - tasks.limit) })}
					>
						Previous
					</Button>
					<span>Page {currentPage} of {totalPages}</span>
					<Button
						variant="outline"
						size="sm"
						disabled={tasks.offset + tasks.limit >= tasks.total || tasks.loading}
						onclick={() => applyQuery({ offset: tasks.offset + tasks.limit })}
					>
						Next
					</Button>
				</div>
			</div>
			<div class="grid gap-3">
				{#each tasks.items as task (task.id)}
					<Card>
						<CardContent class="space-y-3 p-4 text-sm">
							<div class="flex flex-wrap items-start justify-between gap-2">
								<div class="min-w-0">
									<button
										type="button"
										class="text-left text-base font-medium hover:underline"
										onclick={() => openTask(task)}
									>
										{task.title}
									</button>
									{#if task.description}
										<p class="mt-1 line-clamp-2 text-xs text-muted-foreground">
											{task.description}
										</p>
									{/if}
								</div>
								<div class="flex flex-wrap items-center gap-1">
									<Badge variant="secondary">Priority: {taskPriorityLabel(task.priority)}</Badge>
									<Badge variant="outline">{taskStatusLabel(task.status)}</Badge>
									{#if task.archived_at_unix_ms !== null}
										<Badge variant="outline">Archived</Badge>
									{/if}
								</div>
							</div>
							<div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
								<span class="font-mono break-all">
									{task.worktree_path ?? task.project_path ?? 'Unassociated'}
								</span>
								{#if task.due_date}
									<span>Due {task.due_date}</span>
								{/if}
								<span>Updated {formatTaskTimestamp(task.updated_at_unix_ms)}</span>
								<span>Revision {task.revision}</span>
							</div>
							<div class="flex flex-wrap items-center gap-2">
								<Button variant="outline" size="xs" onclick={() => openTask(task)}>
									Open details
								</Button>
								<label class="sr-only" for={`list-status-${task.id}`}>
									Status for {task.title}
								</label>
								<select
									id={`list-status-${task.id}`}
									class="h-7 rounded-md border bg-background px-1 text-xs text-foreground"
									value={task.status}
									disabled={task.archived_at_unix_ms !== null || tasks.mutating}
									aria-label={`Status for ${task.title}`}
									onchange={(event) => {
										const value = event.currentTarget.value as TaskStatus;
										void changeStatus(task, value);
									}}
								>
									{#each TASK_STATUSES as statusOption (statusOption)}
										<option value={statusOption}>{taskStatusLabel(statusOption)}</option>
									{/each}
								</select>
							</div>
						</CardContent>
					</Card>
				{/each}
			</div>
		{/if}
	{/if}
</div>

<Sheet.Root bind:open={detailsOpen}>
	<Sheet.Content side="right" class="w-full overflow-y-auto sm:max-w-2xl">
		<Sheet.Header>
			<Sheet.Title>{selectedTask ? selectedTask.title : 'Task details'}</Sheet.Title>
			<Sheet.Description>
				Task data is stored separately from OpenSpec tasks and AI usage. All actions use optimistic
				revisions and the configured canonical origin.
			</Sheet.Description>
		</Sheet.Header>
		{#if selectedTask}
			<div class="space-y-5 px-4 pb-6 text-sm">
				<div class="flex flex-wrap items-center gap-2">
					<Badge variant="outline">{taskStatusLabel(selectedTask.status)}</Badge>
					<Badge variant="secondary">Priority: {taskPriorityLabel(selectedTask.priority)}</Badge>
					<Badge variant="outline">Revision {selectedTask.revision}</Badge>
					{#if selectedTask.archived_at_unix_ms !== null}
						<Badge variant="destructive">
							<Archive class="size-3" /> Archived {formatTaskTimestamp(
								selectedTask.archived_at_unix_ms
							)}
						</Badge>
					{/if}
				</div>

				<div class="flex flex-wrap items-center gap-2">
					<label class="text-xs font-medium text-muted-foreground" for="detail-status">
						Task status
					</label>
					<select
						id="detail-status"
						class="h-9 rounded-md border bg-background px-2 text-sm text-foreground"
						value={selectedTask.status}
						disabled={selectedTask.archived_at_unix_ms !== null || tasks.mutating}
						aria-label="Change task status"
						onchange={(event) => {
							const value = event.currentTarget.value as TaskStatus;
							if (selectedTask) void changeStatus(selectedTask, value);
						}}
					>
						{#each TASK_STATUSES as statusOption (statusOption)}
							<option value={statusOption}>{taskStatusLabel(statusOption)}</option>
						{/each}
					</select>
					{#if selectedTask.archived_at_unix_ms === null}
						<Button variant="outline" size="sm" onclick={requestArchive} disabled={tasks.mutating}>
							<Archive class="size-3.5" /> Archive task
						</Button>
					{:else}
						<Button variant="outline" size="sm" onclick={restoreSelected} disabled={tasks.mutating}>
							<RotateCcw class="size-3.5" /> Restore task
						</Button>
					{/if}
				</div>

				{#if selectedTask.archived_at_unix_ms === null}
					<form class="space-y-3" onsubmit={saveEdits}>
						{#if tasks.conflict}
							<div
								class="space-y-1 rounded-md border border-amber-500/50 bg-amber-500/5 p-3 text-xs"
								role="alert"
							>
								<p class="font-medium text-amber-800 dark:text-amber-300">
									Conflict: unsaved edits preserved
								</p>
								<p class="text-muted-foreground">
									Your draft fields remain in this form. Use the latest revision to retry, or
									discard your edits and reload the current server task state.
								</p>
							</div>
						{/if}
						{#if tasks.mutationError}
							<p
								class="rounded-md border border-destructive/40 p-2 text-xs text-destructive"
								role="alert"
							>
								{tasks.mutationError.message}
							</p>
						{/if}
						<label class="block space-y-1 text-xs font-medium text-muted-foreground">
							Title
							<input
								class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
								value={editTitle}
								oninput={(event) => (editTitle = event.currentTarget.value)}
								required
								maxlength="200"
								aria-label="Task title"
							/>
						</label>
						<label class="block space-y-1 text-xs font-medium text-muted-foreground">
							Description
							<textarea
								class="min-h-24 w-full rounded-md border bg-background px-2 py-1.5 text-sm text-foreground"
								value={editDescription}
								oninput={(event) => (editDescription = event.currentTarget.value)}
								aria-label="Task description"></textarea>
						</label>
						<div class="grid gap-3 sm:grid-cols-2">
							<label class="space-y-1 text-xs font-medium text-muted-foreground">
								Priority
								<select
									class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
									value={editPriority}
									onchange={(event) => (editPriority = event.currentTarget.value as TaskPriority)}
									aria-label="Task priority"
								>
									{#each TASK_PRIORITIES as priority (priority)}
										<option value={priority}>{taskPriorityLabel(priority)}</option>
									{/each}
								</select>
							</label>
							<label class="space-y-1 text-xs font-medium text-muted-foreground">
								Due date
								<input
									class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
									type="date"
									value={editDueDate}
									oninput={(event) => (editDueDate = event.currentTarget.value)}
									aria-label="Task due date"
								/>
							</label>
						</div>
						<div class="grid gap-3 sm:grid-cols-2">
							<label class="space-y-1 text-xs font-medium text-muted-foreground">
								Project association
								<select
									class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
									value={editProjectPath}
									onchange={(event) => changeEditProject(event.currentTarget.value)}
									aria-label="Task project association"
								>
									<option value="">No project association</option>
									{#each projectList as project (project.path)}
										<option value={project.path}>{project.name}</option>
									{/each}
								</select>
							</label>
							<label class="space-y-1 text-xs font-medium text-muted-foreground">
								Worktree association
								<select
									class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
									value={editWorktreePath}
									disabled={!editProjectPath}
									onchange={(event) => changeEditWorktree(event.currentTarget.value)}
									aria-label="Task worktree association"
								>
									<option value="">Project main worktree</option>
									{#each editWorktrees as worktree (worktree.path)}
										<option value={worktree.path}>{worktree.path}</option>
									{/each}
								</select>
							</label>
						</div>
						<label class="block space-y-1 text-xs font-medium text-muted-foreground">
							OpenSpec change link (read-only reference; never edits OpenSpec files)
							<select
								class="h-9 w-full rounded-md border bg-background px-2 text-sm text-foreground"
								value={editOpenSpecKey}
								onchange={(event) => (editOpenSpecKey = event.currentTarget.value)}
								aria-label="Linked OpenSpec change"
							>
								<option value="">No OpenSpec link</option>
								{#each editOpenSpecChanges as change (openspecKey(change.workspace.workspace_path, change.name))}
									<option value={openspecKey(change.workspace.workspace_path, change.name)}>
										{change.name} — {change.workspace.workspace_path}
									</option>
								{/each}
							</select>
						</label>
						<Button type="submit" disabled={tasks.mutating}>
							<Save class="size-3.5" /> Save changes
						</Button>
					</form>
				{:else}
					<Card>
						<CardContent class="py-3 text-sm text-muted-foreground">
							Archived tasks are read-only. Restore the task to edit fields or change status; its
							prior status ({taskStatusLabel(selectedTask.status)}) is preserved.
						</CardContent>
					</Card>
				{/if}

				<section class="space-y-3 rounded-lg border p-3" aria-label="Read-only development context">
					<h3 class="text-sm font-semibold">Development context (read-only)</h3>
					<p class="text-xs text-muted-foreground">
						Context comes from existing projects, agents, OpenSpec, and AI usage APIs and preserves
						their freshness, connectivity, disabled, and provenance states. No repository, agent,
						OpenSpec, or execution action is offered.
					</p>

					<div class="space-y-2 rounded-md border bg-muted/20 p-3 text-xs">
						<p class="font-medium">Project and worktree association</p>
						{#if selectedTask.project_path}
							<p class="font-mono break-all">Project: {selectedTask.project_path}</p>
							{#if selectedTask.associations.project}
								<Badge variant="outline">
									Project: {associationStateLabel(selectedTask.associations.project.state)}
								</Badge>
								<p class="text-muted-foreground">
									{associationStateMessage(selectedTask.associations.project.state)}
									Snapshot: {selectedTask.associations.project.snapshot_freshness ?? 'unavailable'}
								</p>
							{/if}
							{#if selectedProject}
								<p class="text-muted-foreground">
									{selectedProject.name} · branch
									{selectedProject.detached_head || !selectedProject.branch
										? 'Detached HEAD'
										: selectedProject.branch} · working tree
									{selectedProject.working_tree.clean ? 'clean' : 'dirty'}
								</p>
							{/if}
						{:else}
							<p class="text-muted-foreground">No project association.</p>
						{/if}
						{#if selectedTask.worktree_path}
							<p class="font-mono break-all">Worktree: {selectedTask.worktree_path}</p>
							{#if selectedTask.associations.worktree}
								<Badge variant="outline">
									Worktree: {associationStateLabel(selectedTask.associations.worktree.state)}
								</Badge>
								<p class="text-muted-foreground">
									{associationStateMessage(selectedTask.associations.worktree.state)}
								</p>
							{/if}
							{#if selectedWorktree}
								<p class="text-muted-foreground">
									branch {selectedWorktree.detached_head || !selectedWorktree.branch
										? 'Detached HEAD'
										: selectedWorktree.branch}
								</p>
							{/if}
						{/if}
						<p class="text-muted-foreground">
							Projects snapshot: {projects.status?.freshness ?? 'unavailable'}
							{#if projects.status?.snapshot?.environment}
								· {projects.status.snapshot.environment === 'container'
									? 'Container data'
									: 'Host data'}
							{/if}
							{#if projects.status?.collector.connected === false}
								· Collector disconnected
							{/if}
							{#if projects.status?.snapshot?.truncated}
								· Truncated
							{/if}
						</p>
					</div>

					<div class="space-y-2 rounded-md border bg-muted/20 p-3 text-xs">
						<p class="font-medium">Linked OpenSpec change (read-only)</p>
						{#if selectedTask.openspec_change_name}
							<p>
								{selectedTask.openspec_change_name} · {selectedTask.openspec_workspace_path}
							</p>
							{#if selectedTask.associations.openspec_change}
								<Badge variant="outline">
									OpenSpec: {associationStateLabel(selectedTask.associations.openspec_change.state)}
								</Badge>
								<p class="text-muted-foreground">
									{associationStateMessage(selectedTask.associations.openspec_change.state)}
								</p>
							{/if}
							{#if linkedChange}
								<p class="text-muted-foreground">
									{linkedChange.state} · {linkedChange.completed_tasks} / {linkedChange.total_tasks} tasks
									({linkedChange.progress_percent}%)
								</p>
								<div
									class="h-1.5 w-full overflow-hidden rounded-full bg-muted"
									role="progressbar"
									aria-label={`OpenSpec progress for ${linkedChange.name}`}
									aria-valuemin="0"
									aria-valuemax="100"
									aria-valuenow={linkedChange.progress_percent}
								>
									<div
										class="h-full bg-primary"
										style={`width: ${Math.min(100, Math.max(0, linkedChange.progress_percent))}%`}
									></div>
								</div>
								<p class="text-muted-foreground">
									OpenSpec is independent: completing or archiving this task never changes OpenSpec
									files or checkbox tasks.
								</p>
							{/if}
							<p class="text-muted-foreground">
								OpenSpec snapshot: {openspec.status?.freshness ?? 'unavailable'}
								{#if openspec.status?.snapshot?.environment}
									· {openspec.status.snapshot.environment === 'container'
										? 'Container data'
										: 'Host data'}
								{/if}
								{#if openspec.status?.collector.connected === false}
									· Collector disconnected
								{/if}
								{#if openspec.status?.snapshot?.truncated}
									· Truncated
								{/if}
							</p>
						{:else}
							<p class="text-muted-foreground">No linked OpenSpec change.</p>
						{/if}
					</div>

					<div class="space-y-2 rounded-md border bg-muted/20 p-3 text-xs">
						<p class="font-medium">Related agent status (read-only contextual)</p>
						<p class="text-muted-foreground">
							Agents snapshot: {agents.status?.freshness ?? 'unavailable'}
							{#if agentSnapshot}
								· {agentSnapshot.environment === 'container' ? 'Container data' : 'Host data'}
							{/if}
							{#if agents.status?.collector.connected === false}
								· Collector disconnected
							{/if}
							{#if agents.status?.snapshot?.truncated}
								· Truncated
							{/if}
						</p>
						{#if agents.status === null}
							<p class="text-muted-foreground">Agent context unavailable.</p>
						{:else if agents.status.snapshot === null}
							<p class="text-muted-foreground">Agent monitoring is disabled or unavailable.</p>
						{:else if relatedAgents.length === 0}
							<p class="text-muted-foreground">No related agents reported for this association.</p>
						{:else}
							<ul class="space-y-1">
								{#each relatedAgents as agent (agent.session_id)}
									<li>
										{agent.agent_type} · {agent.session_id} · state {agent.state} · heartbeat {formatTaskTimestamp(
											agent.heartbeat_unix_ms
										)}
									</li>
								{/each}
							</ul>
						{/if}
						<p class="text-muted-foreground">
							No agent assignment, message, execution, termination, or control action is available.
						</p>
					</div>

					<div class="space-y-2 rounded-md border bg-muted/20 p-3 text-xs">
						<p class="font-medium">Project/worktree AI usage context (not task-attributed)</p>
						<p class="text-muted-foreground">
							Locally observed project/worktree-level usage from participating opted-in projects is
							shown as context only. It is not divided, allocated, or claimed as task-level token
							usage.
						</p>
						{#if !selectedTask.project_path}
							<p class="text-muted-foreground">
								No project/worktree association; contextual AI usage is unavailable for this task.
							</p>
						{:else if taskAiUsage.loading && taskAiUsage.status === null}
							<p class="flex items-center gap-2 text-muted-foreground">
								<LoaderCircle class="size-3 animate-spin" /> Loading AI usage context…
							</p>
						{:else if taskAiUsage.error}
							<p class="text-muted-foreground">
								AI usage context unavailable: {taskAiUsage.error}
							</p>
						{:else if taskAiUsage.status && projectAiUsage}
							<p class="text-muted-foreground">
								Availability: {projectAiUsage.availability} · freshness:
								{taskAiUsage.status.freshness} · metadata source: {aiMetadata?.source ?? 'disabled'}
							</p>
							{#if projectAiUsage.availability === 'disabled' || projectAiUsage.availability === 'unavailable'}
								<p class="text-muted-foreground">
									Local AI usage monitoring is not currently available for participating projects;
									this is not zero usage.
								</p>
							{:else if projectAiUsage.summary}
								<p class="text-muted-foreground">
									Local project usage summary: {formatTokenCount(
										projectAiUsage.summary.total_tokens
									)}
									tokens · {formatInteger(projectAiUsage.summary.request_count)} model requests (request-level,
									not task-level)
								</p>
								<p class="text-muted-foreground">Coverage: {projectAiUsage.coverage}</p>
							{:else}
								<p class="text-muted-foreground">
									Project usage section is available with no summary for the selected scope.
								</p>
							{/if}
						{:else}
							<p class="text-muted-foreground">AI usage context unavailable.</p>
						{/if}
					</div>
				</section>
			</div>
		{/if}
	</Sheet.Content>
</Sheet.Root>

<ConfirmDialog
	bind:open={archiveConfirmOpen}
	title="Archive this task?"
	description="Archived tasks are hidden from active views and become read-only until restored. Task data is preserved and can be restored later."
	confirmLabel="Archive task"
	destructive
	onconfirm={archiveSelected}
/>

<ConfirmDialog
	bind:open={discardConfirmOpen}
	title="Discard unsaved edits?"
	description="Reload the latest server task state and replace your current draft fields. This cannot be undone."
	confirmLabel="Discard edits and reload"
	destructive
	onconfirm={discardConflictAndReload}
/>

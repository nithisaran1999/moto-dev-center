import type { Component } from 'svelte';
import BarChart3 from '@lucide/svelte/icons/bar-chart-3';
import Bot from '@lucide/svelte/icons/bot';
import Container from '@lucide/svelte/icons/container';
import FileText from '@lucide/svelte/icons/file-text';
import FolderKanban from '@lucide/svelte/icons/folder-kanban';
import GitBranch from '@lucide/svelte/icons/git-branch';
import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
import ListTodo from '@lucide/svelte/icons/list-todo';
import Server from '@lucide/svelte/icons/server';
import Settings from '@lucide/svelte/icons/settings';
import ShieldCheck from '@lucide/svelte/icons/shield-check';

export interface NavItem {
	label: string;
	href: string;
	icon: Component;
}

export const navItems: NavItem[] = [
	{ label: 'Overview', href: '/', icon: LayoutDashboard },
	{ label: 'Projects', href: '/projects', icon: FolderKanban },
	{ label: 'Tasks', href: '/tasks', icon: ListTodo },
	{ label: 'Jobs', href: '/jobs', icon: ShieldCheck },
	{ label: 'Agents', href: '/agents', icon: Bot },
	{ label: 'Worktrees', href: '/worktrees', icon: GitBranch },
	{ label: 'OpenSpec', href: '/openspec', icon: FileText },
	{ label: 'Containers', href: '/containers', icon: Container },
	{ label: 'Server', href: '/server', icon: Server },
	{ label: 'AI Usage', href: '/ai-usage', icon: BarChart3 },
	{ label: 'Settings', href: '/settings', icon: Settings }
];

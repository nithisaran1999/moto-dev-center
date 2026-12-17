<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Worktrees"
	description="Git worktrees and Workmux sessions will appear here."
	metrics={[
		{ label: 'Worktrees', value: '7', hint: 'Placeholder count' },
		{ label: 'Dirty worktrees', value: '2', hint: 'Placeholder count' },
		{ label: 'Merged branches', value: '5', hint: 'Placeholder count' }
	]}
	items={[
		'Demo: feat/bootstrap-dev-center',
		'Demo: fix/dashboard-theme',
		'Demo: chore/update-docs'
	]}
/>

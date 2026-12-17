<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Tasks"
	description="Task queues and execution state will appear here."
	metrics={[
		{ label: 'Queued', value: '6', hint: 'Placeholder count' },
		{ label: 'In progress', value: '2', hint: 'Placeholder count' },
		{ label: 'Completed today', value: '14', hint: 'Placeholder count' }
	]}
	items={[
		'Demo: scaffold project workspace',
		'Demo: review OpenSpec change',
		'Demo: run backend tests'
	]}
/>

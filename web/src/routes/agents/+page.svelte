<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Agents"
	description="Pi agent sessions and health will appear here."
	metrics={[
		{ label: 'Active agents', value: '3', hint: 'Placeholder count' },
		{ label: 'Idle agents', value: '2', hint: 'Placeholder count' },
		{ label: 'Failed sessions', value: '0', hint: 'Placeholder count' }
	]}
	items={['Demo: pi-agent-planning', 'Demo: pi-agent-review', 'Demo: pi-agent-tests']}
/>

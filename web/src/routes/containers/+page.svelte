<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Containers"
	description="Docker container visibility will appear here once collector integration exists."
	metrics={[
		{ label: 'Running', value: '5', hint: 'Placeholder count' },
		{ label: 'Stopped', value: '2', hint: 'Placeholder count' },
		{ label: 'Unhealthy', value: '0', hint: 'Placeholder count' }
	]}
	items={['Demo: moto-dev-center-api', 'Demo: moto-dev-center-web', 'Demo: demo-database']}
/>

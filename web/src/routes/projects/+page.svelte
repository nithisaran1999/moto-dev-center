<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Projects"
	description="Project registry and repository metadata will appear here."
	metrics={[
		{ label: 'Registered projects', value: '4', hint: 'Placeholder count' },
		{ label: 'Active branches', value: '9', hint: 'Placeholder count' },
		{ label: 'Recent changes', value: '3', hint: 'Placeholder count' }
	]}
	items={['demo-api', 'demo-web', 'demo-infra', 'demo-docs']}
/>

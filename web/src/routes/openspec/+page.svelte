<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="OpenSpec"
	description="OpenSpec changes and specifications will appear here."
	metrics={[
		{ label: 'Active changes', value: '1', hint: 'Placeholder count' },
		{ label: 'Specifications', value: '4', hint: 'Placeholder count' },
		{ label: 'Archived changes', value: '0', hint: 'Placeholder count' }
	]}
	items={[
		'Demo: bootstrap-dev-center — planning',
		'Demo: backend-api — draft',
		'Demo: dashboard — draft'
	]}
/>

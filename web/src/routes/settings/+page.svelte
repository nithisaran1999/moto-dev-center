<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Settings"
	description="Project and runtime configuration will appear here in later changes."
	metrics={[
		{ label: 'API host', value: '127.0.0.1', hint: 'Example configuration' },
		{ label: 'API port', value: '3000', hint: 'Example configuration' },
		{ label: 'Database', value: 'SQLite (future)', hint: 'Not configured yet' }
	]}
	items={['Demo: default theme preference', 'Demo: workspace paths', 'Demo: notification channels']}
/>

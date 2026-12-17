<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="Server"
	description="Host resources and service health will appear here once collectors are implemented."
	metrics={[
		{ label: 'CPU load', value: '0.42', hint: 'Placeholder metric' },
		{ label: 'Memory used', value: '38%', hint: 'Placeholder metric' },
		{ label: 'Disk used', value: '61%', hint: 'Placeholder metric' }
	]}
	items={['Demo: systemd services', 'Demo: listening ports', 'Demo: recent logs']}
/>

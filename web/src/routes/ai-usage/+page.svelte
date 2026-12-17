<script lang="ts">
	import SectionPlaceholder from '#lib/components/section-placeholder.svelte';
</script>

<SectionPlaceholder
	title="AI Usage"
	description="Token usage and agent cost tracking will appear here."
	metrics={[
		{ label: 'Tokens today', value: '184k', hint: 'Placeholder metric' },
		{ label: 'Sessions today', value: '9', hint: 'Placeholder metric' },
		{ label: 'Estimated cost', value: '$1.24', hint: 'Placeholder metric' }
	]}
	items={['Demo: planning session', 'Demo: implementation session', 'Demo: review session']}
/>

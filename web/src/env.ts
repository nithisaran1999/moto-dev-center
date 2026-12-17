import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	PUBLIC_API_BASE_URL: {
		public: true,
		description: 'Optional API base URL. Empty uses same-origin requests.',
		schema: (value) => value ?? ''
	}
});

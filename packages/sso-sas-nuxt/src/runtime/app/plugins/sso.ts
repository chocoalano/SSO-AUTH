import { defineNuxtPlugin } from '#imports';

import { useSso } from '../composables/useSso';

// Public pages also know who is signed in. A page that needs certainty uses the `sso` middleware.
export default defineNuxtPlugin(async () => {
    const { loaded, refresh } = useSso();
    if (!loaded.value) {
        await refresh().catch(() => {});
    }
});

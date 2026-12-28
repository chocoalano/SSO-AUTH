import { abortNavigation, defineNuxtRouteMiddleware, navigateTo, useNuxtApp } from '#imports';

import { signInPath, useSso } from '../composables/useSso';

/** `definePageMeta({ middleware: 'sso' })`: guests are sent to sign in. */
export default defineNuxtRouteMiddleware(async (to) => {
    const nuxtApp = useNuxtApp();
    const { refresh, loggedIn } = useSso();
    try {
        await refresh();
    } catch (error) {
        return abortNavigation(error as Error);
    }
    if (!loggedIn.value) {
        // Returned, so the navigation stops here and a guest never sees the page.
        return nuxtApp.runWithContext(() => navigateTo(signInPath(to.fullPath), { external: true }));
    }
});

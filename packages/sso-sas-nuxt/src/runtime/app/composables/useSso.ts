import { computed, type ComputedRef } from 'vue';
import { createError, navigateTo, useRequestFetch, useRouter, useRuntimeConfig, useState } from '#imports';

import type { SessionResponse, Tenant } from '../../core/types';

// Written out: the package's built types cannot infer them from Nuxt's virtual imports.
export interface UseSso {
    loggedIn: ComputedRef<boolean>;
    user: ComputedRef<SessionResponse['user']>;
    tenants: ComputedRef<Tenant[]>;
    /** Whether the server has been asked yet. */
    loaded: ComputedRef<boolean>;
    /** Why the last sign-in was refused. */
    error: ComputedRef<string | null>;
    /** Goes to the platform, and comes back to `returnTo` or the current page. */
    login(returnTo?: string): Promise<void>;
    logout(): Promise<void>;
    /** Asks the server again. Throws when it cannot tell, which is not the same as signed out. */
    refresh(): Promise<void>;
}

/** Where signing in starts; the person comes back to `returnTo`. */
export function signInPath(returnTo: string): string {
    const base = useRuntimeConfig().app.baseURL.replace(/\/$/, '');

    return `${base}/auth/sso-sas/redirect?returnTo=${encodeURIComponent(returnTo)}`;
}

/** Who is signed in, for pages. It is for what to show: `requireSso` on the server is what protects. */
export function useSso(): UseSso {
    const state = useState<SessionResponse & { loaded: boolean }>('sso-sas', () => ({
        loggedIn: false,
        user: null,
        tenants: [],
        loaded: false,
    }));
    const router = useRouter();
    // Forwards the browser's cookie while rendering on the server.
    const request = useRequestFetch();
    const base = useRuntimeConfig().app.baseURL.replace(/\/$/, '');

    /** Asks the server again. Throws when it cannot tell, which is not the same as signed out. */
    async function refresh(): Promise<void> {
        try {
            const response = await request<SessionResponse>('/auth/sso-sas/session');
            state.value = { ...response, loaded: true };
        } catch (error) {
            const status = (error as { statusCode?: number }).statusCode ?? 500;
            throw createError({ statusCode: status, message: 'Who is signed in could not be checked.', fatal: true });
        }
    }

    /** Goes to the platform, and comes back to `returnTo` or the current page. */
    async function login(returnTo?: string): Promise<void> {
        const { path, query } = router.currentRoute.value;
        const { sso_error: _, ...kept } = query;
        const back = returnTo ?? router.resolve({ path, query: kept }).fullPath;

        await navigateTo(signInPath(back), { external: true });
    }

    /** A real form, so the browser follows the redirect to the platform. */
    async function logout(): Promise<void> {
        if (import.meta.server) {
            return;
        }
        const form = document.createElement('form');
        form.method = 'post';
        form.action = `${base}/auth/sso-sas/logout`;
        document.body.append(form);
        form.submit();
    }

    return {
        loggedIn: computed(() => state.value.loggedIn),
        user: computed(() => state.value.user),
        tenants: computed(() => state.value.tenants),
        loaded: computed(() => state.value.loaded),
        error: computed(() => {
            const reason = router.currentRoute.value.query.sso_error;

            // Anyone can put text in a link: only what looks like a reason code is passed on.
            return typeof reason === 'string' && /^[a-z_]{1,64}$/.test(reason) ? reason : null;
        }),
        login,
        logout,
        refresh,
    };
}

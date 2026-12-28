import { fileURLToPath } from 'node:url';

import { fetch, setup } from '@nuxt/test-utils/e2e';
import { afterAll, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';
import { browser } from './browser';

// Served over https under a sub-path, as behind a proxy: the server itself is reached directly.
const APP = 'https://app.example.test/portal';
const platform = await FakePlatform.start();
platform.person('sub-sari', 'Sari Wijaya', 'sari@example.test').grant('sub-sari', [
    { id: 'toko-sari', slug: 'toko-sari', name: 'Toko Sari', role: 'owner', appRole: 'user', permissions: ['demo.access'] },
]);

async function signIn(returnTo?: string, jar = browser()) {
    const query = returnTo ? `?returnTo=${encodeURIComponent(returnTo)}` : '';
    const start = await jar.send(`/portal/auth/sso-sas/redirect${query}`);
    const authorize = new URL(start.headers.get('location')!);
    const back = new URLSearchParams({
        code: platform.authorize('sub-sari'),
        state: authorize.searchParams.get('state')!,
        iss: platform.url,
    });
    const callback = await jar.send(`/portal/auth/sso-sas/callback?${back}`);

    return { jar, authorize, callback };
}

describe('under a sub-path, over https', async () => {
    await setup({
        rootDir: fileURLToPath(new URL('../../playground', import.meta.url)),
        nuxtConfig: { app: { baseURL: '/portal/' } },
        server: true,
        browser: false,
        port: 3792,
        env: platform.env(APP),
    });

    afterAll(() => platform.stop());

    it('keeps the sub-path on the way there and back', async () => {
        const { jar, authorize, callback } = await signIn('/protected');

        expect(authorize.searchParams.get('redirect_uri')).toBe(`${APP}/auth/sso-sas/callback`);
        expect(callback.headers.get('location')).toBe(`${APP}/protected`);
        expect((await jar.send('/portal/api/me')).status).toBe(200);
    });

    it('sends a guest from a protected page to sign in under the sub-path', async () => {
        const response = await fetch('/portal/protected', { redirect: 'manual' });

        expect(response.status).toBe(302);
        expect(response.headers.get('location')).toBe('/portal/auth/sso-sas/redirect?returnTo=%2Fprotected');
    });

    it('does not follow a return path out of the application', async () => {
        const { callback } = await signIn('/../other-app');

        expect(callback.headers.get('location')).toBe(`${APP}/`);
    });

    it('uses cookies a neighbouring subdomain cannot plant', async () => {
        const { jar } = await signIn();

        const session = jar.set.find((header) => header.startsWith('__Host-sso_sas_client-u='))!;
        const pending = jar.set.find((header) => header.startsWith('__Host-sso_sas_client-u_login_'))!;
        for (const header of [session, pending]) {
            expect(header).toContain('Secure');
            expect(header).toMatch(/Path=\/(;|$)/);
            expect(header).not.toContain('Domain=');
        }
    });

    it('does not pile up cookies for sign-ins that are never finished', async () => {
        const jar = browser();
        for (let i = 0; i < 25; i++) await jar.send('/portal/auth/sso-sas/redirect');

        const pending = [...jar.cookies.keys()].filter((name) => name.includes('_login_'));
        expect(pending.length).toBeGreaterThan(0);
        expect(pending.length).toBeLessThanOrEqual(10);
    });

    it('comes back under the sub-path after signing out', async () => {
        const { jar } = await signIn();

        const response = await jar.send('/portal/auth/sso-sas/logout', {
            method: 'POST',
            headers: { origin: 'https://app.example.test' },
        });

        const to = new URL(response.headers.get('location')!);
        expect(to.searchParams.get('post_logout_redirect_uri')).toBe(`${APP}/`);
        expect((await jar.send('/portal/api/me')).status).toBe(401);
    });
});

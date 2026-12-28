import { fileURLToPath } from 'node:url';

import { fetch, setup } from '@nuxt/test-utils/e2e';
import { afterAll, beforeEach, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';
import { browser } from './browser';

const PORT = 3791;
const APP = `http://localhost:${PORT}`;
const platform = await FakePlatform.start();
platform.person('sub-sari', 'Sari Wijaya', 'sari@example.test').grant('sub-sari', [
    { id: 'toko-sari', slug: 'toko-sari', name: 'Toko Sari', role: 'owner', appRole: 'user', permissions: ['demo.access'] },
]);

async function signIn(sub = 'sub-sari') {
    const jar = browser();
    const start = await jar.send('/auth/sso-sas/redirect');
    const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
    const query = new URLSearchParams({ code: platform.authorize(sub), state, iss: platform.url });
    const callback = await jar.send(`/auth/sso-sas/callback?${query}`);

    return { jar, callback };
}

const own = { origin: APP };

describe('the Nuxt server', async () => {
    await setup({
        rootDir: fileURLToPath(new URL('../../playground', import.meta.url)),
        server: true,
        browser: false,
        port: PORT,
        env: platform.env(APP),
    });

    afterAll(() => platform.stop());

    it('walks a person through sign-in and serves their data', async () => {
        const { jar, callback } = await signIn();

        expect(callback.status).toBe(302);
        expect(callback.headers.get('location')).toBe(`${APP}/`);
        const me = await jar.send('/api/me');
        expect(me.status).toBe(200);
        expect(await me.json()).toEqual({ sub: 'sub-sari', userId: 'u-sub-sari', tenants: ['toko-sari'], member: true });
    });

    it('lets two windows that start sign-in at the same moment both finish', async () => {
        const jar = browser();
        const starts = await Promise.all([1, 2].map(() => jar.send('/auth/sso-sas/redirect')));

        for (const start of starts) {
            const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
            const query = new URLSearchParams({ code: platform.authorize('sub-sari'), state, iss: platform.url });
            const callback = await jar.send(`/auth/sso-sas/callback?${query}`);

            expect(callback.headers.get('location')).toBe(`${APP}/`);
        }
        expect((await jar.send('/api/me')).status).toBe(200);
        // Nothing of the sign-in is left behind.
        expect([...jar.cookies.keys()].filter((name) => name.includes('_login'))).toEqual([]);
    });

    it('leaves the cookie alone when a request still carries the session a new sign-in replaced', async () => {
        const { jar } = await signIn();
        const replaced = jar.cookies.get('sso_sas_client-u')!;
        const start = await jar.send('/auth/sso-sas/redirect');
        const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
        const query = new URLSearchParams({ code: platform.authorize('sub-sari'), state, iss: platform.url });
        await jar.send(`/auth/sso-sas/callback?${query}`);

        // A request that left before the new cookie arrived, answered after it.
        const late = await fetch('/api/me', { headers: { cookie: `sso_sas_client-u=${replaced}` } });

        expect(late.status).toBe(401);
        expect(late.headers.getSetCookie()).toEqual([]);
    });

    it('answers 401 to a guest', async () => {
        expect((await browser().send('/api/me')).status).toBe(401);
    });

    it('keeps the cookie away from scripts and other sites', async () => {
        const { jar } = await signIn();
        const session = jar.set.find((header) => header.startsWith('sso_sas_client-u='))!;

        expect(session).toContain('HttpOnly');
        expect(session).toContain('SameSite=Lax');
        expect(session).toContain('Path=/');
        expect(session).not.toContain('Max-Age');
        expect(session).not.toContain('Secure');
    });

    it('sends the browser only who is signed in', async () => {
        const { jar } = await signIn();

        const response = await jar.send('/auth/sso-sas/session');
        const text = await response.text();

        expect(response.headers.get('cache-control')).toBe('no-store');
        expect(JSON.parse(text)).toEqual({
            loggedIn: true,
            user: { sub: 'sub-sari', userId: 'u-sub-sari', name: 'Sari Wijaya', email: 'sari@example.test' },
            tenants: [expect.objectContaining({ id: 'toko-sari', appRole: 'user' })],
        });
        expect(text).not.toMatch(/access-|refresh-|secret-under-test/);
        expect(await (await browser().send('/auth/sso-sas/session')).json()).toEqual({
            loggedIn: false,
            user: null,
            tenants: [],
        });
    });

    it('refuses a cross-origin POST and accepts its own', async () => {
        const { jar } = await signIn();
        const post = (headers: Record<string, string>) => jar.send('/api/items', { method: 'POST', headers });

        expect((await post({ origin: 'https://evil.test' })).status).toBe(403);
        expect((await post({})).status).toBe(403);
        expect((await post(own)).status).toBe(200);
        expect((await post({ 'sec-fetch-site': 'same-origin' })).status).toBe(200);
    });

    it('lets a handler opt in to other origins', async () => {
        const { jar } = await signIn();

        const response = await jar.send('/api/open', { method: 'POST', headers: { origin: 'https://evil.test' } });

        expect(response.status).toBe(200);
        expect(await response.json()).toEqual({ sub: 'sub-sari' });
    });

    it('logs out with a POST from its own origin only', async () => {
        const { jar } = await signIn();

        const foreign = await jar.send('/auth/sso-sas/logout', { method: 'POST', headers: { origin: 'https://evil.test' } });
        expect(foreign.status).toBe(403);
        expect((await jar.send('/api/me')).status).toBe(200);
        expect((await jar.send('/auth/sso-sas/logout')).status).not.toBe(302);

        const out = await jar.send('/auth/sso-sas/logout', { method: 'POST', headers: own });
        expect(out.status).toBe(302);
        const to = new URL(out.headers.get('location')!);
        expect(to.origin).toBe(platform.url);
        expect(to.pathname).toBe('/oauth/logout');
    });

    it('does not open anything with the old cookie after logout', async () => {
        const { jar } = await signIn();
        const old = [...jar.cookies].map(([name, value]) => `${name}=${value}`).join('; ');

        await jar.send('/auth/sso-sas/logout', { method: 'POST', headers: own });

        expect((await browser().send('/api/me', { headers: { cookie: old } })).status).toBe(401);
    });

    it('ends the session on a back-channel logout', async () => {
        // Someone else: a sign-in in the same second as their logout counts as before it.
        platform.person('sub-budi', 'Budi Santoso', 'budi@example.test');
        const { jar } = await signIn('sub-budi');

        const notice = await browser().send('/api/sso-sas/backchannel-logout', {
            method: 'POST',
            headers: { 'content-type': 'application/x-www-form-urlencoded' },
            body: new URLSearchParams({ logout_token: await platform.logoutToken('sub-budi') }).toString(),
        });

        expect(notice.status).toBe(200);
        expect((await jar.send('/api/me')).status).toBe(401);
    });

    it('accepts events as application/secevent+jwt and refuses forged ones', async () => {
        const post = (body: string) =>
            browser().send('/api/sso-sas/events', {
                method: 'POST',
                headers: { 'content-type': 'application/secevent+jwt' },
                body,
            });

        expect((await post(await platform.eventToken('sub-sari', 'ping'))).status).toBe(202);
        const refused = await post('garbage');
        expect(refused.status).toBe(400);
        expect((await refused.json()).err).toBe('invalid_request');
    });

    it('keeps the token route behind the check', async () => {
        const { jar } = await signIn();

        expect((await (await jar.send('/api/token')).json()).token).toMatch(/^access-/);
        expect((await (await browser().send('/api/token')).json()).token).toBeNull();
    });

    it('sends people home, and back to the page they came from', async () => {
        expect((await browser().send('/auth/sso-sas/home')).headers.get('location')).toBe(`${APP}/`);

        const jar = browser();
        const start = await jar.send('/auth/sso-sas/redirect?returnTo=%2Freports%3Fpage%3D2');
        const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
        const query = new URLSearchParams({ code: platform.authorize('sub-sari'), state, iss: platform.url });

        expect((await jar.send(`/auth/sso-sas/callback?${query}`)).headers.get('location')).toBe(`${APP}/reports?page=2`);
    });
});

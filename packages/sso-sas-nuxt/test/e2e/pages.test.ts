import { fileURLToPath } from 'node:url';

import { createPage, setup } from '@nuxt/test-utils/e2e';
import { afterAll, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';

const PORT = 3791;
const APP = `http://localhost:${PORT}`;
const platform = await FakePlatform.start();
platform.person('sub-sari', 'Sari Wijaya', 'sari@example.test').grant('sub-sari', [
    { id: 'toko-sari', slug: 'toko-sari', name: 'Toko Sari', role: 'owner', appRole: 'user', permissions: [] },
]);
platform
    .person('sub-budi', 'Budi Santoso', 'budi@example.test')
    .person('sub-citra', 'Citra Lestari', 'citra@example.test')
    .person('sub-dewi', 'Dewi Anggraini', 'dewi@example.test');

/** A browser of its own, signed in as `sub`, on the public page. */
async function signedIn(sub = 'sub-sari') {
    platform.approve(sub);
    const page = await createPage();
    await page.goto(`${APP}/`, { waitUntil: 'networkidle' });
    await page.click('#login');
    await page.waitForSelector('#name');
    await page.waitForLoadState('networkidle');

    return page;
}

describe('the Nuxt pages', async () => {
    await setup({
        rootDir: fileURLToPath(new URL('../../playground', import.meta.url)),
        server: true,
        browser: true,
        port: PORT,
        env: { ...platform.env(APP), SSO_SAS_CHECK_SECONDS: '1' },
    });

    afterAll(() => platform.stop());

    it('sends a guest from a protected page to the platform and back to it', async () => {
        platform.approve('sub-sari');
        const page = await createPage();

        await page.goto(`${APP}/protected`, { waitUntil: 'networkidle' });

        expect(page.url()).toBe(`${APP}/protected`);
        expect(await page.textContent('#protected-name')).toBe('Sari Wijaya');
        expect(await page.textContent('ul')).toContain('Toko Sari');
    });

    it('signs in from a public page and shows who it is', async () => {
        const page = await signedIn();

        expect(page.url()).toBe(`${APP}/`);
        expect(await page.textContent('#name')).toBe('Sari Wijaya');
    });

    it('renders the signed-in name on the server', async () => {
        const page = await signedIn();
        const cookies = (await page.context().cookies()).map((c) => `${c.name}=${c.value}`).join('; ');

        const html = await (await fetch(`${APP}/protected`, { headers: { cookie: cookies } })).text();

        expect(html).toContain('Sari Wijaya');
        expect(html).not.toMatch(/access-\d|refresh-\d|secret-under-test/);
    });

    it('goes to the platform on client navigation once the session has ended', async () => {
        const page = await signedIn('sub-budi');
        const before = platform.authorizeCalls;
        platform.approve(null);

        await fetch(`${APP}/api/sso-sas/backchannel-logout`, {
            method: 'POST',
            body: new URLSearchParams({ logout_token: await platform.logoutToken('sub-budi') }),
        });
        await page.click('#to-protected');
        await page.waitForURL(`${APP}/?sso_error=access_denied`);

        expect(platform.authorizeCalls).toBe(before + 1);
        expect(await page.textContent('#error')).toBe('access_denied');
        await page.waitForSelector('#login');
    });

    it('never shows the protected page while a guest is on the way to the platform', async () => {
        const page = await signedIn('sub-dewi');
        await fetch(`${APP}/api/sso-sas/backchannel-logout`, {
            method: 'POST',
            body: new URLSearchParams({ logout_token: await platform.logoutToken('sub-dewi') }),
        });
        // Never answered, so what the page does while the browser is leaving stays on screen.
        await page.route('**/auth/sso-sas/redirect**', () => {});
        const leaving = page.waitForRequest('**/auth/sso-sas/redirect**');
        // The page cannot be queried while it is leaving, so it reports for itself.
        const reported: string[] = [];
        page.on('console', (message) => reported.push(message.text()));
        await page.evaluate(() => {
            new MutationObserver(() => {
                if (document.querySelector('#protected-name')) console.log('protected page shown');
            }).observe(document.body, { childList: true, subtree: true });
        });

        await page.click('#to-protected');
        const request = await leaving;
        await page.waitForTimeout(500);

        expect(new URL(request.url()).searchParams.get('returnTo')).toBe('/protected');
        expect(reported).not.toContain('protected page shown');
        expect(new URL(page.url()).pathname).toBe('/');
        await page.close();
    });

    it('signs out through the platform', async () => {
        const page = await signedIn();

        await page.click('#logout');
        await page.waitForSelector('#login');

        expect(page.url()).toBe(`${APP}/`);
        expect((await page.context().cookies()).some((c) => c.name === 'sso_sas_client-u')).toBe(false);
    });

    it('shows the reason when the platform refuses', async () => {
        platform.approve(null);
        const page = await createPage();

        await page.goto(`${APP}/protected`, { waitUntil: 'networkidle' });

        expect(page.url()).toBe(`${APP}/?sso_error=access_denied`);
        expect(await page.textContent('#error')).toBe('access_denied');
    });

    it('shows only a reason code from the address, not whatever text a link carries', async () => {
        const page = await createPage();

        await page.goto(`${APP}/?sso_error=Akun%20Anda%20diretas`, { waitUntil: 'networkidle' });
        expect(await page.$('#error')).toBeNull();

        await page.goto(`${APP}/?sso_error=access_denied`, { waitUntil: 'networkidle' });
        expect(await page.textContent('#error')).toBe('access_denied');
        await page.close();
    });

    it('shows an error, not a sign-in, when the platform is down', async () => {
        const page = await signedIn('sub-citra');
        const before = platform.authorizeCalls;
        await page.waitForTimeout(1100);
        platform.goDown();

        const response = await page.goto(`${APP}/protected`);

        expect(response!.status()).toBe(503);
        expect(page.url()).toBe(`${APP}/protected`);
        expect(platform.authorizeCalls).toBe(before);
    });
});

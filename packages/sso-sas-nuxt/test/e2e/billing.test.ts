import { fileURLToPath } from 'node:url';

import { setup } from '@nuxt/test-utils/e2e';
import { afterAll, beforeEach, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';
import { browser } from './browser';

const PORT = 3794;
const APP = `http://localhost:${PORT}`;
const platform = await FakePlatform.start();
const tenant = (permissions: string[]) => [
    { id: 'toko-sari', slug: 'toko-sari', name: 'Toko Sari', role: 'owner', appRole: 'admin', permissions },
];
platform
    .person('sub-sari', 'Sari Wijaya', 'sari@example.test')
    .grant('sub-sari', tenant(['demo.access', 'demo.billing']))
    .person('sub-budi', 'Budi Santoso', 'budi@example.test')
    .grant('sub-budi', tenant(['demo.access']));

async function signIn(sub = 'sub-sari') {
    const jar = browser();
    const start = await jar.send('/auth/sso-sas/redirect');
    const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
    const query = new URLSearchParams({ code: platform.authorize(sub), state, iss: platform.url });
    await jar.send(`/auth/sso-sas/callback?${query}`);

    return jar;
}

const post = (jar: ReturnType<typeof browser>, path: string, body: object = {}, origin = APP) =>
    jar.send(path, {
        method: 'POST',
        headers: { origin, 'content-type': 'application/json' },
        body: JSON.stringify(body),
    });
const askedAbout = (id: string) => platform.billingRequests.filter((request) => request.path.includes(`/${id}/`));

describe('billing in a Nuxt server', async () => {
    await setup({
        rootDir: fileURLToPath(new URL('../../playground', import.meta.url)),
        server: true,
        browser: false,
        port: PORT,
        env: platform.env(APP),
    });

    beforeEach(() => {
        platform.subscribe('toko-sari', { status: 'grace' }).subscribe('toko-lain');
        platform.billingRequests.length = 0;
    });
    afterAll(() => platform.stop());

    it('lets an owner raise, pay and see an invoice paid', async () => {
        const jar = await signIn();
        const raised = await post(jar, '/api/billing/toko-sari/invoices', { months: 1 });
        const { number, status } = await raised.json();
        expect(status).toBe('pending');

        const paying = await post(jar, `/api/billing/toko-sari/invoices/${number}/pay`);
        const { url } = await paying.json();
        const back = await globalThis.fetch(url, { redirect: 'manual' });
        expect(back.headers.get('location')).toBe(`${APP}/tagihan`);

        const checked = await post(jar, `/api/billing/toko-sari/invoices/${number}/check`);
        expect((await checked.json()).status).toBe('paid');
        const page = await (await jar.send('/api/billing/toko-sari')).json();
        expect(page.subscription.status).toBe('active');
        expect(page.invoices).toEqual([expect.objectContaining({ number, status: 'paid' })]);
    });

    it('hides an organisation the person does not belong to', async () => {
        const jar = await signIn();

        const response = await jar.send('/api/billing/toko-lain');
        const raising = await post(jar, '/api/billing/toko-lain/invoices', { months: 1 });

        expect(response.status).toBe(404);
        expect(raising.status).toBe(404);
        expect(askedAbout('toko-lain')).toEqual([]);
    });

    it('refuses a payment sent from another site', async () => {
        const jar = await signIn();

        for (const path of ['invoices', 'invoices/INV-1/pay', 'invoices/INV-1/check']) {
            const response = await post(jar, `/api/billing/toko-sari/${path}`, { months: 1 }, 'https://jahat.example');
            expect(response.status).toBe(403);
        }
        expect(platform.billingRequests).toEqual([]);
    });

    it('asks a visitor to sign in', async () => {
        expect((await browser().send('/api/billing/toko-sari')).status).toBe(401);
        expect((await post(browser(), '/api/billing/toko-sari/invoices', { months: 1 })).status).toBe(401);
        expect(platform.billingRequests).toEqual([]);
    });

    // The platform counts every request against one limit for all organisations.
    it('tells the page why someone may not pay, without asking the platform', async () => {
        const jar = await signIn('sub-budi');

        for (const path of ['invoices', 'invoices/INV-1/pay', 'invoices/INV-1/check']) {
            const response = await post(jar, `/api/billing/toko-sari/${path}`, { months: 1 });

            expect(response.status).toBe(403);
            expect((await response.json()).data).toEqual({ code: 'actor_not_allowed', fields: null });
        }
        expect(platform.billingRequests).toEqual([]);
    });

    it('shows a member who cannot pay how the organisation stands', async () => {
        const jar = await signIn('sub-budi');

        const response = await jar.send('/api/billing/toko-sari');

        expect(response.status).toBe(200);
        expect(await response.json()).toMatchObject({ subscription: { status: 'grace' }, invoices: [] });
    });

    it('reads a subscription for the application itself', async () => {
        const response = await browser().send('/api/subscription/toko-sari');

        expect(response.status).toBe(200);
        expect((await response.json()).status).toBe('grace');
    });
});

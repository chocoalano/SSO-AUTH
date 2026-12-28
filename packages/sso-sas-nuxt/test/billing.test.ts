import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { tenant, world, type World } from './helpers';

let w: World;

beforeEach(async () => {
    w = await world();
});
afterEach(() => w.stop());

/** A platform of its own for a test that needs other settings. */
async function another(...options: Parameters<typeof world>) {
    await w.stop();
    w = await world(...options);
}

const QUOTA = { credits: 10_000, startsAt: 1_800_000_000, endsAt: 1_802_592_000 };
const PAID = {
    status: 'active' as const,
    endsAt: 1_802_592_000,
    graceEndsAt: 1_803_196_800,
    monthlyAmount: 150_000,
    quota: QUOTA,
};

describe('the subscription', () => {
    it('reads a subscription with nobody signed in', async () => {
        w.platform.subscribe('toko-sari', PAID);

        expect(await w.sso.billing.subscription('toko-sari')).toEqual(PAID);
        expect(w.platform.billingRequests).toEqual([
            { method: 'GET', path: '/api/tenants/toko-sari/subscription', body: null },
        ]);
    });

    it('gives a free application no dates and no quota', async () => {
        w.platform.subscribe('toko-sari', { status: 'free' });

        expect(await w.sso.billing.subscription('toko-sari')).toEqual({
            status: 'free',
            endsAt: null,
            graceEndsAt: null,
            monthlyAmount: null,
            quota: null,
        });
    });

    it('refuses an organisation the application is not switched on for', async () => {
        await expect(w.sso.billing.subscription('toko-lain')).rejects.toMatchObject({
            status: 403,
            code: 'application_unavailable',
        });
    });

    it.each(['a/b', '..', '.', '', 'a?b', 'x'.repeat(65)])('sends nothing for the id %j', async (id) => {
        await expect(w.sso.billing.subscription(id)).rejects.toMatchObject({ status: 404 });
        expect(w.platform.billingRequests).toEqual([]);
    });
});

describe('when it cannot tell, the answer is 503', () => {
    const cannotTell = async () => {
        await expect(w.sso.billing.subscription('toko-sari')).rejects.toMatchObject({ status: 503 });
    };

    it('with the platform down', async () => {
        w.platform.goDown();

        await cannotTell();
    });

    it('with a client secret the platform refuses, saying so in the log', async () => {
        const warnings: string[] = [];
        await another({ SSO_SAS_CLIENT_SECRET: 'wrong' }, { logger: { warn: (text: string) => warnings.push(text) } });

        await cannotTell();
        expect(warnings.join()).toContain('SSO_SAS_CLIENT_ID');
    });

    it.each([
        ['a proxy that refuses on its own', () => new Response('Forbidden', { status: 403 })],
        ['a proxy that finds no page', () => Response.json({ message: 'Not Found' }, { status: 404 })],
        ['a status it does not know', () => Response.json({ status: 'paused' })],
        ['a quota it cannot read', () => Response.json({ status: 'active', quota: { credits: 'many' } })],
    ])('with %s', async (_, answer) => {
        await another({}, { fetch: async () => answer() });

        await cannotTell();
    });
});

describe('invoices and payment', () => {
    const owner = { ...tenant('toko-sari', 'owner'), permissions: ['demo.access', 'demo.billing'] };
    let session: string;

    beforeEach(async () => {
        w.platform.grant('sub-sari', [owner]);
        w.platform.subscribe('toko-sari', { status: 'lapsed' });
        session = await w.signIn();
    });

    const raise = () => w.sso.billing.createInvoice(session, 'toko-sari', 3);
    const lastBody = () => w.platform.billingRequests.at(-1)?.body;

    it('raises a renewal and lists it', async () => {
        const invoice = await raise();

        expect(invoice).toEqual({
            number: expect.any(String),
            status: 'pending',
            months: 3,
            amount: 450_000,
            createdAt: expect.any(Number),
            paidAt: null,
            lines: [{ app: 'DEMO', monthlyAmount: 150_000 }],
        });
        expect(lastBody()).toEqual({ actor_token: expect.stringContaining('access-'), months: 3 });
        expect(await w.sso.billing.invoices(session, 'toko-sari')).toEqual([invoice]);
    });

    it('opens a payment page that brings them back', async () => {
        const { number } = await raise();

        const url = await w.sso.billing.pay(session, 'toko-sari', number, '/tagihan');

        expect(url).toBe(`${w.platform.url}/pay/${number}`);
        expect(lastBody()?.return_url).toBe('http://localhost:3000/tagihan');
    });

    it('sees the invoice paid and the subscription running', async () => {
        const { number } = await raise();
        w.platform.settle(number);

        const checked = await w.sso.billing.check(session, 'toko-sari', number);

        expect(checked).toMatchObject({ number, status: 'paid', paidAt: expect.any(Number) });
        expect((await w.sso.billing.subscription('toko-sari')).status).toBe('active');
    });

    it('refuses someone who may not pay', async () => {
        w.platform.grant('sub-sari', [tenant('toko-sari')]);

        await expect(raise()).rejects.toMatchObject({ status: 403, code: 'actor_not_allowed' });
    });

    it.each([undefined, 'x'.repeat(43)])('asks nothing for someone who is not signed in (%j)', async (nobody) => {
        await expect(w.sso.billing.invoices(nobody, 'toko-sari')).rejects.toMatchObject({ status: 401 });
        expect(w.platform.billingRequests).toEqual([]);
    });

    it('renews an expired access token before paying', async () => {
        const { number } = await raise();
        w.travel(900);

        await w.sso.billing.pay(session, 'toko-sari', number, '/tagihan');

        expect(w.platform.refreshCalls).toBe(1);
    });

    it('asks for a new sign-in when the platform no longer takes the token', async () => {
        w.platform.expireAccessTokens();

        await expect(raise()).rejects.toMatchObject({ status: 401, code: 'invalid_actor' });
    });

    it('keeps the session when the platform is down', async () => {
        const { number } = await raise();
        w.platform.goDown();

        await expect(w.sso.billing.check(session, 'toko-sari', number)).rejects.toMatchObject({ status: 503 });

        w.platform.comeBack();
        expect((await w.sso.billing.check(session, 'toko-sari', number)).status).toBe('pending');
    });

    it('passes on what the platform said about a field', async () => {
        const { number } = await raise();

        await expect(
            w.sso.billing.pay(session, 'toko-sari', number, 'https://jahat.example/x'),
        ).rejects.toMatchObject({ status: 422, fields: { return_url: expect.any(Array) } });
    });

    it('does not find an invoice of another organisation', async () => {
        const { number } = await raise();
        w.platform.subscribe('toko-lain');
        w.platform.grant('sub-sari', [owner, { ...owner, id: 'toko-lain' }]);

        await expect(w.sso.billing.check(session, 'toko-lain', number)).rejects.toMatchObject({ status: 404 });
    });

    it.each(['../payment', 'a/b', '..', ''])('sends nothing for the invoice number %j', async (number) => {
        await expect(w.sso.billing.check(session, 'toko-sari', number)).rejects.toMatchObject({ status: 404 });
        await expect(w.sso.billing.pay(session, 'toko-sari', number, '/')).rejects.toMatchObject({ status: 404 });
        expect(w.platform.billingRequests).toEqual([]);
    });
});

describe('the fake stands in for a late payer as the platform does', () => {
    const owner = { ...tenant('toko-sari', 'owner'), permissions: ['demo.access', 'demo.billing'] };
    const now = () => Math.floor(w.now() / 1000);
    const permissions = async (session: string) => (await w.sso.check(session))?.tenants[0]?.permissions;

    it('gives a lapsed organisation no time and no quota', async () => {
        w.platform.subscribe('toko-sari', { status: 'lapsed' });

        const lapsed = await w.sso.billing.subscription('toko-sari');

        expect(lapsed.quota).toBeNull();
        expect(lapsed.endsAt).toBeLessThan(now());
        expect(lapsed.graceEndsAt).toBeLessThan(now());
    });

    it('keeps the last window through the grace period', async () => {
        w.platform.subscribe('toko-sari', { status: 'grace' });

        const late = await w.sso.billing.subscription('toko-sari');

        expect(late.endsAt).toBeLessThan(now());
        expect(late.graceEndsAt).toBeGreaterThan(now());
        expect(late.quota).toMatchObject({ credits: 10_000, endsAt: late.endsAt });
    });

    it('leaves only the billing pass once lapsed, until it is paid', async () => {
        w.platform.grant('sub-sari', [owner]).subscribe('toko-sari', { status: 'lapsed' });
        const session = await w.signIn();
        expect(await permissions(session)).toEqual(['demo.billing']);

        const { number } = await w.sso.billing.createInvoice(session, 'toko-sari', 1);
        w.platform.settle(number);
        w.travel(61);

        expect(await permissions(session)).toEqual(['demo.access', 'demo.billing']);
    });

    it('shuts a member out of a lapsed organisation', async () => {
        w.platform.subscribe('toko-sari', { status: 'lapsed' });
        w.platform.grant('sub-sari', [tenant('toko-sari')]);

        await expect(w.signIn()).rejects.toThrow('refused');
    });
});

import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { tenant, world, type World } from './helpers';

let w: World;

beforeEach(async () => {
    w = await world();
});
afterEach(() => w.stop());

const logout = async (sub = 'sub-sari') => w.sso.backchannelLogout(await w.platform.logoutToken(sub));
const push = async (event: string, details?: object) => w.sso.event(await w.platform.eventToken('sub-sari', event, details));

const claims = (jti: string) => ({
    iss: w.platform.url,
    aud: w.platform.clientId,
    sub: 'sub-sari',
    iat: Math.floor(w.now() / 1000),
    jti,
    events: { 'http://schemas.openid.net/event/backchannel-logout': {} },
});

describe('notices from the platform', () => {
    it('ends every session of the person on a logout', async () => {
        const laptop = await w.signIn();
        const phone = await w.signIn();

        expect(await logout()).toEqual({ status: 200 });

        expect(await w.sso.check(laptop)).toBeNull();
        expect(await w.sso.check(phone)).toBeNull();
    });

    it('leaves other people signed in', async () => {
        w.platform.person('sub-budi', 'Budi Santoso', 'budi@example.test');
        const sari = await w.signIn();
        const budi = await w.signIn('sub-budi');

        await logout();

        expect(await w.sso.check(sari)).toBeNull();
        expect(await w.sso.check(budi)).not.toBeNull();
    });

    it('does not sign out the next session when a logout is sent again', async () => {
        const token = await w.platform.logoutToken('sub-sari');
        await w.signIn();
        await w.sso.backchannelLogout(token);

        w.travel(5);
        const again = await w.signIn();

        expect(await w.sso.backchannelLogout(token)).toEqual({ status: 200 });
        expect(await w.sso.check(again)).not.toBeNull();
    });

    it('refuses what the platform did not send for this application', async () => {
        const session = await w.signIn();
        const good = await w.platform.logoutToken('sub-sari');
        const [header, body, signature] = good.split('.') as [string, string, string];
        const forged: [string, string | undefined][] = [
            ['a signature that does not match', `${header}.Z${body.slice(1)}.${signature}`],
            ["another application's audience", await w.platform.sign({ ...claims('a'), aud: 'someone-else' })],
            ['another issuer', await w.platform.sign({ ...claims('b'), iss: 'https://evil.example.test' })],
            ['a message from an hour ago', await w.platform.sign({ ...claims('c'), iat: claims('c').iat - 3600 })],
            ['a message from the future', await w.platform.sign({ ...claims('d'), iat: claims('d').iat + 120 })],
            ['one that ran out', await w.platform.sign({ ...claims('e'), exp: claims('e').iat - 120 })],
            ['alg none', await w.platform.signWith({ alg: 'none', kid: 'test-key' }, claims('f'))],
            ['a symmetric algorithm', await w.platform.signWith({ alg: 'HS256', kid: 'test-key' }, claims('g'))],
            ['no key id', await w.platform.signWith({ alg: 'RS256' }, claims('h'))],
            ['an unknown key', await w.platform.signWith({ alg: 'RS256', kid: 'other' }, claims('i'))],
            ['no events', await w.platform.sign({ ...claims('j'), events: undefined })],
            ['not a token', 'garbage'],
            ['nothing', ''],
            ['nothing at all', undefined],
        ];

        for (const [why, token] of forged) {
            expect(await w.sso.backchannelLogout(token), why).toMatchObject({
                status: 400,
                body: { err: 'invalid_request' },
            });
        }
        expect(await w.sso.check(session)).not.toBeNull();
    });

    it('accepts an issuer with a trailing slash and an audience list', async () => {
        const token = await w.platform.sign({ ...claims('k'), iss: `${w.platform.url}/`, aud: [w.platform.clientId] });

        expect(await w.sso.backchannelLogout(token)).toEqual({ status: 200 });
    });

    it('closes sessions and tells the application about a suspension', async () => {
        const session = await w.signIn();

        expect(await push('account-suspended')).toEqual({ status: 202 });
        expect(await w.sso.check(session)).toBeNull();
        await push('account-restored');

        expect(w.hooks).toEqual(['suspended:sub-sari:true', 'suspended:sub-sari:false']);
    });

    it('calls suspended again for a second delivery with its own id', async () => {
        await push('account-suspended');
        await push('account-suspended');

        expect(w.hooks).toEqual(['suspended:sub-sari:true', 'suspended:sub-sari:true']);
    });

    it('closes sessions and tells the application about a deletion', async () => {
        const session = await w.signIn();

        await push('account-deleted');

        expect(await w.sso.check(session)).toBeNull();
        expect(w.hooks).toEqual(['deleted:sub-sari']);
    });

    it('works for an application without the optional hooks', async () => {
        delete w.account.suspended;
        delete w.account.deleted;

        expect(await push('account-suspended')).toEqual({ status: 202 });
        expect(await push('account-deleted')).toEqual({ status: 202 });
    });

    it('fetches an updated account on the next request, once', async () => {
        const session = await w.signIn();
        w.platform.rename('sub-sari', 'Sari Kusuma');
        w.travel(1);

        await push('account-updated', { changed: ['name'] });
        await w.sso.check(session);

        expect(w.users.get('sub-sari')!.name).toBe('Sari Kusuma');
        const asked = w.platform.userinfoCalls;
        await w.sso.check(session);
        expect(w.platform.userinfoCalls).toBe(asked);
    });

    it('refuses a re-sync that names no user, and tries again', async () => {
        const session = await w.signIn();
        const sync = w.account.sync;
        w.account.sync = async () => ({}) as { userId: string };
        w.travel(1);
        await push('account-updated', { changed: ['name'] });

        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 500 });

        w.account.sync = sync;
        expect((await w.sso.check(session))?.userId).toBe('u-sub-sari');
    });

    it('does not miss a change announced right after the platform answered', async () => {
        let announce = false;
        await w.stop();
        w = await world(
            {},
            {
                fetch: async (input, init) => {
                    const response = await fetch(input, init);
                    if (announce && String(input).endsWith('/userinfo')) {
                        announce = false;
                        w.travel(1);
                        await push('account-updated', { changed: ['name'] });
                        w.travel(1);
                    }

                    return response;
                },
            },
        );
        announce = true;

        const session = await w.signIn();
        const asked = w.platform.userinfoCalls;
        await w.sso.check(session);

        expect(w.platform.userinfoCalls).toBe(asked + 1);
    });

    it('signs out on losing all access, and only refreshes on a change', async () => {
        const session = await w.signIn();
        w.platform.grant('sub-sari', [tenant('toko-baru')]);
        w.travel(1);

        await push('access-changed', { tenants: ['toko-baru'] });
        expect((await w.sso.check(session))?.tenants.map((t) => t.id)).toEqual(['toko-baru']);

        await push('access-changed', { tenants: [] });
        expect(await w.sso.check(session)).toBeNull();
    });

    it('accepts and ignores events it does not know', async () => {
        const session = await w.signIn();

        expect(await push('ping')).toEqual({ status: 202 });
        expect(await push('something-newer')).toEqual({ status: 202 });
        expect(await w.sso.check(session)).not.toBeNull();
    });

    it('answers 503, not 400, when the keys cannot be fetched', async () => {
        await w.stop();
        w = await world(
            {},
            {
                fetch: (input, init) =>
                    String(input).includes('jwks')
                        ? Promise.reject(new TypeError('fetch failed'))
                        : fetch(input, init),
            },
        );

        await expect(logout()).rejects.toMatchObject({ status: 503 });
    });
});

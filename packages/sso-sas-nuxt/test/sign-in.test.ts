import { createHash } from 'node:crypto';

import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { createSso } from '../src/runtime/core/sso';
import { grantKey, world, type World } from './helpers';

let w: World;

beforeEach(async () => {
    w = await world();
});
afterEach(() => w.stop());

const params = (url: string) => Object.fromEntries(new URL(url).searchParams);
const error = (url: string) => new URL(url).searchParams.get('sso_error');

/** Starts a sign-in and returns what the platform would send back. */
async function start(returnTo?: unknown) {
    const begun = await w.sso.beginSignIn(returnTo);
    const query = { code: w.platform.authorize('sub-sari'), state: params(begun.url).state!, iss: w.platform.url };

    return { ...begun, query };
}

describe('sign-in', () => {
    it('tells the application whether the account has two-step verification', async () => {
        await w.signIn();
        expect(w.users.get('sub-sari')?.twoFactor).toBe(false);

        w.platform.twoFactor('sub-sari');
        await w.signIn();

        expect(w.users.get('sub-sari')?.twoFactor).toBe(true);
    });

    it('sends people to the platform with PKCE and state', async () => {
        const { url } = await w.sso.beginSignIn();
        const to = new URL(url);

        expect(to.origin).toBe(w.platform.url);
        expect(to.pathname).toBe('/oauth/authorize');
        expect(params(url)).toMatchObject({
            client_id: w.platform.clientId,
            response_type: 'code',
            code_challenge_method: 'S256',
            scope: 'openid profile email',
            redirect_uri: 'http://localhost:3000/auth/sso-sas/callback',
        });
        expect(params(url).state).toBeTruthy();
        expect(params(url).code_challenge).toBeTruthy();
    });

    it('exchanges the code with the matching verifier and secret', async () => {
        const { browserId, url, query } = await start();
        await w.sso.completeSignIn(browserId, query);

        const sent = w.platform.tokenRequests[0]!;
        expect(sent.get('client_secret')).toBe(w.platform.clientSecret);
        expect(sent.get('redirect_uri')).toBe('http://localhost:3000/auth/sso-sas/callback');
        expect(createHash('sha256').update(sent.get('code_verifier')!).digest('base64url')).toBe(
            params(url).code_challenge,
        );
    });

    it('signs in, syncs the account and returns to the page', async () => {
        const { browserId, query } = await start('/dashboard?tab=1');

        const result = await w.sso.completeSignIn(browserId, query);

        expect(result.sessionId).toMatch(/^[\w-]{43}$/);
        expect(result.redirectTo).toBe('http://localhost:3000/dashboard?tab=1');
        expect(w.users.get('sub-sari')).toMatchObject({
            name: 'Sari Wijaya',
            email: 'sari@example.test',
            emailVerified: true,
            tenants: [{ id: 'toko-sari', appRole: 'user' }],
        });
        const stored = await w.store.get(grantKey(result.sessionId));
        expect(stored).not.toContain('access-');
        expect(stored).not.toContain('refresh-');
    });

    it('goes to SSO_SAS_HOME when returnTo leads elsewhere', async () => {
        const { browserId, query } = await start('//evil.test');

        expect((await w.sso.completeSignIn(browserId, query)).redirectTo).toBe('http://localhost:3000/');
    });

    it('refuses a wrong state, another browser and a wrong issuer', async () => {
        const { browserId, query } = await start();
        const refusals = [
            [browserId, { ...query, state: 'forged' }, 'invalid_state'],
            [undefined, query, 'invalid_state'],
            [(await w.sso.beginSignIn()).browserId, query, 'invalid_state'],
            [browserId, { ...query, iss: 'https://evil.test' }, 'invalid_issuer'],
        ] as const;

        for (const [browser, sent, reason] of refusals) {
            const result = await w.sso.completeSignIn(browser, sent);
            expect(result.sessionId).toBeNull();
            expect(error(result.redirectTo)).toBe(reason);
        }
        expect(w.platform.tokenRequests).toHaveLength(0);
    });

    it('passes on the reason when the platform refuses', async () => {
        const denied = await w.sso.completeSignIn(undefined, { error: 'access_denied' });
        const strange = await w.sso.completeSignIn(undefined, { error: '<script>' });

        expect(denied).toEqual({ sessionId: null, redirectTo: 'http://localhost:3000/?sso_error=access_denied' });
        expect(error(strange.redirectTo)).toBe('error');
    });

    it('refuses a code the platform does not take', async () => {
        const { browserId, query } = await start();

        const result = await w.sso.completeSignIn(browserId, { ...query, code: 'unknown' });

        expect(error(result.redirectTo)).toBe('invalid_grant');
    });

    it('returns to a page whose address has letters outside ASCII', async () => {
        const { browserId, query } = await start('/laporan/\u65e5\u672c?q=a b');

        const { redirectTo } = await w.sso.completeSignIn(browserId, query);

        expect(redirectTo).toBe('http://localhost:3000/laporan/%E6%97%A5%E6%9C%AC?q=a%20b');
    });

    it('does not put the session id itself in the store', async () => {
        const session = await w.signIn();
        w.travel(61);
        await w.sso.check(session);

        expect(w.written().filter((key) => key.includes(session))).toEqual([]);
    });

    it('remembers that a session was replaced, so its cookie is left alone', async () => {
        const first = await w.signIn();
        const other = await w.signIn();
        const { browserId, query } = await start();

        await w.sso.completeSignIn(browserId, query, first);

        expect(await w.sso.wasReplaced(first)).toBe(true);
        expect(await w.sso.wasReplaced(other)).toBe(false);
    });

    it('does not let a check that is running bring the replaced session back', async () => {
        let hold: Promise<void> | null = null;
        let asked = () => {};
        await w.stop();
        w = await world(
            {},
            {
                fetch: async (input, init) => {
                    const response = await fetch(input, init);
                    if (hold && String(input).endsWith('/userinfo')) {
                        const waiting = hold;
                        hold = null;
                        asked();
                        await waiting;
                    }

                    return response;
                },
            },
        );
        const first = await w.signIn();
        w.travel(61);
        let release = () => {};
        const reached = new Promise<void>((resolve) => (asked = resolve));
        hold = new Promise<void>((resolve) => (release = resolve));
        const running = w.sso.check(first);
        await reached;

        const { browserId, query } = await start();
        const replacing = w.sso.completeSignIn(browserId, query, first);
        setTimeout(() => release(), 200);
        await replacing;
        await running;

        expect(await w.sso.check(first)).toBeNull();
    });

    it('lets both of two tabs finish', async () => {
        const first = await start();
        const second = await start();

        expect((await w.sso.completeSignIn(first.browserId, first.query)).sessionId).toBeTruthy();
        expect((await w.sso.completeSignIn(second.browserId, second.query)).sessionId).toBeTruthy();
    });

    it('leaves the first session alone when the callback is loaded again', async () => {
        const { browserId, query } = await start();
        const first = await w.sso.completeSignIn(browserId, query);

        const again = await w.sso.completeSignIn(browserId, query);

        expect(error(again.redirectTo)).toBe('invalid_state');
        expect(await w.store.get(grantKey(first.sessionId))).not.toBeNull();
    });

    it('does not sign in when sync throws', async () => {
        w.account.sync = async () => {
            throw new Error('database is gone');
        };
        const { browserId, query } = await start();

        await expect(w.sso.completeSignIn(browserId, query)).rejects.toThrow('database is gone');
        expect(await w.present('grant:')).toEqual([]);
    });

    it('fails with 500 and says how when no account is registered', async () => {
        const sso = createSso({ config: w.config, store: w.store, account: () => undefined, now: w.now });
        const { browserId, url } = await sso.beginSignIn();

        await expect(
            sso.completeSignIn(browserId, {
                code: w.platform.authorize('sub-sari'),
                state: params(url).state!,
                iss: w.platform.url,
            }),
        ).rejects.toMatchObject({ status: 500, message: expect.stringContaining('defineSsoAccount') });
    });

    it('gives a new session id on every sign-in and drops the one it replaces', async () => {
        const first = await w.signIn();
        const { browserId, query } = await start();

        const second = await w.sso.completeSignIn(browserId, query, first);

        expect(second.sessionId).not.toBe(first);
        expect(await w.store.get(grantKey(first))).toBeNull();
    });
});

describe('sign-out', () => {
    it('ends the session and goes through the platform', async () => {
        const session = await w.signIn();

        const url = await w.sso.signOut(session);

        expect(new URL(url).origin).toBe(w.platform.url);
        expect(new URL(url).pathname).toBe('/oauth/logout');
        expect(params(url)).toEqual({
            client_id: w.platform.clientId,
            post_logout_redirect_uri: 'http://localhost:3000/',
        });
        expect(await w.store.get(grantKey(session))).toBeNull();
    });

    it('still goes to the platform without a session', async () => {
        expect(new URL(await w.sso.signOut(undefined)).pathname).toBe('/oauth/logout');
        expect(new URL(await w.sso.signOut('../lock:x')).pathname).toBe('/oauth/logout');
    });
});

it('keeps the sub-path of the application in every address', async () => {
    await w.stop();
    w = await world({ SSO_SAS_APP_URL: 'https://x.test/app' });
    const { browserId, url, query } = await start('/reports');

    expect(params(url).redirect_uri).toBe('https://x.test/app/auth/sso-sas/callback');
    expect((await w.sso.completeSignIn(browserId, query)).redirectTo).toBe('https://x.test/app/reports');
    for (const [asked, sent] of [
        ['/../other', 'https://x.test/app/'],
        ['/%2e%2e/other', 'https://x.test/app/'],
        ['/a/../b', 'https://x.test/app/b'],
    ]) {
        const next = await start(asked);
        expect((await w.sso.completeSignIn(next.browserId, next.query)).redirectTo).toBe(sent);
    }
    expect(params(await w.sso.signOut(undefined)).post_logout_redirect_uri).toBe('https://x.test/app/');
});

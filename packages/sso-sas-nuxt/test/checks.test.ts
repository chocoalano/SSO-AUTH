import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { createSso } from '../src/runtime/core/sso';
import { contextOf, SsoError } from '../src/runtime/core/types';
import { grantKey, tenant, world, type World } from './helpers';

let w: World;

beforeEach(async () => {
    w = await world();
});
afterEach(() => w.stop());

const tenants = async (session: string) => (await w.sso.check(session))?.tenants.map((t) => t.id);

describe('the access check', () => {
    it('asks the platform at most once a minute', async () => {
        const session = await w.signIn();
        const asked = w.platform.userinfoCalls;

        for (let i = 0; i < 3; i++) expect(await w.sso.check(session)).not.toBeNull();
        expect(w.platform.userinfoCalls).toBe(asked);

        w.travel(61);
        await w.sso.check(session);
        await w.sso.check(session);
        expect(w.platform.userinfoCalls).toBe(asked + 1);
    });

    it('returns who is signed in and nothing about tokens', async () => {
        const session = await w.sso.check(await w.signIn());

        expect(Object.keys(session!).sort()).toEqual(
            ['email', 'emailVerified', 'name', 'signedInAt', 'sub', 'tenants', 'twoFactor', 'userId'],
        );
        expect(session).toMatchObject({ sub: 'sub-sari', userId: 'u-sub-sari', name: 'Sari Wijaya' });
    });

    it('picks up two-step verification turned off since sign-in', async () => {
        w.platform.twoFactor('sub-sari');
        const session = await w.signIn();
        expect((await w.sso.check(session))?.twoFactor).toBe(true);

        w.platform.twoFactor('sub-sari', false);
        w.travel(61);

        expect((await w.sso.check(session))?.twoFactor).toBe(false);
    });

    it('reads a session stored by the previous version as not verified', async () => {
        const session = await w.signIn();
        const key = grantKey(session);
        const { twoFactor: _, ...older } = JSON.parse((await w.store.get(key))!);
        await w.store.set(key, JSON.stringify(older), 3600);

        expect((await w.sso.check(session))?.twoFactor).toBe(false);
    });

    it('shows a lost tenant at the next check', async () => {
        const session = await w.signIn();
        w.platform.grant('sub-sari', [tenant('toko-baru')]);

        expect(await tenants(session)).toEqual(['toko-sari']);
        w.travel(61);
        expect(await tenants(session)).toEqual(['toko-baru']);
    });

    it('renews an expired access token once and keeps the person in', async () => {
        const session = await w.signIn();
        w.platform.expireAccessTokens();

        w.travel(61);
        expect(await w.sso.check(session)).not.toBeNull();
        expect(w.platform.refreshCalls).toBe(1);

        w.travel(61);
        expect(await w.sso.check(session)).not.toBeNull();
        expect(w.platform.refreshCalls).toBe(1);
    });

    it('ends the session on a refused refresh token, for good', async () => {
        const session = await w.signIn();
        w.platform.expireAccessTokens();
        w.platform.refuseRefreshTokens();

        w.travel(61);
        expect(await w.sso.check(session)).toBeNull();
        expect(await w.sso.check(session)).toBeNull();
        expect(await w.store.get(grantKey(session))).toBeNull();
    });

    it('signs a suspended account out at the next check', async () => {
        const session = await w.signIn();
        w.platform.suspend('sub-sari');

        w.travel(61);
        expect(await w.sso.check(session)).toBeNull();
    });

    it('lets nobody in on trust when the platform cannot answer, and keeps the session', async () => {
        const session = await w.signIn();
        w.platform.goDown();

        w.travel(61);
        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 503 });
        expect(await w.store.get(grantKey(session))).not.toBeNull();
    });

    it('does not sync a renamed account before the platform says so', async () => {
        const session = await w.signIn();
        w.platform.rename('sub-sari', 'Sari Kusuma');

        w.travel(61);
        expect((await w.sso.check(session))?.name).toBe('Sari Kusuma');
        expect(w.users.get('sub-sari')!.name).toBe('Sari Wijaya');
    });

    it('shares one renewal between requests at the same moment', async () => {
        const session = await w.signIn();
        w.platform.expireAccessTokens();
        w.travel(61);

        const answers = await Promise.all([1, 2, 3].map(() => w.sso.check(session)));

        expect(answers.every(Boolean)).toBe(true);
        expect(w.platform.refreshCalls).toBe(1);
    });

    it('knows nothing about a made-up session', async () => {
        expect(await w.sso.check(undefined)).toBeNull();
        expect(await w.sso.check('revoked:sub-sari')).toBeNull();
        expect(await w.sso.check('a'.repeat(43))).toBeNull();
    });

    it('ends a session that was idle longer than SSO_SAS_SESSION_MINUTES', async () => {
        const session = await w.signIn();
        w.travel(119 * 60);
        expect(await w.sso.check(session)).not.toBeNull();

        // That check counted as use, so the two hours start again.
        w.travel(119 * 60);
        expect(await w.sso.check(session)).not.toBeNull();

        w.travel(121 * 60);
        expect(await w.sso.check(session)).toBeNull();
    });
});

describe('when something is wrong', () => {
    /** An application whose calls to the platform can be made to misbehave. */
    async function broken() {
        let mode: 'fine' | 'hang' | 'html' = 'fine';
        await w.stop();
        w = await world(
            {},
            {
                timeoutMs: 50,
                fetch: (input, init) => {
                    if (mode === 'hang') {
                        return new Promise((_, reject) =>
                            init!.signal!.addEventListener('abort', () => reject(init!.signal!.reason)),
                        );
                    }

                    return mode === 'html'
                        ? Promise.resolve(new Response('<html>maintenance</html>', { status: 200 }))
                        : fetch(input, init);
                },
            },
        );

        return { set: (next: typeof mode) => (mode = next) };
    }

    it('gives up after the timeout when the platform hangs', async () => {
        const platform = await broken();
        const session = await w.signIn();
        w.travel(61);

        platform.set('hang');
        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 503 });

        platform.set('fine');
        expect(await w.sso.check(session)).not.toBeNull();
    });

    it.each([61, 901])('treats a 200 that is not JSON as unreachable (%i seconds later)', async (later) => {
        const platform = await broken();
        const session = await w.signIn();
        w.travel(later);

        platform.set('html');
        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 503 });

        platform.set('fine');
        expect(await w.sso.check(session)).not.toBeNull();
    });

    /** An application where something in front of the platform answers one path itself. */
    async function intercepted() {
        let answer: { path: string; response: () => Response } | null = null;
        const warnings: string[] = [];
        await w.stop();
        w = await world(
            {},
            {
                logger: { warn: (message: string) => void warnings.push(message) },
                fetch: (input, init) =>
                    answer && String(input).endsWith(answer.path)
                        ? Promise.resolve(answer.response())
                        : fetch(input, init),
            },
        );

        return {
            warnings,
            set: (path: string, status: number, body: string) =>
                (answer = { path, response: () => new Response(body, { status }) }),
            clear: () => (answer = null),
        };
    }

    it.each([
        ['/api/oauth/token', 403, '<html>blocked</html>'],
        ['/api/oauth/token', 404, '<html>not found</html>'],
        ['/api/oauth/token', 400, '{"error":"unsupported_grant_type"}'],
        ['/api/oauth/userinfo', 403, '<html>blocked</html>'],
        ['/api/oauth/userinfo', 401, '<html>sign in to the proxy</html>'],
    ])('keeps the session when %s answers %i with something the platform never says', async (path, status, body) => {
        const front = await intercepted();
        const session = await w.signIn();
        // Due, and with a token that has run out, so both endpoints are asked.
        w.travel(901);

        front.set(path, status, body);
        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 503 });

        front.clear();
        expect(await w.sso.check(session)).not.toBeNull();
    });

    it('keeps sessions and says why when the platform does not accept the client secret', async () => {
        const front = await intercepted();
        const session = await w.signIn();
        w.travel(901);

        front.set('/api/oauth/token', 401, '{"error":"invalid_client"}');
        await expect(w.sso.check(session)).rejects.toMatchObject({ status: 503 });
        await expect(w.signIn()).rejects.toMatchObject({ status: 503 });
        expect(front.warnings.join()).toContain('SSO_SAS_CLIENT_SECRET');

        front.clear();
        expect(await w.sso.check(session)).not.toBeNull();
    });

    it('keeps the new refresh token when the store stumbles while saving it', async () => {
        const session = await w.signIn();
        const set = w.store.set;
        let failures = 1;
        w.store.set = (key, value, ttl) =>
            key.startsWith('grant:') && failures-- > 0
                ? Promise.reject(new SsoError(503, 'a blip'))
                : set(key, value, ttl);

        w.travel(901);
        expect(await w.sso.check(session)).not.toBeNull();

        // A lost token would be the used one here, and the platform would end everything.
        w.travel(901);
        expect(await w.sso.check(session)).not.toBeNull();
        expect(w.platform.refreshCalls).toBe(2);
    });

    it('asks the platform for JSON', async () => {
        const accepted: (string | null)[] = [];
        await w.stop();
        w = await world(
            {},
            {
                fetch: (input, init) => {
                    if (String(input).includes('/api/oauth/')) accepted.push(new Headers(init?.headers).get('accept'));

                    return fetch(input, init);
                },
            },
        );

        await w.signIn();

        expect(accepted).toEqual(['application/json', 'application/json']);
    });

    it.each([61, 901])('asks for a new sign-in after the secret changed (%i seconds later)', async (later) => {
        const session = await w.signIn();
        const changed = createSso({
            config: { ...w.config, secret: 'x'.repeat(32) },
            store: w.store,
            account: () => w.account,
            now: w.now,
        });

        w.travel(later);
        expect(await changed.check(session)).toBeNull();
    });

    it('lets nobody in when the store is down', async () => {
        const session = await w.signIn();
        const down = createSso({
            config: w.config,
            store: {
                ...w.store,
                get: async () => {
                    throw new SsoError(503, 'down');
                },
            },
            account: () => w.account,
            now: w.now,
        });

        await expect(down.check(session)).rejects.toMatchObject({ status: 503 });
    });
});

it('knows tenants, admins and permissions', () => {
    const context = contextOf({
        sub: 's',
        userId: 'u',
        name: null,
        email: null,
        emailVerified: false, twoFactor: false,
        signedInAt: 0,
        tenants: [{ ...tenant('a'), appRole: 'admin' }, tenant('b', 'owner')],
    });

    expect(context.tenant('a')?.id).toBe('a');
    expect(context.isMember('b')).toBe(true);
    expect(context.isMember('c')).toBe(false);
    expect(context.isAdmin('a')).toBe(true);
    // Being the owner in the platform says nothing about this application.
    expect(context.isAdmin('b')).toBe(false);
    expect(context.can('a', 'demo.access')).toBe(true);
    expect(context.can('a', 'demo.manage')).toBe(false);
});

import { afterEach, beforeEach, expect, it } from 'vitest';

import { world, type World } from './helpers';

let w: World;

beforeEach(async () => {
    w = await world();
});
afterEach(() => w.stop());

it('gives the access token of the person using the application', async () => {
    const session = await w.signIn();

    expect(await w.sso.accessToken(session)).toBe('access-2');
    expect(w.platform.refreshCalls).toBe(0);
});

it('renews a token about to run out before handing it over', async () => {
    const session = await w.signIn();

    // Thirty of its 900 seconds left: still good for the check, too short to send on.
    w.travel(870);

    expect(await w.sso.accessToken(session)).toBe('access-3');
    expect(w.platform.refreshCalls).toBe(1);
});

it('has no token when the platform will not renew it', async () => {
    const session = await w.signIn();
    w.platform.refuseRefreshTokens();

    w.travel(870);

    expect(await w.sso.accessToken(session)).toBeNull();
    expect(await w.sso.check(session)).toBeNull();
});

it('does not hand a token to someone signed out everywhere', async () => {
    const session = await w.signIn();
    await w.store.set('revoked:sub-sari', String(Math.floor(w.now() / 1000)), 60);

    expect(await w.sso.accessToken(session)).toBeNull();
});

it('has no token without a session', async () => {
    expect(await w.sso.accessToken(undefined)).toBeNull();
});

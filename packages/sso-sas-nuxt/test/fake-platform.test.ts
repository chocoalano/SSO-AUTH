import { createRemoteJWKSet, jwtVerify } from 'jose';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FakePlatform } from '../src/runtime/testing';

let platform: FakePlatform;

beforeEach(async () => {
    platform = await FakePlatform.start();
    platform.person('sub-sari', 'Sari Wijaya', 'sari@example.test');
});
afterEach(() => platform.stop());

const tokens = (form: Record<string, string>) =>
    fetch(`${platform.url}/api/oauth/token`, {
        method: 'POST',
        body: new URLSearchParams({ client_id: platform.clientId, client_secret: platform.clientSecret, ...form }),
    });
const userinfo = (access: string) =>
    fetch(`${platform.url}/api/oauth/userinfo`, { headers: { authorization: `Bearer ${access}` } });
const signIn = async () =>
    (await tokens({ grant_type: 'authorization_code', code: platform.authorize('sub-sari') })).json();

describe('FakePlatform', () => {
    it('gives the five settings an application needs', () => {
        expect(platform.env('http://localhost:3791')).toMatchObject({
            SSO_SAS_URL: platform.url,
            SSO_SAS_CLIENT_ID: 'client-under-test',
            SSO_SAS_CLIENT_SECRET: 'secret-under-test',
            SSO_SAS_APP_URL: 'http://localhost:3791',
        });
        expect(platform.env().SSO_SAS_SECRET.length).toBeGreaterThanOrEqual(32);
    });

    it('hands out tokens for a code once', async () => {
        const code = platform.authorize('sub-sari');

        const first = await tokens({ grant_type: 'authorization_code', code });
        const second = await tokens({ grant_type: 'authorization_code', code });

        expect(await first.json()).toMatchObject({ token_type: 'Bearer', expires_in: 900 });
        expect(second.status).toBe(400);
        expect(await second.json()).toEqual({ error: 'invalid_grant' });
    });

    it('refuses a wrong client secret', async () => {
        const response = await tokens({
            grant_type: 'authorization_code',
            code: platform.authorize('sub-sari'),
            client_secret: 'nope',
        });

        expect(response.status).toBe(401);
    });

    it('rotates the refresh token', async () => {
        const { refresh_token } = await signIn();

        const renewed = await tokens({ grant_type: 'refresh_token', refresh_token });
        const again = await tokens({ grant_type: 'refresh_token', refresh_token });

        expect(renewed.status).toBe(200);
        expect(again.status).toBe(400);
        expect(platform.refreshCalls).toBe(2);
    });

    it('answers userinfo with tenants as the platform names them', async () => {
        platform.grant('sub-sari', [
            { id: 't1', slug: 't1', name: 'T1', role: 'owner', appRole: 'admin', permissions: ['a.access'] },
        ]);
        const { access_token } = await signIn();

        const answer = await (await userinfo(access_token)).json();

        expect(answer).toMatchObject({ sub: 'sub-sari', name: 'Sari Wijaya', email_verified: true });
        expect(answer.tenants[0]).toEqual({
            id: 't1', slug: 't1', name: 'T1', role: 'owner', app_role: 'admin', permissions: ['a.access'],
        });
        expect(platform.userinfoCalls).toBe(1);
    });

    it('stops taking tokens of a suspended person, and expired ones', async () => {
        const { access_token } = await signIn();
        platform.expireAccessTokens();
        expect((await userinfo(access_token)).status).toBe(401);

        const next = await signIn();
        platform.suspend('sub-sari');
        expect((await userinfo(next.access_token)).status).toBe(401);
    });

    it('signs logout tokens that verify against its keys', async () => {
        const keys = createRemoteJWKSet(new URL(`${platform.url}/.well-known/jwks.json`));

        const { payload, protectedHeader } = await jwtVerify(await platform.logoutToken('sub-sari'), keys, {
            issuer: platform.url,
            audience: platform.clientId,
        });

        expect(protectedHeader).toMatchObject({ alg: 'RS256', kid: 'test-key' });
        expect(payload.sub).toBe('sub-sari');
        expect(payload.events).toEqual({ 'http://schemas.openid.net/event/backchannel-logout': {} });
    });

    it('names events and gives each message its own id', async () => {
        const read = (token: string) => JSON.parse(Buffer.from(token.split('.')[1]!, 'base64url').toString());

        const one = read(await platform.eventToken('sub-sari', 'account-updated', { changed: ['name'] }));
        const two = read(await platform.eventToken('sub-sari', 'account-updated'));

        expect(one.events).toEqual({ 'urn:sas:event:account-updated': { changed: ['name'] } });
        expect(one.jti).not.toBe(two.jti);
    });

    it('sends a browser back from its sign-in and sign-out pages', async () => {
        const go = async (path: string) => {
            const response = await fetch(`${platform.url}${path}`, { redirect: 'manual' });

            return new URL(response.headers.get('location')!);
        };
        const authorize = '/oauth/authorize?redirect_uri=http%3A%2F%2Fapp.test%2Fcb&state=abc';

        expect((await go(authorize)).searchParams.get('error')).toBe('access_denied');
        platform.approve('sub-sari');
        const back = await go(authorize);
        expect(back.origin).toBe('http://app.test');
        expect(Object.fromEntries(back.searchParams)).toMatchObject({ state: 'abc', iss: platform.url });
        expect(back.searchParams.get('code')).toBeTruthy();
        expect(platform.authorizeCalls).toBe(2);
        expect((await go('/oauth/logout?post_logout_redirect_uri=http%3A%2F%2Fapp.test%2F')).href).toBe('http://app.test/');
    });

    it('answers 503 once it is down', async () => {
        platform.goDown();

        expect((await userinfo('x')).status).toBe(503);
        expect((await tokens({ grant_type: 'refresh_token', refresh_token: 'x' })).status).toBe(503);
    });
});

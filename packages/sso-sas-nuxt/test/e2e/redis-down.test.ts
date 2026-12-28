import { fileURLToPath } from 'node:url';

import { fetch, setup } from '@nuxt/test-utils/e2e';
import { afterAll, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';

const APP = 'http://localhost:3793';
const platform = await FakePlatform.start();

describe('when Redis cannot be reached', async () => {
    await setup({
        rootDir: fileURLToPath(new URL('../../playground', import.meta.url)),
        server: true,
        browser: false,
        port: 3793,
        env: { ...platform.env(APP), SSO_SAS_REDIS_URL: 'redis://127.0.0.1:1' },
    });

    afterAll(() => platform.stop());

    const cookie = `sso_sas_client-u=${'a'.repeat(43)}`;

    it.each(['/api/me', '/auth/sso-sas/session', '/protected'])(
        'answers 503 on %s, keeps the cookie and says nothing about the server',
        async (path) => {
            const response = await fetch(path, { headers: { cookie }, redirect: 'manual' });
            const body = await response.text();

            expect(response.status).toBe(503);
            expect(response.headers.getSetCookie()).toEqual([]);
            expect(body).not.toMatch(/ECONNREFUSED|retries|127\.0\.0\.1:1\b/);
        },
    );

    it('does not start a sign-in it could not finish', async () => {
        expect((await fetch('/auth/sso-sas/redirect', { redirect: 'manual' })).status).toBe(503);
    });
});

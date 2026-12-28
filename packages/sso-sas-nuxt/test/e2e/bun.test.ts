import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { FakePlatform } from '../../src/runtime/testing';
import { browser } from './browser';

const PORT = 3793;
const APP = `http://localhost:${PORT}`;
const root = fileURLToPath(new URL('../..', import.meta.url));

describe('the package on Bun', () => {
    let platform: FakePlatform;
    let server: ChildProcess;
    let log = '';

    beforeAll(async () => {
        platform = await FakePlatform.start();
        platform
            .person('sub-sari', 'Sari Wijaya', 'sari@example.test')
            .grant('sub-sari', [
                {
                    id: 'toko-sari',
                    slug: 'toko-sari',
                    name: 'Toko Sari',
                    role: 'owner',
                    appRole: 'admin',
                    permissions: ['demo.access', 'demo.billing'],
                },
            ])
            .subscribe('toko-sari');

        const build = spawnSync('npx', ['nuxi', 'build', 'playground'], {
            cwd: root,
            env: { ...process.env, NODE_ENV: 'production', NITRO_PRESET: 'bun' },
            encoding: 'utf8',
        });
        expect(build.status, build.stderr).toBe(0);
        const built = JSON.parse(readFileSync(`${root}/playground/.output/nitro.json`, 'utf8'));
        expect(built.preset).toBe('bun');

        server = spawn('bun', ['playground/.output/server/index.mjs'], {
            cwd: root,
            env: { ...process.env, ...platform.env(APP), NODE_ENV: 'production', PORT: String(PORT) },
        });
        server.stdout!.on('data', (chunk) => (log += chunk));
        server.stderr!.on('data', (chunk) => (log += chunk));

        for (let waited = 0; waited < 100; waited++) {
            const up = await fetch(`${APP}/auth/sso-sas/session`).catch(() => null);
            if (up) return;
            await new Promise((resolve) => setTimeout(resolve, 100));
        }
        throw new Error(`the server did not start:\n${log}`);
    });

    afterAll(async () => {
        server?.kill();
        await platform.stop();
    });

    it('serves sign-in and billing when built for Bun', async () => {
        const jar = browser((path, init) => fetch(`${APP}${path}`, init));
        const start = await jar.send('/auth/sso-sas/redirect');
        const state = new URL(start.headers.get('location')!).searchParams.get('state')!;
        const query = new URLSearchParams({ code: platform.authorize('sub-sari'), state, iss: platform.url });
        await jar.send(`/auth/sso-sas/callback?${query}`);

        expect((await jar.send('/api/me')).status).toBe(200);
        const page = await jar.send('/api/billing/toko-sari');
        expect(page.status, log).toBe(200);
        expect((await page.json()).subscription.status).toBe('active');
        const raised = await jar.send('/api/billing/toko-sari/invoices', {
            method: 'POST',
            headers: { origin: APP, 'content-type': 'application/json' },
            body: JSON.stringify({ months: 3 }),
        });
        expect((await raised.json()).amount).toBe(450_000);
        // A notice is verified with the platform's key, which Bun does with its own crypto.
        const notice = await fetch(`${APP}/api/sso-sas/events`, {
            method: 'POST',
            headers: { 'content-type': 'application/secevent+jwt' },
            body: await platform.eventToken('sub-sari', 'ping'),
        });
        expect(notice.status).toBe(202);
    });
});

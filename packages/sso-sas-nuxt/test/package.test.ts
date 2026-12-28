import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { beforeAll, describe, expect, it } from 'vitest';

const root = fileURLToPath(new URL('..', import.meta.url));

describe('the built package', () => {
    beforeAll(() => {
        execFileSync('npm', ['run', 'build'], { cwd: root, stdio: 'ignore' });
    });

    // Inside this repository the types come from the source. An application gets these files, and
    // an `any` here silently turns off its type checking.
    it('gives an application real types', () => {
        const runtime = join(root, 'dist/runtime');
        const loose = readdirSync(runtime, { recursive: true, encoding: 'utf8' })
            .filter((file) => file.endsWith('.d.ts'))
            // Registered by name, never imported: their type is Nuxt's own.
            .filter((file) => !/^app\/(middleware|plugins)\//.test(file))
            .filter((file) => /(:|<|\|)\s*any\b/.test(readFileSync(join(runtime, file), 'utf8')));

        expect(loose).toEqual([]);
    });

    it('offers the framework-free core to other servers', () => {
        const run = spawnSync(
            process.execPath,
            [
                '--input-type=module',
                '--eval',
                `import { createSso, loadConfig, memoryStore } from 'sso-sas-nuxt/core';
const config = loadConfig({
    SSO_SAS_URL: 'https://sso.example.com',
    SSO_SAS_CLIENT_ID: 'id',
    SSO_SAS_CLIENT_SECRET: 'secret',
    SSO_SAS_APP_URL: 'https://app.example.com',
    SSO_SAS_SECRET: 'a-secret-only-for-tests-0123456789',
});
const sso = createSso({ config, store: memoryStore(), account: () => undefined });
process.stdout.write(new URL((await sso.beginSignIn()).url).pathname);`,
            ],
            { cwd: root, encoding: 'utf8' },
        );

        expect(run.stderr).toBe('');
        expect(run.stdout).toBe('/oauth/authorize');
    });

    it('lets an application name the types it works with', () => {
        // Inside the package, so `sso-sas-nuxt` resolves the way it does once installed.
        const app = mkdtempSync(join(root, '.types-'));
        try {
            writeFileSync(
                join(app, 'use.ts'),
                `import type { Identity, Invoice, SsoAccount, SsoContext, Subscription, Tenant } from 'sso-sas-nuxt';

export const slugs = (identity: Identity): (string | null)[] => identity.tenants.map((tenant: Tenant) => tenant.slug);
// @ts-expect-error: an id is text, so an \`any\` would let this pass and fail here.
export const wrong: Tenant['id'] = 1;

export const account: SsoAccount = { sync: async (identity) => ({ userId: identity.sub }) };
// @ts-expect-error: sync() answers with a userId.
export const forgetful: SsoAccount = { sync: async () => ({}) };

export const owns = (sso: SsoContext, tenant: string): boolean => sso.isAdmin(tenant) && sso.userId.length > 0;
// @ts-expect-error: can() takes a tenant and a permission.
export const vague = (sso: SsoContext) => sso.can('toko');

export const second = (identity: Identity): boolean => identity.twoFactor;
export const settled = (invoice: Invoice): number | null => invoice.paidAt;
// @ts-expect-error: not a status the platform has, so an \`any\` would let this pass and fail here.
export const paused: Subscription['status'] = 'paused';
`,
            );
            const check = spawnSync(
                'npx',
                ['tsc', '--noEmit', '--strict', '--skipLibCheck', '--target', 'es2022', '--module', 'preserve', '--moduleResolution', 'bundler', join(app, 'use.ts')],
                { cwd: root, encoding: 'utf8' },
            );

            expect(check.stdout).toBe('');
        } finally {
            rmSync(app, { recursive: true, force: true });
        }
    });
});

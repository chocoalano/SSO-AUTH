import { createHash } from 'node:crypto';

import { loadConfig } from '../src/runtime/core/config';
import { createSso, type SsoOptions } from '../src/runtime/core/sso';
import { memoryStore } from '../src/runtime/core/store/memory';
import type { SsoStore } from '../src/runtime/core/store/types';
import type { Identity, SsoAccount, Tenant } from '../src/runtime/core/types';
import { FakePlatform } from '../src/runtime/testing';

/** Where the store keeps a session: under a digest of its id. */
export const grantKey = (session: string | null) =>
    `grant:${createHash('sha256').update(String(session)).digest('base64url')}`;

export function tenant(id: string, role = 'member'): Tenant {
    return { id, slug: id, name: id, role, appRole: 'user', permissions: ['demo.access'] };
}

/** A platform, an application and one clock for both. */
export async function world(env: Record<string, string> = {}, options: Partial<SsoOptions> = {}) {
    let offset = 0;
    const now = () => Date.now() + offset;

    const platform = await FakePlatform.start({ now });
    platform.person('sub-sari', 'Sari Wijaya', 'sari@example.test').grant('sub-sari', [tenant('toko-sari', 'owner')]);

    const config = loadConfig({ ...platform.env(), ...env });
    const memory = memoryStore({ now });
    const written = new Set<string>();
    const store: SsoStore = {
        ...memory,
        set: (key, value, ttl) => (written.add(key), memory.set(key, value, ttl)),
        add: (key, value, ttl) => (written.add(key), memory.add(key, value, ttl)),
    };

    const users = new Map<string, Identity>();
    const hooks: string[] = [];
    const account: SsoAccount = {
        sync: async (identity) => {
            users.set(identity.sub, identity);

            return { userId: `u-${identity.sub}` };
        },
        suspended: async (sub, suspended) => void hooks.push(`suspended:${sub}:${suspended}`),
        deleted: async (sub) => void hooks.push(`deleted:${sub}`),
    };
    const sso = createSso({ config, store, account: () => account, now, logger: { warn() {} }, ...options });

    /** Goes to the platform and comes back with its code, the way a browser does. */
    const signIn = async (sub = 'sub-sari', returnTo?: string): Promise<string> => {
        const { browserId, url } = await sso.beginSignIn(returnTo);
        const state = new URL(url).searchParams.get('state')!;
        const result = await sso.completeSignIn(browserId, {
            code: platform.authorize(sub),
            state,
            iss: platform.url,
        });
        if (!result.sessionId) {
            throw new Error(`sign-in was refused: ${result.redirectTo}`);
        }

        return result.sessionId;
    };

    return {
        platform,
        sso,
        store,
        config,
        account,
        users,
        hooks,
        now,
        signIn,
        travel: (seconds: number) => void (offset += seconds * 1000),
        /** Every key ever written to the store. */
        written: () => [...written],
        /** The keys under a prefix that still hold something. */
        present: async (prefix: string) => {
            const found: string[] = [];
            for (const key of written) {
                if (key.startsWith(prefix) && (await memory.get(key)) !== null) found.push(key);
            }

            return found;
        },
        stop: () => platform.stop(),
    };
}

export type World = Awaited<ReturnType<typeof world>>;

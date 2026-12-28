import { randomUUID } from 'node:crypto';

import { Redis } from 'ioredis';
import { afterAll, afterEach, beforeEach, expect, it } from 'vitest';

import { loadConfig } from '../src/runtime/core/config';
import { createSso, type SsoOptions } from '../src/runtime/core/sso';
import { redisStore } from '../src/runtime/core/store/redis';
import { FakePlatform } from '../src/runtime/testing';

const REDIS = 'redis://127.0.0.1:6379/15';
const PREFIX = `sso_sas_test:${randomUUID()}:`;

let offset = 0;
const now = () => Date.now() + offset;
let platform: FakePlatform;
const closing: (() => Promise<void>)[] = [];

function instance(options: Partial<SsoOptions> = {}) {
    const store = redisStore(REDIS, PREFIX);
    closing.push(() => store.close());

    return createSso({
        config: loadConfig(platform.env()),
        store,
        account: () => ({ sync: async (identity) => ({ userId: identity.sub }) }),
        now,
        ...options,
    });
}

async function signIn(sso: ReturnType<typeof instance>) {
    const { browserId, url } = await sso.beginSignIn();
    const result = await sso.completeSignIn(browserId, {
        code: platform.authorize('sub-sari'),
        state: new URL(url).searchParams.get('state')!,
        iss: platform.url,
    });

    return result.sessionId!;
}

beforeEach(async () => {
    platform = await FakePlatform.start({ now });
    platform.person('sub-sari', 'Sari', 'sari@example.test');
});
afterEach(async () => {
    await Promise.all(closing.splice(0).map((close) => close()));
    await platform.stop();
});
afterAll(async () => {
    const redis = new Redis(REDIS);
    const keys = await redis.keys(`${PREFIX}*`);
    if (keys.length) await redis.del(...keys);
    await redis.quit();
});

it('renews once when two instances check at the same moment', async () => {
    const [a, b] = [instance(), instance()];
    const session = await signIn(a);
    platform.expireAccessTokens();
    offset += 61_000;

    const answers = await Promise.all([a.check(session), b.check(session)]);

    expect(answers.every(Boolean)).toBe(true);
    expect(platform.refreshCalls).toBe(1);
});

it('does not bring back a session signed out during a check', async () => {
    let held = false;
    let reached!: () => void;
    const asking = new Promise<void>((resolve) => (reached = resolve));
    const a = instance({
        fetch: async (input, init) => {
            if (held && String(input).endsWith('/userinfo')) {
                reached();
                await new Promise((resolve) => setTimeout(resolve, 200));
            }

            return fetch(input, init);
        },
    });
    const b = instance();
    const session = await signIn(a);
    offset += 61_000;
    held = true;

    const checking = a.check(session);
    await asking;
    await b.signOut(session);
    await checking;

    expect(await b.check(session)).toBeNull();
});

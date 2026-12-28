import { randomUUID } from 'node:crypto';

import { Redis } from 'ioredis';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';

import { memoryStore } from '../src/runtime/core/store/memory';
import { redisStore } from '../src/runtime/core/store/redis';
import type { SsoStore } from '../src/runtime/core/store/types';

const REDIS = 'redis://127.0.0.1:6379/15';
const PREFIX = `sso_sas_test:${randomUUID()}:`;

let offset = 0;

const stores: { name: string; make: () => SsoStore; pass: (seconds: number) => Promise<void> }[] = [
    {
        name: 'memory',
        make: () => memoryStore({ now: () => Date.now() + offset }),
        pass: async (seconds) => {
            offset += seconds * 1000;
        },
    },
    {
        name: 'redis',
        make: () => redisStore(REDIS, PREFIX),
        pass: (seconds) => new Promise((resolve) => setTimeout(resolve, seconds * 1000 + 100)),
    },
];

afterAll(async () => {
    const redis = new Redis(REDIS);
    const keys = await redis.keys(`${PREFIX}*`);
    if (keys.length) {
        await redis.del(...keys);
    }
    await redis.quit();
});

describe.each(stores)('$name store', ({ make, pass }) => {
    let store: SsoStore;
    const key = () => randomUUID();

    beforeAll(() => {
        store = make();

        return async () => store.close();
    });

    it('returns what was set and nothing for an unknown key', async () => {
        const k = key();
        await store.set(k, 'value', 60);

        expect(await store.get(k)).toBe('value');
        expect(await store.get(key())).toBeNull();
        await store.delete(k);
        expect(await store.get(k)).toBeNull();
    });

    it('adds only once', async () => {
        const k = key();

        expect(await store.add(k, '1', 60)).toBe(true);
        expect(await store.add(k, '2', 60)).toBe(false);
        expect(await store.get(k)).toBe('1');
    });

    it('forgets after the ttl', async () => {
        const k = key();
        await store.set(k, 'value', 1);
        await pass(1);

        expect(await store.get(k)).toBeNull();
        expect(await store.add(k, 'again', 60)).toBe(true);
    });

    it('deletes only the matching value', async () => {
        const k = key();
        await store.set(k, 'mine', 60);

        await store.deleteIf(k, 'theirs');
        expect(await store.get(k)).toBe('mine');
        await store.deleteIf(k, 'mine');
        expect(await store.get(k)).toBeNull();
    });

    it('lets one of twenty concurrent adds win', async () => {
        const k = key();
        const won = await Promise.all(Array.from({ length: 20 }, (_, i) => store.add(k, String(i), 60)));

        expect(won.filter(Boolean)).toHaveLength(1);
    });
});

describe('redis store without a server', () => {
    it('reports it as 503', async () => {
        const store = redisStore('redis://127.0.0.1:1', 'x:');

        const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
        const error = await store.get('k').catch((thrown) => thrown);
        expect(error).toMatchObject({ status: 503, message: 'sso-sas: Redis could not be reached.' });
        // What went wrong is kept for the log, not for the person.
        expect(logged.mock.calls.join()).toContain('max retries');
        logged.mockRestore();
        await store.close();
    });
});

import type { Redis } from 'ioredis';

import { SsoError } from '../types';
import type { SsoStore } from './types';

const DELETE_IF = "if redis.call('get', KEYS[1]) == ARGV[1] then return redis.call('del', KEYS[1]) end return 0";

/** Shared by every instance of an application. Needs the `ioredis` package. */
export function redisStore(url: string, prefix: string): SsoStore {
    let client: Promise<Redis> | undefined;

    const connect = async (): Promise<Redis> => {
        const { Redis } = await import('ioredis');
        const redis = new Redis(url, {
            keyPrefix: prefix,
            maxRetriesPerRequest: 1,
            connectTimeout: 2000,
            commandTimeout: 2000,
        });
        // Each command already rejects. Without a listener ioredis also prints every reconnect.
        redis.on('error', () => {});

        return redis;
    };
    const run = async <T>(command: (redis: Redis) => Promise<T>): Promise<T> => {
        try {
            return await command(await (client ??= connect()));
        } catch (error) {
            // The detail names hosts and limits: it is for the log, not for the person.
            console.error(`sso-sas: Redis could not be reached (${(error as Error).message}).`);
            throw new SsoError(503, 'sso-sas: Redis could not be reached.');
        }
    };

    return {
        get: (key) => run((redis) => redis.get(key)),
        set: (key, value, ttlSeconds) => run(async (redis) => void (await redis.set(key, value, 'EX', ttlSeconds))),
        add: (key, value, ttlSeconds) =>
            run(async (redis) => (await redis.set(key, value, 'EX', ttlSeconds, 'NX')) === 'OK'),
        delete: (key) => run(async (redis) => void (await redis.del(key))),
        deleteIf: (key, value) => run(async (redis) => void (await redis.eval(DELETE_IF, 1, key, value))),
        close: async () => {
            const redis = await client;
            client = undefined;
            if (redis?.status === 'ready') {
                await redis.quit();
            } else {
                redis?.disconnect();
            }
        },
    };
}

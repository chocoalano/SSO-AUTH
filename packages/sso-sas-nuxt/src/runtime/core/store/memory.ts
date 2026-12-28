import type { SsoStore } from './types';

const PRUNE_EVERY = 500;

/** For one process only: a restart signs everyone out. */
export function memoryStore({ now = Date.now }: { now?: () => number } = {}): SsoStore {
    const entries = new Map<string, { value: string; until: number }>();
    let writes = 0;

    const read = (key: string): string | null => {
        const entry = entries.get(key);
        if (entry && entry.until <= now()) {
            entries.delete(key);

            return null;
        }

        return entry?.value ?? null;
    };
    const write = (key: string, value: string, ttlSeconds: number): void => {
        entries.set(key, { value, until: now() + ttlSeconds * 1000 });
        // Keys nobody reads again, such as an abandoned sign-in, would stay for ever.
        if (++writes % PRUNE_EVERY === 0) {
            for (const [other, entry] of entries) {
                if (entry.until <= now()) {
                    entries.delete(other);
                }
            }
        }
    };

    return {
        get: async (key) => read(key),
        set: async (key, value, ttlSeconds) => write(key, value, ttlSeconds),
        add: async (key, value, ttlSeconds) => {
            if (read(key) !== null) {
                return false;
            }
            write(key, value, ttlSeconds);

            return true;
        },
        delete: async (key) => void entries.delete(key),
        deleteIf: async (key, value) => {
            if (read(key) === value) {
                entries.delete(key);
            }
        },
        close: async () => entries.clear(),
    };
}

import { randomId } from './crypto';
import type { SsoStore } from './store/types';
import { SsoError } from './types';

const HELD_SECONDS = 20;
const WAIT_MS = 10_000;

/** One at a time, across every instance that shares the store. */
export async function withLock<T>(store: SsoStore, key: string, run: () => Promise<T>): Promise<T> {
    const owner = randomId();
    const deadline = Date.now() + WAIT_MS;
    while (!(await store.add(key, owner, HELD_SECONDS))) {
        if (Date.now() >= deadline) {
            throw new SsoError(503, 'The sign-in platform is taking too long to answer.');
        }
        await new Promise((resolve) => setTimeout(resolve, 50));
    }

    try {
        return await run();
    } finally {
        // It runs out by itself, so a store that just failed must not hide why `run` did.
        await store.deleteIf(key, owner).catch(() => {});
    }
}

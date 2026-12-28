import type { SsoConfig } from './config';
import { digest, open, seal } from './crypto';
import type { TokenSet } from './platform';
import type { SsoStore } from './store/types';
import type { Session } from './types';

/** What the platform last told us about one sign-in. */
export interface Grant extends Session {
    /** The access and refresh tokens, encrypted. */
    tokens: string;
    expiresAt: number | null;
    checkedAt: number;
    /** The newest `changed` marker this sign-in has caught up with, in milliseconds. */
    synced: number;
}

/** A session this old would have been caught by the platform already. */
const NOTICE_SECONDS = 7 * 24 * 60 * 60;
/** Long enough for a request that left before the new cookie arrived. */
const REPLACED_SECONDS = 60;

// The store holds a digest of each session id, so reading it does not hand out sessions.
const grantKey = (id: string) => `grant:${digest(id)}`;
export const lockOf = (id: string) => `lock:${digest(id)}`;
const replacedKey = (id: string) => `replaced:${digest(id)}`;

export function grantStore(store: SsoStore, config: SsoConfig, now: () => number) {
    const lifetime = config.sessionMinutes * 60;
    // A notice has to outlive every session it is about.
    const notice = Math.max(NOTICE_SECONDS, lifetime);
    const number = async (key: string): Promise<number | null> => {
        const value = await store.get(key);

        return value === null ? null : Number(value);
    };

    return {
        async load(id: string): Promise<Grant | null> {
            const value = await store.get(grantKey(id));

            return value === null ? null : (JSON.parse(value) as Grant);
        },
        save: (id: string, grant: Grant) => store.set(grantKey(id), JSON.stringify(grant), lifetime),
        drop: (id: string) => store.delete(grantKey(id)),
        markReplaced: (id: string) => store.set(replacedKey(id), '1', REPLACED_SECONDS),
        wasReplaced: async (id: string) => (await store.get(replacedKey(id))) !== null,

        sealTokens: (tokens: TokenSet) =>
            seal(config.secret, JSON.stringify({ access: tokens.access, refresh: tokens.refresh })),
        /** `null` when `SSO_SAS_SECRET` changed since they were stored. */
        openTokens(grant: Grant): { access: string; refresh: string | null } | null {
            const opened = open(config.secret, grant.tokens);

            return opened === null ? null : JSON.parse(opened);
        },

        /** Everything signed in as this person before now is over. */
        revoke: (sub: string) => store.set(`revoked:${sub}`, String(Math.floor(now() / 1000)), notice),
        revokedAt: (sub: string) => number(`revoked:${sub}`),
        /** Their account changed: ask the platform again on their next request. */
        markChanged: (sub: string) => store.set(`changed:${sub}`, String(now()), notice),
        changedAt: (sub: string) => number(`changed:${sub}`),
    };
}

export type Grants = ReturnType<typeof grantStore>;

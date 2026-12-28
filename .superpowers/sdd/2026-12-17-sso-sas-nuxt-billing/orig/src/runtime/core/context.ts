import type { SsoConfig } from './config';
import type { Grants } from './grants';
import type { tokenVerifier } from './jwt';
import type { Platform } from './platform';
import type { SsoStore } from './store/types';
import { SsoError, type Identity, type SsoAccount } from './types';

/** What every part of the core works with. */
export interface Context {
    config: SsoConfig;
    store: SsoStore;
    grants: Grants;
    platform: Platform;
    verify: ReturnType<typeof tokenVerifier>;
    account: () => SsoAccount | undefined;
    now: () => number;
    logger: Pick<Console, 'warn'>;
}

export function accountOf(context: Context): SsoAccount {
    const account = context.account();
    if (!account) {
        throw new SsoError(500, 'Call defineSsoAccount() in server/plugins/sso.ts before anyone signs in.');
    }

    return account;
}

export async function syncAccount(context: Context, identity: Identity): Promise<string> {
    const userId = (await accountOf(context).sync(identity))?.userId;
    if (typeof userId !== 'string' || !userId) {
        throw new SsoError(500, 'sync() must return { userId } as a non-empty string.');
    }

    return userId;
}

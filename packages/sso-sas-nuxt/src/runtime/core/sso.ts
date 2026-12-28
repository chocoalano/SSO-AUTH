import { billingClient, type SsoBilling } from './billing';
import type { SsoConfig } from './config';
import type { Context } from './context';
import { isId } from './crypto';
import { grantStore } from './grants';
import { tokenVerifier } from './jwt';
import { receive, type NoticeResult } from './notices';
import { platformClient } from './platform';
import { beginSignIn, completeSignIn, signOut, type SignInResult } from './sign-in';
import { accessToken, check } from './standing';
import type { SsoStore } from './store/types';
import type { Session, SsoAccount } from './types';

export interface SsoOptions {
    config: SsoConfig;
    store: SsoStore;
    /** Read when needed, so an application may register it after the server started. */
    account: () => SsoAccount | undefined;
    now?: () => number;
    fetch?: typeof fetch;
    timeoutMs?: number;
    logger?: Pick<Console, 'warn'>;
}

/** Everything works with session ids. Cookies and requests are the adapter's business. */
export interface Sso {
    config: SsoConfig;
    beginSignIn(returnTo?: unknown): Promise<{ browserId: string; state: string; url: string }>;
    completeSignIn(
        browserId: string | undefined,
        query: Record<string, string | undefined>,
        previousSessionId?: string,
    ): Promise<SignInResult>;
    signOut(sessionId: string | undefined): Promise<string>;
    /** Whether a newer sign-in took its place a moment ago. Its cookie name now holds the new one. */
    wasReplaced(sessionId: string): Promise<boolean>;
    /** `null` when they have to sign in again. Throws a 503 when that cannot be found out. */
    check(sessionId: string | undefined): Promise<Session | null>;
    /** A credential for calling the platform: keep it on the server. */
    accessToken(sessionId: string | undefined): Promise<string | null>;
    backchannelLogout(token: string | undefined): Promise<NoticeResult>;
    event(token: string | undefined): Promise<NoticeResult>;
    billing: SsoBilling;
}

export function createSso({
    config,
    store,
    account,
    now = Date.now,
    fetch = globalThis.fetch,
    timeoutMs = 5000,
    logger = console,
}: SsoOptions): Sso {
    const context: Context = {
        config,
        store,
        grants: grantStore(store, config, now),
        platform: platformClient({ config, fetch, timeoutMs, now, logger }),
        verify: tokenVerifier({ config, fetch, timeoutMs, now, logger }),
        account,
        now,
        logger,
    };

    return {
        config,
        beginSignIn: (returnTo) => beginSignIn(context, returnTo),
        completeSignIn: (browserId, query, previous) => completeSignIn(context, browserId, query, previous),
        signOut: (sessionId) => signOut(context, sessionId),
        wasReplaced: async (sessionId) => isId(sessionId) && context.grants.wasReplaced(sessionId),
        check: (sessionId) => check(context, sessionId),
        accessToken: (sessionId) => accessToken(context, sessionId),
        backchannelLogout: (token) => receive(context, token, 200),
        event: (token) => receive(context, token, 202),
        billing: billingClient(context, { fetch, timeoutMs }),
    };
}

import { appLink, type SsoConfig } from './config';
import { syncAccount, type Context } from './context';
import { challengeOf, isId, randomId } from './crypto';
import { lockOf } from './grants';
import { withLock } from './lock';
import { safeReturnTo } from './origin';

const PENDING_SECONDS = 600;

export interface SignInResult {
    /** `null` when nobody was signed in. */
    sessionId: string | null;
    redirectTo: string;
}

export const callbackOf = ({ config }: Pick<Context, 'config'>) => appLink(config, '/auth/sso-sas/callback');

/** `browserId` belongs to this sign-in only: keep it under a name made from `state`. */
export async function beginSignIn(context: Context, returnTo?: unknown) {
    const browser = randomId();
    const state = randomId();
    const verifier = randomId();
    await context.store.set(
        `login:${browser}:${state}`,
        JSON.stringify({ verifier, returnTo: safeReturnTo(returnTo) }),
        PENDING_SECONDS,
    );

    const url = new URL(`${context.config.url}/oauth/authorize`);
    url.search = new URLSearchParams({
        response_type: 'code',
        client_id: context.config.clientId,
        redirect_uri: callbackOf(context),
        state,
        code_challenge: challengeOf(verifier),
        code_challenge_method: 'S256',
        scope: 'openid profile email',
    }).toString();

    return { browserId: browser, state, url: url.toString() };
}

export async function completeSignIn(
    context: Context,
    browserId: string | undefined,
    query: Record<string, string | undefined>,
    previousSessionId?: string,
): Promise<SignInResult> {
    if (query.error !== undefined) {
        return refused(context, /^[a-z_]{1,64}$/.test(query.error) ? query.error : 'error');
    }
    const { code, state } = query;
    if (!isId(browserId) || !isId(state) || !code) {
        return refused(context, 'invalid_state');
    }
    const key = `login:${browserId}:${state}`;
    const pending = await context.store.get(key);
    // A second callback with the same state finds it taken.
    if (pending === null || !(await context.store.add(`used:${browserId}:${state}`, '1', PENDING_SECONDS))) {
        return refused(context, 'invalid_state');
    }
    await context.store.delete(key);
    if (query.iss?.replace(/\/+$/, '') !== context.config.url) {
        return refused(context, 'invalid_issuer');
    }

    const { verifier, returnTo } = JSON.parse(pending) as { verifier: string; returnTo: string | null };
    // Taken before asking, so a change announced from now on is newer than what we heard.
    const synced = context.now();
    const tokens = await context.platform.exchange(code, verifier, callbackOf(context));
    const claims = tokens && (await context.platform.userinfo(tokens.access));
    if (!tokens || !claims) {
        return refused(context, 'invalid_grant');
    }

    const userId = await syncAccount(context, claims);

    const sessionId = randomId();
    const now = Math.floor(context.now() / 1000);
    await context.grants.save(sessionId, {
        ...claims,
        userId,
        signedInAt: now,
        tokens: context.grants.sealTokens(tokens),
        expiresAt: tokens.expiresAt,
        checkedAt: now,
        synced,
    });
    if (isId(previousSessionId)) {
        await replace(context, previousSessionId);
    }

    return { sessionId, redirectTo: destination(context.config, returnTo) };
}

async function replace(context: Context, sessionId: string): Promise<void> {
    // Marked first, so the cookie of a request still carrying the old id is left alone.
    await context.grants.markReplaced(sessionId);
    // Under the lock, so a check that is running cannot write it back; dropped even if it never frees.
    const drop = () => context.grants.drop(sessionId);
    await withLock(context.store, lockOf(sessionId), drop).catch(drop);
}

/** The address to send them to: ASCII, as a `Location` header takes, and never outside the application. */
function destination(config: SsoConfig, returnTo: string | null): string {
    const home = new URL(appLink(config, config.home)).href;
    if (returnTo === null) {
        return home;
    }
    const target = new URL(appLink(config, returnTo));

    // `..` in the path would otherwise climb out of a sub-path.
    return target.pathname.startsWith(new URL(appLink(config, '/')).pathname) ? target.href : home;
}

/** Ends the session here and returns the platform's sign-out address, which brings them back. */
export async function signOut(context: Context, sessionId: string | undefined): Promise<string> {
    if (isId(sessionId)) {
        // Under the lock, so a check that is running cannot write the session back.
        await withLock(context.store, lockOf(sessionId), () => context.grants.drop(sessionId));
    }

    const url = new URL(`${context.config.url}/oauth/logout`);
    url.search = new URLSearchParams({
        client_id: context.config.clientId,
        post_logout_redirect_uri: appLink(context.config, context.config.logoutRedirect),
    }).toString();

    return url.toString();
}

function refused(context: Context, reason: string): SignInResult {
    const url = new URL(appLink(context.config, context.config.logoutRedirect));
    url.searchParams.set('sso_error', reason);

    return { sessionId: null, redirectTo: url.toString() };
}

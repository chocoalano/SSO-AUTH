import { syncAccount, type Context } from './context';
import { isId } from './crypto';
import { lockOf, type Grant } from './grants';
import { withLock } from './lock';
import type { Session } from './types';

/** The person behind a session, if they still stand: not signed out everywhere, and still let in. */
export async function check(context: Context, sessionId: string | undefined): Promise<Session | null> {
    if (!isId(sessionId)) {
        return null;
    }
    const grant = await standing(context, sessionId);
    if (!grant || !(await isDue(context, grant))) {
        return grant && sessionOf(grant);
    }

    // One request at a time asks the platform about a session: each refresh token works once,
    // and the others then find the answer waiting.
    return withLock(context.store, lockOf(sessionId), () => ask(context, sessionId));
}

/** The access token of the session, renewed first if it is about to run out. */
export async function accessToken(context: Context, sessionId: string | undefined): Promise<string | null> {
    if (!isId(sessionId) || !(await check(context, sessionId))) {
        return null;
    }

    return withLock(context.store, lockOf(sessionId), async () => {
        const grant = await standing(context, sessionId);
        if (!grant) {
            return null;
        }
        const soon = seconds(context) + 60;
        if (grant.expiresAt !== null && grant.expiresAt <= soon && !(await renew(context, sessionId, grant))) {
            return end(context, sessionId);
        }

        return context.grants.openTokens(grant)?.access ?? end(context, sessionId);
    });
}

const seconds = (context: Context) => Math.floor(context.now() / 1000);

/** The stored sign-in, unless it is gone or the person was signed out since. */
async function standing(context: Context, sessionId: string): Promise<Grant | null> {
    const grant = await context.grants.load(sessionId);
    if (!grant) {
        return null;
    }
    const revoked = await context.grants.revokedAt(grant.sub);

    return revoked !== null && grant.signedInAt <= revoked ? end(context, sessionId) : grant;
}

async function end(context: Context, sessionId: string): Promise<null> {
    await context.grants.drop(sessionId);

    return null;
}

async function isDue(context: Context, grant: Grant): Promise<boolean> {
    if (seconds(context) - grant.checkedAt >= context.config.checkSeconds) {
        return true;
    }

    return ((await context.grants.changedAt(grant.sub)) ?? 0) > grant.synced;
}

async function ask(context: Context, sessionId: string): Promise<Session | null> {
    const grant = await standing(context, sessionId);
    if (!grant || !(await isDue(context, grant))) {
        return grant && sessionOf(grant);
    }
    const now = seconds(context);
    const changed = (await context.grants.changedAt(grant.sub)) ?? 0;

    const stale = grant.expiresAt !== null && grant.expiresAt <= now + 5;
    if (stale && !(await renew(context, sessionId, grant))) {
        return end(context, sessionId);
    }
    let access = context.grants.openTokens(grant)?.access;
    if (access === undefined) {
        return end(context, sessionId);
    }
    let claims = await context.platform.userinfo(access);
    // Whatever the lifetime said, the platform no longer takes this token.
    if (!claims && (await renew(context, sessionId, grant))) {
        access = context.grants.openTokens(grant)!.access;
        claims = await context.platform.userinfo(access);
    }
    if (!claims || claims.sub !== grant.sub) {
        return end(context, sessionId);
    }

    const { name, email, emailVerified, twoFactor, tenants } = claims;
    Object.assign(grant, { name, email, emailVerified, twoFactor, tenants, checkedAt: now });
    if (changed > grant.synced) {
        grant.userId = await syncAccount(context, claims);
        grant.synced = changed;
    }
    await context.grants.save(sessionId, grant);

    return sessionOf(grant);
}

/**
 * New tokens for the refresh token, saved at once: it can be used only one time. `false` when the
 * platform refuses, or the stored tokens cannot be read any more.
 */
async function renew(context: Context, sessionId: string, grant: Grant): Promise<boolean> {
    const refresh = context.grants.openTokens(grant)?.refresh;
    if (!refresh) {
        return false;
    }
    const tokens = await context.platform.refresh(refresh);
    if (!tokens) {
        return false;
    }
    grant.tokens = context.grants.sealTokens(tokens);
    grant.expiresAt = tokens.expiresAt;
    await keep(context, sessionId, grant);

    return true;
}

/** Tried again: the refresh token just used is spent, and presenting it again ends everything. */
async function keep(context: Context, sessionId: string, grant: Grant): Promise<void> {
    for (const wait of [100, 300]) {
        try {
            return await context.grants.save(sessionId, grant);
        } catch {
            await new Promise((resolve) => setTimeout(resolve, wait));
        }
    }
    await context.grants.save(sessionId, grant);
}

function sessionOf(grant: Grant): Session {
    const { sub, userId, name, email, emailVerified, tenants, signedInAt } = grant;
    // A session stored before this was kept says nothing, which is not a yes.
    const twoFactor = grant.twoFactor === true;

    return { sub, userId, name, email, emailVerified, twoFactor, tenants, signedInAt };
}

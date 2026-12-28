import { accountOf, type Context } from './context';

const LOGOUT = 'http://schemas.openid.net/event/backchannel-logout';

export type NoticeResult =
    | { status: 200 | 202 }
    | { status: 400; body: { err: 'invalid_request'; description: string } };

/** A logout token or a security event token (RFC 8935) the platform pushed. */
export async function receive(context: Context, token: string | undefined, ok: 200 | 202): Promise<NoticeResult> {
    if (!token) {
        return refused('The request carries no token.');
    }
    const claims = await context.verify(token);
    if (!claims) {
        return refused('The token is not one the platform signed for this application.');
    }
    const { sub, jti, events } = claims;
    if (typeof sub !== 'string' || typeof jti !== 'string' || typeof events !== 'object' || !events) {
        return refused('The token lacks a subject, an id, or events.');
    }

    // The same token sent twice, by someone replaying it, changes things once.
    if (await context.store.add(`seen:${jti}`, '1', 24 * 60 * 60)) {
        for (const [name, details] of Object.entries(events)) {
            await apply(context, name, sub, details);
        }
    }

    return { status: ok };
}

async function apply(context: Context, event: string, sub: string, details: any): Promise<void> {
    const { grants } = context;

    switch (kind(event)) {
        case 'backchannel-logout':
            return grants.revoke(sub);
        case 'account-updated':
            return grants.markChanged(sub);
        case 'account-suspended':
            await grants.revoke(sub);

            return accountOf(context).suspended?.(sub, true);
        case 'account-restored':
            return accountOf(context).suspended?.(sub, false);
        case 'account-deleted':
            await grants.revoke(sub);

            return accountOf(context).deleted?.(sub);
        case 'access-changed':
            // The platform's answer to userinfo is the whole truth: ask it, rather than trust a half-told list.
            return Array.isArray(details?.tenants) && details.tenants.length === 0
                ? grants.revoke(sub)
                : grants.markChanged(sub);
        // `ping` and anything newer than this package.
    }
}

/** `urn:<platform>:event:account-updated` is `account-updated`, whatever the platform is called. */
function kind(event: string): string {
    return event === LOGOUT ? 'backchannel-logout' : (event.split(':event:')[1] ?? '');
}

function refused(description: string): NoticeResult {
    return { status: 400, body: { err: 'invalid_request', description } };
}

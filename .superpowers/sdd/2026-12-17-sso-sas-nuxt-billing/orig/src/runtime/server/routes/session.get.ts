import { defineEventHandler, setHeader } from 'h3';

import type { SessionResponse } from '../../core/types';
import { readSession } from '../utils/sso';

/** What the pages may know about the person signed in. No tokens. */
export default defineEventHandler(async (event): Promise<SessionResponse> => {
    setHeader(event, 'cache-control', 'no-store');
    const session = await readSession(event);
    if (!session) {
        return { loggedIn: false, user: null, tenants: [] };
    }
    const { sub, userId, name, email, tenants } = session;

    return { loggedIn: true, user: { sub, userId, name, email }, tenants };
});

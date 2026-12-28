import { defineEventHandler, deleteCookie, getCookie, getQuery, sendRedirect, setHeader } from 'h3';

import { isId } from '../../core/crypto';

import { cookiesOf, httpError, useSsoServer, writeSessionCookie } from '../utils/sso';

/** Where the platform sends them back. */
export default defineEventHandler(async (event) => {
    const sso = useSsoServer();
    const cookies = cookiesOf(sso.config);
    const query = Object.fromEntries(
        Object.entries(getQuery(event)).filter((entry): entry is [string, string] => typeof entry[1] === 'string'),
    );
    const login = isId(query.state) ? cookies.login(query.state) : null;
    const { sessionId, redirectTo } = await sso
        .completeSignIn(login ? getCookie(event, login) : undefined, query, getCookie(event, cookies.session))
        .catch(httpError);
    if (login) {
        deleteCookie(event, login, cookies.loginOptions);
    }
    if (sessionId) {
        writeSessionCookie(event, sessionId);
    }
    setHeader(event, 'cache-control', 'no-store');

    return sendRedirect(event, redirectTo, 302);
});

import { defineEventHandler, deleteCookie, getQuery, parseCookies, sendRedirect, setCookie, setHeader } from 'h3';

import { cookiesOf, httpError, useSsoServer } from '../utils/sso';

const MAX_PENDING = 10;

/** Sends the person to the platform to sign in. */
export default defineEventHandler(async (event) => {
    const sso = useSsoServer();
    const cookies = cookiesOf(sso.config);
    const { browserId, state, url } = await sso.beginSignIn(getQuery(event).returnTo).catch(httpError);
    // Abandoned sign-ins must not fill the request headers until the server refuses them.
    const pending = Object.keys(parseCookies(event)).filter((name) => name.startsWith(cookies.pending));
    if (pending.length >= MAX_PENDING) {
        for (const name of pending) deleteCookie(event, name, cookies.loginOptions);
    }
    setCookie(event, cookies.login(state), browserId, { ...cookies.loginOptions, maxAge: 600 });
    setHeader(event, 'cache-control', 'no-store');

    return sendRedirect(event, url, 302);
});

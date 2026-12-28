import { createError, defineEventHandler, deleteCookie, getCookie, sendRedirect } from 'h3';

import { cookiesOf, httpError, isOwnOrigin, useSsoServer } from '../utils/sso';

/** Signs out here, then at the platform, which brings them back. */
export default defineEventHandler(async (event) => {
    const sso = useSsoServer();
    if (!isOwnOrigin(event, sso)) {
        throw createError({ statusCode: 403, message: 'Cross-origin request refused.' });
    }
    const cookies = cookiesOf(sso.config);
    const url = await sso.signOut(getCookie(event, cookies.session)).catch(httpError);
    deleteCookie(event, cookies.session, cookies.options);

    return sendRedirect(event, url, 302);
});

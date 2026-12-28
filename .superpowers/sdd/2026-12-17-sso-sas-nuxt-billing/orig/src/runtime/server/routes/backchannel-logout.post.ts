import { defineEventHandler, readRawBody } from 'h3';

import { answer } from '../utils/notice';
import { httpError, useSsoServer } from '../utils/sso';

/** The platform says someone signed out, as OpenID Connect Back-Channel Logout describes. */
export default defineEventHandler(async (event) => {
    const token = new URLSearchParams((await readRawBody(event)) ?? '').get('logout_token');

    return answer(event, await useSsoServer().backchannelLogout(token ?? undefined).catch(httpError));
});

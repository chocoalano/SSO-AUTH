import { defineEventHandler, readRawBody } from 'h3';

import { answer } from '../utils/notice';
import { httpError, useSsoServer } from '../utils/sso';

/** The platform says something changed about an account, as a Security Event Token (RFC 8935). */
export default defineEventHandler(async (event) => {
    const token = (await readRawBody(event))?.trim();

    return answer(event, await useSsoServer().event(token).catch(httpError));
});

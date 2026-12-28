import { setResponseStatus, type H3Event } from 'h3';

import type { NoticeResult } from '../../core/notices';

export function answer(event: H3Event, result: NoticeResult) {
    setResponseStatus(event, result.status);

    return result.status === 400 ? result.body : '';
}

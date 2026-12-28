import { defineEventHandler, sendRedirect } from 'h3';

import { appLink } from '../../core/config';
import { useSsoServer } from '../utils/sso';

export default defineEventHandler((event) => {
    const { config } = useSsoServer();

    return sendRedirect(event, appLink(config, config.home), 302);
});

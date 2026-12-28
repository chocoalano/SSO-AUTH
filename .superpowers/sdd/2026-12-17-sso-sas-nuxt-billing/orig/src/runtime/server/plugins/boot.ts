import { defineNitroPlugin } from 'nitropack/runtime';

import { useSsoServer } from '../utils/sso';

// A missing or unsafe setting stops the server at start, not at the first sign-in.
export default defineNitroPlugin(() => {
    if (!import.meta.prerender) {
        useSsoServer();
    }
});

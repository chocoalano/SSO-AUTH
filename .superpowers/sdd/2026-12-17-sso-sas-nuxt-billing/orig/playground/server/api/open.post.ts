import { defineHandler } from 'nuxt/server';

// The portable handler, to show the utilities take its event too.
export default defineHandler(async (event) => {
    const sso = await requireSso(event, { crossOrigin: true });

    return { sub: sso.sub };
});

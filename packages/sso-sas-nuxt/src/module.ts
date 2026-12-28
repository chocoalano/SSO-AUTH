import {
    addImports,
    addPlugin,
    addRouteMiddleware,
    addServerHandler,
    addServerImports,
    addServerPlugin,
    createResolver,
    defineNuxtModule,
} from '@nuxt/kit';
import { defu } from 'defu';

export type { BillingMonths, Invoice, Quota, Subscription } from './runtime/core/billing';
export type { Identity, SsoAccount, SsoContext, Tenant } from './runtime/core/types';

/** The same settings as `SSO_SAS_*`, to override them with `runtimeConfig.ssoSas` or `NUXT_SSO_SAS_*`. */
const SETTINGS = {
    url: '',
    clientId: '',
    clientSecret: '',
    appUrl: '',
    secret: '',
    redisUrl: '',
    checkSeconds: '',
    sessionMinutes: '',
    home: '',
    logoutRedirect: '',
    allowLanHttp: '',
    plainHttp: '',
};

const ROUTES = [
    ['get', '/auth/sso-sas/redirect', 'redirect.get'],
    ['get', '/auth/sso-sas/callback', 'callback.get'],
    ['get', '/auth/sso-sas/home', 'home.get'],
    ['get', '/auth/sso-sas/session', 'session.get'],
    ['post', '/auth/sso-sas/logout', 'logout.post'],
    ['post', '/api/sso-sas/backchannel-logout', 'backchannel-logout.post'],
    ['post', '/api/sso-sas/events', 'events.post'],
] as const;

export default defineNuxtModule({
    meta: { name: 'sso-sas-nuxt', configKey: 'ssoSas', compatibility: { nuxt: '>=4.7.0' } },
    setup(_, nuxt) {
        const { resolve } = createResolver(import.meta.url);

        nuxt.options.runtimeConfig.ssoSas = defu(
            nuxt.options.runtimeConfig.ssoSas as Partial<typeof SETTINGS>,
            SETTINGS,
        );

        // One copy, so what `defineSsoAccount` registers is what the routes read.
        const inline = ((nuxt.options.nitro.externals ??= {}).inline ??= []);
        inline.push(resolve('./runtime'));

        for (const [method, route, file] of ROUTES) {
            addServerHandler({ method, route, handler: resolve(`./runtime/server/routes/${file}`) });
        }
        nuxt.options.build.transpile.push(resolve('./runtime'));
        addImports({ name: 'useSso', from: resolve('./runtime/app/composables/useSso') });
        addRouteMiddleware({ name: 'sso', path: resolve('./runtime/app/middleware/sso') });
        addPlugin(resolve('./runtime/app/plugins/sso'));
        addServerPlugin(resolve('./runtime/server/plugins/boot'));
        const utilities = {
            sso: ['defineSsoAccount', 'requireSso', 'getSso', 'getSsoAccessToken'],
            billing: ['useSsoBilling', 'getSsoSubscription'],
        };
        addServerImports(
            Object.entries(utilities).flatMap(([file, names]) =>
                names.map((name) => ({ name, from: resolve(`./runtime/server/utils/${file}`) })),
            ),
        );
    },
});

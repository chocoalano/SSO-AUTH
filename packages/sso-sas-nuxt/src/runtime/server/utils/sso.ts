import { createError, deleteCookie, getCookie, getHeader, getMethod, setCookie, type H3Event } from 'h3';
import { useRuntimeConfig } from 'nitropack/runtime';
import type { RequestEvent } from 'nuxt/server';

import { loadConfig, type SsoConfig } from '../../core/config';
import { isAllowedOrigin } from '../../core/origin';
import { callbackOf } from '../../core/sign-in';
import { createSso, type Sso } from '../../core/sso';
import { memoryStore } from '../../core/store/memory';
import { redisStore } from '../../core/store/redis';
import { contextOf, SsoError, type Session, type SsoAccount, type SsoContext } from '../../core/types';

/** Either kind of handler: `defineEventHandler` or `defineHandler` from `nuxt/server`. */
export type SsoEvent = H3Event | RequestEvent;

export interface SsoRequestOptions {
    /** Accept `POST` and friends from other sites. They arrive with the person's cookie. */
    crossOrigin?: boolean;
}

let account: SsoAccount | undefined;
let instance: Sso | undefined;

/** Connects the platform's sign-in to your own user data. Call it from a server plugin. */
export function defineSsoAccount(hooks: SsoAccount): void {
    account = hooks;
}

export function useSsoServer(): Sso {
    if (!instance) {
        const config = loadConfig(process.env, useRuntimeConfig().ssoSas);
        if (!config.redisUrl && !import.meta.dev) {
            console.warn('sso-sas: sessions are kept in memory. Set SSO_SAS_REDIS_URL to run more than one instance.');
        }
        const store = config.redisUrl ? redisStore(config.redisUrl, `sso_sas:${config.clientId}:`) : memoryStore();
        instance = createSso({ config, store, account: () => account });
    }

    return instance;
}

/** Cookies on `localhost` are shared by every port, so each client needs its own names. */
export function cookiesOf(config: SsoConfig) {
    const secure = config.appUrl.startsWith('https://');
    // `__Host-` keeps a neighbouring subdomain from planting a cookie. Browsers allow it on https only.
    const session = `${secure ? '__Host-' : ''}sso_sas_${config.clientId.replace(/[^\w-]/g, '').slice(0, 8)}`;
    const options = { httpOnly: true, sameSite: 'lax' as const, secure, path: '/' };
    const pending = `${session}_login_`;

    return {
        session,
        options,
        /** One cookie per pending sign-in, and the start of all their names. */
        pending,
        login: (state: string) => `${pending}${state.slice(0, 16)}`,
        // `__Host-` needs `Path=/`. Without it, a pending sign-in is sent to the callback only.
        loginOptions: secure ? options : { ...options, path: new URL(callbackOf({ config })).pathname },
    };
}

export function isOwnOrigin(event: SsoEvent, sso: Sso): boolean {
    const request = event as H3Event;

    return isAllowedOrigin(
        getMethod(request),
        { origin: getHeader(request, 'origin'), secFetchSite: getHeader(request, 'sec-fetch-site') },
        sso.config.appUrl,
    );
}

export function httpError(error: unknown): never {
    if (error instanceof SsoError) {
        const data = { code: error.code, fields: error.fields };
        throw createError({ statusCode: error.status, message: error.message, data });
    }
    throw error;
}

/** The session of this request's cookie, forgetting a cookie that no longer opens one. */
export async function readSession(event: SsoEvent): Promise<Session | null> {
    const request = event as H3Event;
    const sso = useSsoServer();
    const cookies = cookiesOf(sso.config);
    const id = getCookie(request, cookies.session);
    const session = await sso.check(id).catch(httpError);
    // A replaced session's cookie name already holds the new one.
    if (!session && id && !(await sso.wasReplaced(id).catch(httpError))) {
        deleteCookie(request, cookies.session, cookies.options);
    }

    return session;
}

/** Who is signed in, or `null`. Still throws a 503 when the platform cannot be asked. */
export async function getSso(event: SsoEvent, options: SsoRequestOptions = {}): Promise<SsoContext | null> {
    if (!options.crossOrigin && !isOwnOrigin(event, useSsoServer())) {
        return null;
    }
    const session = await readSession(event);

    return session && contextOf(session);
}

/** Who is signed in. Protect every handler that serves or changes their data with this. */
export async function requireSso(event: SsoEvent, options: SsoRequestOptions = {}): Promise<SsoContext> {
    if (!options.crossOrigin && !isOwnOrigin(event, useSsoServer())) {
        throw createError({ statusCode: 403, message: 'Cross-origin request refused.' });
    }
    const session = await readSession(event);
    if (!session) {
        throw createError({ statusCode: 401, message: 'Sign in first.' });
    }

    return contextOf(session);
}

/** The person's access token, for calling the platform from the server. Never send it to a browser. */
export async function getSsoAccessToken(event: SsoEvent, options: SsoRequestOptions = {}): Promise<string | null> {
    const sso = useSsoServer();
    if (!options.crossOrigin && !isOwnOrigin(event, sso)) {
        return null;
    }

    return sso.accessToken(getCookie(event as H3Event, cookiesOf(sso.config).session)).catch(httpError);
}

export function writeSessionCookie(event: H3Event, sessionId: string): void {
    const cookies = cookiesOf(useSsoServer().config);
    setCookie(event, cookies.session, sessionId, cookies.options);
}

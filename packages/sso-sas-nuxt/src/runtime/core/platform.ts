import type { SsoConfig } from './config';
import { SsoError, type Tenant } from './types';

export interface TokenSet {
    access: string;
    refresh: string | null;
    /** Seconds since the epoch. */
    expiresAt: number | null;
}

export interface Claims {
    sub: string;
    name: string | null;
    email: string | null;
    emailVerified: boolean;
    twoFactor: boolean;
    tenants: Tenant[];
}

export interface PlatformOptions {
    config: SsoConfig;
    fetch: typeof fetch;
    timeoutMs: number;
    now: () => number;
    logger: Pick<Console, 'warn'>;
}

export const unreachable = () => new SsoError(503, 'The sign-in platform could not be reached.');

/** What this application asks of the platform. Anything that is not a clear answer is a 503. */
export function platformClient({ config, fetch, timeoutMs, now, logger }: PlatformOptions) {
    const call = async (path: string, init: RequestInit): Promise<{ status: number; body: any }> => {
        try {
            const response = await fetch(`${config.url}${path}`, {
                ...init,
                headers: { accept: 'application/json', ...(init.headers as Record<string, string>) },
                redirect: 'manual',
                signal: AbortSignal.timeout(timeoutMs),
            });
            const body = await response.json().catch(() => null);

            return { status: response.status, body };
        } catch {
            throw unreachable();
        }
    };

    /** `null` when the platform refuses the grant, which means the person has to sign in again. */
    const token = async (form: Record<string, string>): Promise<TokenSet | null> => {
        const { status, body } = await call('/api/oauth/token', {
            method: 'POST',
            body: new URLSearchParams({
                ...form,
                client_id: config.clientId,
                client_secret: config.clientSecret,
            }),
        });
        if (status === 200 && typeof body?.access_token === 'string') {
            return {
                access: body.access_token,
                refresh: typeof body.refresh_token === 'string' ? body.refresh_token : null,
                expiresAt: Number.isInteger(body.expires_in) ? Math.floor(now() / 1000) + body.expires_in : null,
            };
        }
        // Only the platform's own refusal ends a session: a proxy in between answers 4xx too.
        if (status === 400 && body?.error === 'invalid_grant') {
            return null;
        }
        if (body?.error === 'invalid_client') {
            logger.warn('sso-sas: the platform does not accept SSO_SAS_CLIENT_ID and SSO_SAS_CLIENT_SECRET.');
        }

        throw unreachable();
    };

    return {
        exchange: (code: string, verifier: string, redirectUri: string) =>
            token({ grant_type: 'authorization_code', code, code_verifier: verifier, redirect_uri: redirectUri }),

        refresh: (refreshToken: string) => token({ grant_type: 'refresh_token', refresh_token: refreshToken }),

        /** `null` when the platform no longer accepts the access token. */
        async userinfo(access: string): Promise<Claims | null> {
            const { status, body } = await call('/api/oauth/userinfo', {
                headers: { authorization: `Bearer ${access}` },
            });
            if ((status === 401 || status === 403) && body?.error === 'invalid_token') {
                return null;
            }
            if (status !== 200 || typeof body?.sub !== 'string') {
                throw unreachable();
            }

            return {
                sub: body.sub,
                name: text(body.name),
                email: text(body.email),
                emailVerified: body.email_verified === true,
                twoFactor: body.two_factor === true,
                tenants: tenantsIn(body.tenants),
            };
        },
    };
}

export type Platform = ReturnType<typeof platformClient>;

const text = (value: unknown): string | null => (typeof value === 'string' ? value : null);

/** Only an application tied to the catalogue is sent any. One that cannot be read grants nothing. */
function tenantsIn(value: unknown): Tenant[] {
    if (!Array.isArray(value)) {
        return [];
    }

    return value
        .filter((entry) => typeof entry?.id === 'string' && typeof entry?.role === 'string')
        .map((entry) => ({
            id: entry.id,
            slug: text(entry.slug),
            name: text(entry.name),
            role: entry.role,
            appRole: text(entry.app_role),
            permissions: Array.isArray(entry.permissions)
                ? entry.permissions.filter((permission: unknown) => typeof permission === 'string')
                : [],
        }));
}

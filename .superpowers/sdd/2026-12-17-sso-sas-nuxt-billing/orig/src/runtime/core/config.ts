export interface SsoConfig {
    url: string;
    clientId: string;
    clientSecret: string;
    appUrl: string;
    secret: string;
    redisUrl: string | null;
    checkSeconds: number;
    sessionMinutes: number;
    home: string;
    logoutRedirect: string;
}

const NAMES: Record<keyof SsoConfig, string> = {
    url: 'SSO_SAS_URL',
    clientId: 'SSO_SAS_CLIENT_ID',
    clientSecret: 'SSO_SAS_CLIENT_SECRET',
    appUrl: 'SSO_SAS_APP_URL',
    secret: 'SSO_SAS_SECRET',
    redisUrl: 'SSO_SAS_REDIS_URL',
    checkSeconds: 'SSO_SAS_CHECK_SECONDS',
    sessionMinutes: 'SSO_SAS_SESSION_MINUTES',
    home: 'SSO_SAS_HOME',
    logoutRedirect: 'SSO_SAS_LOGOUT_REDIRECT',
};

const LOCAL_HOSTS = ['localhost', '127.0.0.1'];

/** The settings, from the environment or from `runtimeConfig.ssoSas`, which wins. */
export function loadConfig(
    env: Record<string, string | undefined>,
    overrides: Record<string, unknown> = {},
): SsoConfig {
    const read = (key: keyof SsoConfig): string => {
        // `NUXT_*` values arrive converted: a secret made of digits is a number here.
        const override = overrides[key];

        return override === undefined || override === null || override === ''
            ? (env[NAMES[key]] ?? '')
            : String(override);
    };
    const required = (key: keyof SsoConfig): string => {
        const value = read(key);
        if (!value) {
            throw new Error(`sso-sas: ${NAMES[key]} is required.`);
        }

        return value;
    };
    const whole = (key: keyof SsoConfig, fallback: number): number => {
        const value = read(key);
        if (value && !/^\d+$/.test(value)) {
            throw new Error(`sso-sas: ${NAMES[key]} must be a whole number.`);
        }

        return value ? Number(value) : fallback;
    };

    const url = address(required('url'), NAMES.url);
    if (url.protocol !== 'https:' && !(url.protocol === 'http:' && LOCAL_HOSTS.includes(url.hostname))) {
        throw new Error('sso-sas: SSO_SAS_URL must be an https address.');
    }
    const secret = required('secret');
    if (secret.length < 32) {
        throw new Error('sso-sas: SSO_SAS_SECRET must be at least 32 characters.');
    }
    const sessionMinutes = whole('sessionMinutes', 120);
    // Access is checked at most once a minute, and that check is what keeps a session alive.
    if (sessionMinutes < 2) {
        throw new Error('sso-sas: SSO_SAS_SESSION_MINUTES must be at least 2.');
    }
    const appUrl = required('appUrl');
    address(appUrl, NAMES.appUrl);

    return {
        url: trimmed(required('url')),
        clientId: required('clientId'),
        clientSecret: required('clientSecret'),
        appUrl: trimmed(appUrl),
        secret,
        redisUrl: read('redisUrl') || null,
        checkSeconds: Math.min(60, Math.max(1, whole('checkSeconds', 60))),
        sessionMinutes,
        home: read('home') || '/',
        logoutRedirect: read('logoutRedirect') || '/',
    };
}

/** An absolute address inside this application, keeping the sub-path it is served under. */
export function appLink(config: SsoConfig, path: string): string {
    return /^https?:\/\//i.test(path) ? path : `${config.appUrl}/${path.replace(/^\/+/, '')}`;
}

function address(value: string, name: string): URL {
    try {
        return new URL(value);
    } catch {
        throw new Error(`sso-sas: ${name} must be a full address, such as https://app.example.com.`);
    }
}

function trimmed(value: string): string {
    return value.replace(/\/+$/, '');
}

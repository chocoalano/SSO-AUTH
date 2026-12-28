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
    /** Development only: the platform's address may be plain `http` on a private network. */
    allowLanHttp: boolean;
    /** Development only: the one public address that may be plain `http`, the same as `url`. */
    plainHttp: string | null;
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
    allowLanHttp: 'SSO_SAS_ALLOW_LAN_HTTP',
    plainHttp: 'SSO_SAS_PLAIN_HTTP',
};

const LOCAL_HOSTS = ['localhost', '127.0.0.1'];

/** `10.x.x.x`, `172.16.x.x` to `172.31.x.x` and `192.168.x.x`: the private ranges, written out as numbers (never a name). */
function isPrivateIpv4(host: string): boolean {
    const parts = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host)?.slice(1).map(Number);
    if (!parts || parts.some((part) => part > 255)) {
        return false;
    }

    return parts[0] === 10 || (parts[0] === 172 && parts[1]! >= 16 && parts[1]! <= 31) || (parts[0] === 192 && parts[1] === 168);
}

/** https, or http to this machine, or http to a private network when that was asked for. The platform receives the client secret and the tokens, so nothing else goes over plain http. */
function mayReach(url: URL, allowLanHttp: boolean): boolean {
    if (url.protocol === 'https:') {
        return true;
    }

    return url.protocol === 'http:' && (LOCAL_HOSTS.includes(url.hostname) || (allowLanHttp && isPrivateIpv4(url.hostname)));
}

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

    const flag = read('allowLanHttp').toLowerCase();
    if (flag !== '' && !['true', '1', 'false', '0'].includes(flag)) {
        throw new Error(`sso-sas: ${NAMES.allowLanHttp} must be true or false.`);
    }
    const allowLanHttp = flag === 'true' || flag === '1';

    const url = address(required('url'), NAMES.url);
    const plainHttp = trimmed(read('plainHttp')) || null;
    // Compared as written, so that naming one address never opens another.
    const isNamed = url.protocol === 'http:' && plainHttp === trimmed(required('url'));
    if (!isNamed && !mayReach(url, allowLanHttp)) {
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
        allowLanHttp,
        plainHttp,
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

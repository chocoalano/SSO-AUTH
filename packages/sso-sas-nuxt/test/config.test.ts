import { describe, expect, it } from 'vitest';

import { appLink, loadConfig } from '../src/runtime/core/config';

const env = {
    SSO_SAS_URL: 'https://sso.test/',
    SSO_SAS_CLIENT_ID: 'c',
    SSO_SAS_CLIENT_SECRET: 's',
    SSO_SAS_APP_URL: 'https://x.test/app/',
    SSO_SAS_SECRET: 'k'.repeat(32),
};

describe('loadConfig', () => {
    it('has the defaults of the spec', () => {
        expect(loadConfig(env)).toEqual({
            url: 'https://sso.test',
            clientId: 'c',
            clientSecret: 's',
            appUrl: 'https://x.test/app',
            secret: 'k'.repeat(32),
            redisUrl: null,
            checkSeconds: 60,
            sessionMinutes: 120,
            home: '/',
            logoutRedirect: '/',
            allowLanHttp: false,
            plainHttp: null,
        });
    });

    it.each([
        'SSO_SAS_URL',
        'SSO_SAS_CLIENT_ID',
        'SSO_SAS_CLIENT_SECRET',
        'SSO_SAS_APP_URL',
        'SSO_SAS_SECRET',
    ])('names the missing %s', (name) => {
        expect(() => loadConfig({ ...env, [name]: undefined })).toThrow(name);
    });

    describe('plain http on a private network (development only)', () => {
        const lan = ['http://192.168.1.20:8000', 'http://10.0.0.5:8000', 'http://192.168.1.33:8000', 'http://172.31.255.1:8000'];

        it('is refused unless it was asked for', () => {
            for (const url of lan) {
                expect(() => loadConfig({ ...env, SSO_SAS_URL: url }), url).toThrow('https');
                expect(() => loadConfig({ ...env, SSO_SAS_URL: url, SSO_SAS_ALLOW_LAN_HTTP: 'false' }), url).toThrow('https');
            }
        });

        it('is accepted when SSO_SAS_ALLOW_LAN_HTTP is true or 1, also from runtimeConfig', () => {
            for (const url of lan) {
                expect(loadConfig({ ...env, SSO_SAS_URL: url, SSO_SAS_ALLOW_LAN_HTTP: 'true' }).url).toBe(url);
                expect(loadConfig({ ...env, SSO_SAS_URL: url, SSO_SAS_ALLOW_LAN_HTTP: '1' }).allowLanHttp).toBe(true);
            }
            expect(loadConfig({ ...env, SSO_SAS_URL: lan[0] }, { allowLanHttp: true }).allowLanHttp).toBe(true);
        });

        it('still refuses everything else over http, even when asked for', () => {
            for (const url of [
                'http://sso.test',
                'http://8.8.8.8:8000',
                'http://172.32.0.1:8000',
                'http://172.15.0.1:8000',
                'http://169.254.1.1:8000',
                'http://192.168.1.20.evil.test',
                'http://10.0.0.5@evil.test',
                'http://localhost.evil.test',
                'ftp://192.168.1.20',
            ]) {
                expect(() => loadConfig({ ...env, SSO_SAS_URL: url, SSO_SAS_ALLOW_LAN_HTTP: 'true' }), url).toThrow('https');
            }
        });

        it('names the setting when its value is neither true nor false', () => {
            expect(() => loadConfig({ ...env, SSO_SAS_ALLOW_LAN_HTTP: 'yes' })).toThrow('SSO_SAS_ALLOW_LAN_HTTP');
        });

        it('does not change https or this machine', () => {
            expect(loadConfig({ ...env, SSO_SAS_ALLOW_LAN_HTTP: 'true' }).url).toBe('https://sso.test');
            expect(loadConfig({ ...env, SSO_SAS_URL: 'http://localhost:8000', SSO_SAS_ALLOW_LAN_HTTP: 'true' }).url).toBe('http://localhost:8000');
        });
    });

    describe('one public address over plain http (development only)', () => {
        const named = 'http://203.0.113.7:30005';

        it('is accepted when SSO_SAS_PLAIN_HTTP names exactly that address, also from runtimeConfig', () => {
            expect(loadConfig({ ...env, SSO_SAS_URL: named, SSO_SAS_PLAIN_HTTP: named }).url).toBe(named);
            expect(loadConfig({ ...env, SSO_SAS_URL: `${named}/`, SSO_SAS_PLAIN_HTTP: named }).url).toBe(named);
            expect(loadConfig({ ...env, SSO_SAS_URL: named }, { plainHttp: named }).url).toBe(named);
        });

        it('is refused when another value is named, or none', () => {
            for (const other of [undefined, '', 'true', '1', 'http://203.0.113.8:30005', 'http://203.0.113.7']) {
                expect(() => loadConfig({ ...env, SSO_SAS_URL: named, SSO_SAS_PLAIN_HTTP: other }), other).toThrow('https');
            }
        });

        it('does not open any other address or scheme', () => {
            for (const url of ['http://203.0.113.7:30006', 'http://203.0.113.70:30005', 'http://sso.test', 'http://203.0.113.7:30005@evil.test']) {
                expect(() => loadConfig({ ...env, SSO_SAS_URL: url, SSO_SAS_PLAIN_HTTP: named }), url).toThrow('https');
            }
            expect(() => loadConfig({ ...env, SSO_SAS_URL: 'ftp://203.0.113.7', SSO_SAS_PLAIN_HTTP: 'ftp://203.0.113.7' })).toThrow('https');
        });
    });

    it('refuses plain http except on this machine', () => {
        expect(() => loadConfig({ ...env, SSO_SAS_URL: 'http://sso.test' })).toThrow('https');
        expect(() => loadConfig({ ...env, SSO_SAS_URL: 'http://localhost.evil.test' })).toThrow('https');
        expect(() => loadConfig({ ...env, SSO_SAS_URL: 'ftp://sso.test' })).toThrow('https');
        expect(loadConfig({ ...env, SSO_SAS_URL: 'http://127.0.0.1:8000' }).url).toBe('http://127.0.0.1:8000');
        expect(loadConfig({ ...env, SSO_SAS_URL: 'http://localhost:8000' }).url).toBe('http://localhost:8000');
    });

    it('refuses a secret shorter than 32 characters', () => {
        expect(() => loadConfig({ ...env, SSO_SAS_SECRET: 'k'.repeat(31) })).toThrow('SSO_SAS_SECRET');
    });

    it('refuses an application address that is not a URL', () => {
        expect(() => loadConfig({ ...env, SSO_SAS_APP_URL: 'x.test' })).toThrow('SSO_SAS_APP_URL');
    });

    it('keeps the check interval between 1 and 60 seconds', () => {
        expect(loadConfig({ ...env, SSO_SAS_CHECK_SECONDS: '0' }).checkSeconds).toBe(1);
        expect(loadConfig({ ...env, SSO_SAS_CHECK_SECONDS: '600' }).checkSeconds).toBe(60);
        expect(() => loadConfig({ ...env, SSO_SAS_CHECK_SECONDS: 'soon' })).toThrow('SSO_SAS_CHECK_SECONDS');
    });

    it('refuses a session shorter than two minutes', () => {
        expect(() => loadConfig({ ...env, SSO_SAS_SESSION_MINUTES: '1' })).toThrow('SSO_SAS_SESSION_MINUTES');
    });

    it('lets overrides win, numbers included, and ignores empty ones', () => {
        const config = loadConfig(env, { clientSecret: 12345, url: '', redisUrl: 'redis://r' });

        expect(config.clientSecret).toBe('12345');
        expect(config.url).toBe('https://sso.test');
        expect(config.redisUrl).toBe('redis://r');
    });
});

describe('appLink', () => {
    it('keeps the sub-path of the application', () => {
        expect(appLink(loadConfig(env), '/auth/sso-sas/callback')).toBe('https://x.test/app/auth/sso-sas/callback');
        expect(appLink(loadConfig(env), '/')).toBe('https://x.test/app/');
    });

    it('leaves an absolute address alone', () => {
        expect(appLink(loadConfig(env), 'https://elsewhere.test/bye')).toBe('https://elsewhere.test/bye');
    });
});

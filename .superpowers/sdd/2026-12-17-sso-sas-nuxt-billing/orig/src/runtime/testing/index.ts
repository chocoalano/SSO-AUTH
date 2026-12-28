/**
 * A fake platform, to test an application that signs in with `sso-sas-nuxt` without a real one.
 * It is a real HTTP server on this machine, so it works with an application in another process.
 */
import { generateKeyPairSync, randomUUID, sign as rsaSign } from 'node:crypto';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';

import type { Tenant } from '../core/types';

const BACKCHANNEL = 'http://schemas.openid.net/event/backchannel-logout';
const KID = 'test-key';

interface Person {
    name: string | null;
    email: string | null;
    tenants: Tenant[];
    suspended: boolean;
}

export class FakePlatform {
    readonly clientId = 'client-under-test';
    readonly clientSecret = 'secret-under-test';
    url = '';
    userinfoCalls = 0;
    refreshCalls = 0;
    /** How often a browser was sent to the sign-in page. */
    authorizeCalls = 0;
    /** Every request made to the token endpoint. */
    readonly tokenRequests: URLSearchParams[] = [];

    private readonly people = new Map<string, Person>();
    private readonly codes = new Map<string, string>();
    private readonly access = new Map<string, string>();
    private readonly refresh = new Map<string, string>();
    private readonly keys = generateKeyPairSync('rsa', { modulusLength: 2048 });
    private approving: string | null = null;
    private refusingRefresh = false;
    private down = false;
    private issued = 0;
    private server!: Server;

    private constructor(private readonly now: () => number) {}

    static async start({ now = Date.now }: { now?: () => number } = {}): Promise<FakePlatform> {
        const platform = new FakePlatform(now);
        platform.server = createServer((request, response) => {
            platform.handle(request, response).catch(() => response.writeHead(500).end());
        });
        await new Promise<void>((resolve) => platform.server.listen(0, '127.0.0.1', resolve));
        platform.url = `http://127.0.0.1:${(platform.server.address() as AddressInfo).port}`;

        return platform;
    }

    async stop(): Promise<void> {
        this.server.closeAllConnections();
        await new Promise((resolve) => this.server.close(resolve));
    }

    /** The settings an application needs. */
    env(appUrl = 'http://localhost:3000'): Record<string, string> {
        return {
            SSO_SAS_URL: this.url,
            SSO_SAS_CLIENT_ID: this.clientId,
            SSO_SAS_CLIENT_SECRET: this.clientSecret,
            SSO_SAS_APP_URL: appUrl,
            SSO_SAS_SECRET: 'a-secret-only-for-tests-0123456789',
        };
    }

    /** Someone with an account at the platform. */
    person(sub: string, name: string, email: string): this {
        this.people.set(sub, { name, email, tenants: [], suspended: false });

        return this;
    }

    /** The tenants that let them into the application now. */
    grant(sub: string, tenants: Tenant[]): this {
        this.find(sub).tenants = tenants;

        return this;
    }

    rename(sub: string, name: string): this {
        this.find(sub).name = name;

        return this;
    }

    /** The platform stops accepting their tokens and sign-ins. */
    suspend(sub: string): this {
        this.find(sub).suspended = true;

        return this;
    }

    /** Whom the sign-in page approves when a browser visits it; `null` refuses. */
    approve(sub: string | null): this {
        this.approving = sub;

        return this;
    }

    /** The code the platform hands back to the callback after the person approves. */
    authorize(sub: string): string {
        const code = `code-${++this.issued}`;
        this.codes.set(code, sub);

        return code;
    }

    /** Every access token issued so far has run out. Refresh tokens still work. */
    expireAccessTokens(): void {
        this.access.clear();
    }

    /** The platform refuses every refresh token, as it does one used twice. */
    refuseRefreshTokens(): void {
        this.refusingRefresh = true;
    }

    /** The platform answers every request with a server error. */
    goDown(): void {
        this.down = true;
    }

    /** A `logout_token` as the platform pushes it when someone signs out. */
    logoutToken(sub: string): Promise<string> {
        return this.message(sub, BACKCHANNEL, {});
    }

    /** A security event token, such as `account-updated` with `{ changed: ['email'] }`. */
    eventToken(sub: string, event: string, details: object = {}): Promise<string> {
        return this.message(sub, `urn:sas:event:${event}`, details);
    }

    /** Signs any claims with the platform's key, for a message the platform would not send. */
    sign(claims: object): Promise<string> {
        return this.signWith({ alg: 'RS256', typ: 'JWT', kid: KID }, claims);
    }

    /** Signs with a header of your choosing, such as one that claims `alg: none`. */
    async signWith(header: object, claims: object): Promise<string> {
        const encode = (part: object) => Buffer.from(JSON.stringify(part)).toString('base64url');
        const message = `${encode(header)}.${encode(claims)}`;

        return `${message}.${rsaSign('RSA-SHA256', Buffer.from(message), this.keys.privateKey).toString('base64url')}`;
    }

    private message(sub: string, event: string, details: object): Promise<string> {
        return this.sign({
            iss: this.url,
            aud: this.clientId,
            sub,
            iat: Math.floor(this.now() / 1000),
            jti: randomUUID(),
            events: { [event]: details },
        });
    }

    private find(sub: string): Person {
        const person = this.people.get(sub);
        if (!person) {
            throw new Error(`add ${sub} with \`person\` first`);
        }

        return person;
    }

    private async handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
        const url = new URL(request.url ?? '/', this.url);
        const json = (status: number, body: object) => {
            response.writeHead(status, { 'content-type': 'application/json' });
            response.end(JSON.stringify(body));
        };

        if (url.pathname === '/.well-known/jwks.json') {
            const jwk = this.keys.publicKey.export({ format: 'jwk' });

            return json(200, { keys: [{ ...jwk, use: 'sig', alg: 'RS256', kid: KID }] });
        }
        if (this.down) {
            return json(503, { error: 'unavailable' });
        }
        const redirect = (location: URL) => {
            response.writeHead(302, { location: location.href });
            response.end();
        };
        if (url.pathname === '/oauth/authorize') {
            this.authorizeCalls++;
            const back = new URL(url.searchParams.get('redirect_uri') ?? '');
            back.searchParams.set('state', url.searchParams.get('state') ?? '');
            back.searchParams.set('iss', this.url);
            if (this.approving) back.searchParams.set('code', this.authorize(this.approving));
            else back.searchParams.set('error', 'access_denied');

            return redirect(back);
        }
        if (url.pathname === '/oauth/logout') {
            return redirect(new URL(url.searchParams.get('post_logout_redirect_uri') ?? ''));
        }
        if (url.pathname === '/api/oauth/token' && request.method === 'POST') {
            let body = '';
            for await (const chunk of request) body += chunk;

            return this.token(new URLSearchParams(body), json);
        }
        if (url.pathname === '/api/oauth/userinfo') {
            return this.userinfo(request.headers.authorization?.replace(/^Bearer /, '') ?? '', json);
        }

        json(404, { error: 'not_found' });
    }

    private token(form: URLSearchParams, json: (status: number, body: object) => void): void {
        this.tokenRequests.push(form);
        if (form.get('client_id') !== this.clientId || form.get('client_secret') !== this.clientSecret) {
            return json(401, { error: 'invalid_client' });
        }

        let sub: string | undefined;
        if (form.get('grant_type') === 'authorization_code') {
            const code = form.get('code') ?? '';
            sub = this.codes.get(code);
            this.codes.delete(code);
        } else if (form.get('grant_type') === 'refresh_token') {
            this.refreshCalls++;
            const token = form.get('refresh_token') ?? '';
            sub = this.refusingRefresh ? undefined : this.refresh.get(token);
            this.refresh.delete(token);
        }
        if (!sub || this.people.get(sub)?.suspended !== false) {
            return json(400, { error: 'invalid_grant' });
        }

        const number = ++this.issued;
        this.access.set(`access-${number}`, sub);
        this.refresh.set(`refresh-${number}`, sub);
        json(200, {
            access_token: `access-${number}`,
            refresh_token: `refresh-${number}`,
            token_type: 'Bearer',
            expires_in: 900,
            scope: 'openid profile email',
        });
    }

    private userinfo(token: string, json: (status: number, body: object) => void): void {
        this.userinfoCalls++;
        const sub = this.access.get(token);
        const person = sub ? this.people.get(sub) : undefined;
        if (!person || person.suspended) {
            return json(401, { error: 'invalid_token' });
        }

        json(200, {
            sub,
            aud: this.clientId,
            name: person.name,
            email: person.email,
            email_verified: true,
            tenants: person.tenants.map(({ appRole, ...tenant }) => ({ ...tenant, app_role: appRole })),
        });
    }
}

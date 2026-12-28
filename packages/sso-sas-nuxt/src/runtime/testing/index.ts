/**
 * A fake platform, to test an application that signs in with `sso-sas-nuxt` without a real one.
 * It is a real HTTP server on this machine, so it works with an application in another process.
 */
import { generateKeyPairSync, randomUUID, sign as rsaSign } from 'node:crypto';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';

import type { Invoice, Subscription } from '../core/billing';
import type { Tenant } from '../core/types';

const BACKCHANNEL = 'http://schemas.openid.net/event/backchannel-logout';
const KID = 'test-key';
const DAY = 24 * 60 * 60;
const FREE: Subscription = { status: 'free', endsAt: null, graceEndsAt: null, monthlyAmount: null, quota: null };

interface Person {
    name: string | null;
    email: string | null;
    tenants: Tenant[];
    suspended: boolean;
    twoFactor: boolean;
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
    /** Every request made to the billing API. */
    readonly billingRequests: { method: string; path: string; body: Record<string, unknown> | null }[] = [];
    private readonly subscriptions = new Map<string, Subscription>();
    private readonly invoices = new Map<string, { tenant: string; returnTo: string; invoice: Invoice }>();
    private appUrl = 'http://localhost:3000';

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
        this.appUrl = appUrl;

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
        this.people.set(sub, { name, email, tenants: [], suspended: false, twoFactor: false });

        return this;
    }

    /** The tenants that let them into the application now. */
    grant(sub: string, tenants: Tenant[]): this {
        this.find(sub).tenants = tenants;

        return this;
    }

    /** Whether their account signs in with a second step. */
    twoFactor(sub: string, enabled = true): this {
        this.find(sub).twoFactor = enabled;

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

    /**
     * How an organisation stands with the application: paid for the next 30 days unless said otherwise.
     * In `grace` the paid time ended yesterday; `lapsed` is past the grace period, with no quota, and
     * leaves of that organisation only the `.billing` permission, dropping whoever has none.
     * An organisation someone was granted, and never subscribed, has it for free.
     */
    subscribe(tenant: string, subscription: Partial<Subscription> = {}): this {
        const status = subscription.status ?? 'active';
        if (status === 'free') {
            this.subscriptions.set(tenant, FREE);

            return this;
        }
        const now = Math.floor(this.now() / 1000);
        const endsAt = subscription.endsAt ?? now + { active: 30, grace: -1, lapsed: -8 }[status] * DAY;
        const window = { credits: 10_000, startsAt: status === 'grace' ? endsAt - 30 * DAY : now, endsAt };
        this.subscriptions.set(tenant, {
            status,
            endsAt,
            graceEndsAt: endsAt + 7 * DAY,
            monthlyAmount: 150_000,
            quota: status === 'lapsed' ? null : window,
            ...subscription,
        });

        return this;
    }

    /** The invoice is paid, and the organisation's time runs on from where it stood. */
    settle(number: string): this {
        const found = this.invoices.get(number);
        if (!found) {
            throw new Error(`no invoice ${number}`);
        }
        const { tenant, invoice } = found;
        const now = Math.floor(this.now() / 1000);
        const from = Math.max(now, this.subscriptions.get(tenant)?.endsAt ?? now);
        invoice.status = 'paid';
        invoice.paidAt = now;

        return this.subscribe(tenant, { endsAt: from + invoice.months * 30 * DAY });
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

    /** The end of `goDown`. */
    comeBack(): this {
        this.down = false;

        return this;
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

    private billing(
        authorization: string | undefined,
        tenant: string,
        rest: string,
        sent: Record<string, unknown> | null,
        json: (status: number, body: object) => void,
    ): void {
        const refuse = (status: number, error: string) => json(status, { error, message: `refused: ${error}` });
        const basic = Buffer.from(`${this.clientId}:${this.clientSecret}`).toString('base64');
        if (authorization !== `Basic ${basic}`) {
            return refuse(401, 'invalid_client');
        }
        const granted = [...this.people.values()].some((person) => person.tenants.some((it) => it.id === tenant));
        const subscription = this.subscriptions.get(tenant) ?? (granted ? FREE : undefined);
        if (!subscription) {
            return refuse(403, 'application_unavailable');
        }
        if (rest === 'subscription') {
            const { status, endsAt, graceEndsAt, monthlyAmount, quota } = subscription;

            return json(200, {
                status,
                ends_at: endsAt,
                grace_ends_at: graceEndsAt,
                monthly_amount: monthlyAmount,
                quota: quota && { credits: quota.credits, starts_at: quota.startsAt, ends_at: quota.endsAt },
            });
        }

        const sub = this.access.get(String(sent?.actor_token ?? ''));
        const person = sub ? this.people.get(sub) : undefined;
        if (!person || person.suspended) {
            return refuse(401, 'invalid_actor');
        }
        const pass = person.tenants
            .find((it) => it.id === tenant)
            ?.permissions.find((permission) => permission.endsWith('.billing'));
        if (!pass) {
            return refuse(403, 'actor_not_allowed');
        }
        const invalid = (field: string) =>
            json(422, { message: `invalid: ${field}`, errors: { [field]: [`invalid: ${field}`] } });
        const described = ({ createdAt, paidAt, lines, ...invoice }: Invoice) => ({
            ...invoice,
            created_at: createdAt,
            paid_at: paidAt,
            lines: lines.map((line) => ({ app: line.app, monthly_amount: line.monthlyAmount })),
        });
        const own = [...this.invoices.values()].filter((it) => it.tenant === tenant);

        if (rest === 'invoices/list') {
            return json(200, { invoices: own.map((it) => described(it.invoice)).reverse() });
        }
        if (rest === 'invoices') {
            const months = sent?.months as number;
            const monthly = subscription.monthlyAmount;
            if (![1, 3, 6, 12].includes(months)) {
                return invalid('months');
            }
            if (monthly === null) {
                return invalid('billing');
            }
            const waiting = own.find((it) => it.invoice.status === 'pending' && it.invoice.months === months);
            const invoice: Invoice = waiting?.invoice ?? {
                number: `INV-${++this.issued}`,
                status: 'pending',
                months,
                amount: monthly * months,
                createdAt: Math.floor(this.now() / 1000),
                paidAt: null,
                // `demo.billing` is the pass for the application the catalogue calls `DEMO`.
                lines: [{ app: pass.slice(0, -'.billing'.length).toUpperCase(), monthlyAmount: monthly }],
            };
            if (!waiting) {
                this.invoices.set(invoice.number, { tenant, returnTo: this.appUrl, invoice });
            }

            return json(201, described(invoice));
        }

        const [, number, action] = /^invoices\/([^/]+)\/(payment|status)$/.exec(rest) ?? [];
        const found = own.find((it) => it.invoice.number === number);
        if (!found) {
            return refuse(404, 'not_found');
        }
        if (action === 'status') {
            return json(200, described(found.invoice));
        }
        const back = URL.parse(String(sent?.return_url ?? ''));
        if (back?.origin !== new URL(this.appUrl).origin) {
            return invalid('return_url');
        }
        if (found.invoice.status !== 'pending') {
            return invalid('billing');
        }
        found.returnTo = back.href;
        json(200, { url: `${this.url}/pay/${found.invoice.number}` });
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
        // The payment page: visiting it pays.
        const page = /^\/pay\/([^/]+)$/.exec(url.pathname);
        const paying = page && this.invoices.get(page[1]!);
        if (paying) {
            this.settle(paying.invoice.number);

            return redirect(new URL(paying.returnTo));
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
        const billing = /^\/api\/tenants\/([^/]+)\/(.+)$/.exec(url.pathname);
        if (billing) {
            let body = '';
            for await (const chunk of request) body += chunk;
            const sent = body ? (JSON.parse(body) as Record<string, unknown>) : null;
            this.billingRequests.push({ method: request.method ?? 'GET', path: url.pathname, body: sent });

            return this.billing(request.headers.authorization, billing[1]!, billing[2]!, sent, json);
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

        const tenants = person.tenants.flatMap((tenant) => {
            if (this.subscriptions.get(tenant.id)?.status !== 'lapsed') {
                return [tenant];
            }
            const permissions = tenant.permissions.filter((permission) => permission.endsWith('.billing'));

            return permissions.length ? [{ ...tenant, permissions }] : [];
        });
        // Nothing left that lets them in: the platform stops taking their token.
        if (person.tenants.length && !tenants.length) {
            return json(401, { error: 'invalid_token' });
        }

        json(200, {
            sub,
            aud: this.clientId,
            name: person.name,
            email: person.email,
            email_verified: true,
            two_factor: person.twoFactor,
            tenants: tenants.map(({ appRole, ...tenant }) => ({ ...tenant, app_role: appRole })),
        });
    }
}

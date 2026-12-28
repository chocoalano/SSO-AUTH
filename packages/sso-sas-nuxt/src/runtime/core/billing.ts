import { appLink } from './config';
import type { Context } from './context';
import { unreachable } from './platform';
import { accessToken } from './standing';
import { SsoError } from './types';

export interface Quota {
    /** How much may be used in this window. Counting what is used is your application's job. */
    credits: number;
    /** Seconds since the epoch. A new window starts from zero again. */
    startsAt: number;
    endsAt: number;
}

export interface Subscription {
    status: 'free' | 'active' | 'grace' | 'lapsed';
    /** Seconds since the epoch. */
    endsAt: number | null;
    graceEndsAt: number | null;
    /** Rupiah. */
    monthlyAmount: number | null;
    quota: Quota | null;
}

export type BillingMonths = 1 | 3 | 6 | 12;

export interface Invoice {
    number: string;
    status: 'pending' | 'paid' | 'failed' | 'expired' | 'refunded';
    months: number;
    /** Rupiah. */
    amount: number;
    /** Seconds since the epoch. */
    createdAt: number;
    paidAt: number | null;
    lines: { app: string; monthlyAmount: number }[];
}

/**
 * An organisation's billing for this application, as the platform keeps it. Where a session is asked
 * for, the platform decides whether that person may pay the organisation's bills.
 */
export interface SsoBilling {
    /** Asked with the client's own credentials: the caller decides who may see it. */
    subscription(tenant: string): Promise<Subscription>;
    /** The latest ones, newest first. */
    invoices(sessionId: string | undefined, tenant: string): Promise<Invoice[]>;
    /** An invoice to renew, also while the paid time still runs. An unpaid one like it is returned again. */
    createInvoice(sessionId: string | undefined, tenant: string, months: BillingMonths): Promise<Invoice>;
    /** The address of the payment page. `returnTo` is where it sends the person back, in your application. */
    pay(sessionId: string | undefined, tenant: string, number: string, returnTo: string): Promise<string>;
    /** Has the platform ask the payment provider. Coming back from the payment page proves nothing. */
    check(sessionId: string | undefined, tenant: string, number: string): Promise<Invoice>;
}

const STATUSES: Subscription['status'][] = ['free', 'active', 'grace', 'lapsed'];
const INVOICE_STATUSES: Invoice['status'][] = ['pending', 'paid', 'failed', 'expired', 'refunded'];
/** Paying and checking wait on the payment provider behind the platform. */
const PROVIDER_MS = 20_000;

export function billingClient(
    context: Context,
    { fetch, timeoutMs }: { fetch: typeof globalThis.fetch; timeoutMs: number },
): SsoBilling {
    const { config, logger } = context;
    /** `read` answers `null` for a body it cannot make sense of, which is never taken as anything. */
    async function call<T>(
        path: string,
        read: (body: any) => T | null,
        init: RequestInit = {},
        wait = timeoutMs,
    ): Promise<T> {
        let status: number;
        let body: any;
        try {
            const response = await fetch(`${config.url}/api/tenants/${path}`, {
                ...init,
                headers: {
                    accept: 'application/json',
                    authorization: `Basic ${Buffer.from(`${config.clientId}:${config.clientSecret}`).toString('base64')}`,
                    ...(init.body ? { 'content-type': 'application/json' } : {}),
                },
                redirect: 'manual',
                signal: AbortSignal.timeout(wait),
            });
            status = response.status;
            body = await response.json().catch(() => null);
        } catch {
            throw unreachable();
        }
        if (status === 200 || status === 201) {
            const value = read(body);
            if (value !== null) {
                return value;
            }
            throw unreachable();
        }
        if (body?.error === 'invalid_client') {
            logger.warn(
                'sso-sas: the platform refuses billing requests. Check SSO_SAS_CLIENT_ID and SSO_SAS_CLIENT_SECRET, ' +
                    'and that the client has a billing page.',
            );
        }
        throw refusal(status, body);
    }

    /** On behalf of the person signed in, whose token stays in here. */
    async function asPerson<T>(
        sessionId: string | undefined,
        path: string,
        read: (body: any) => T | null,
        sent: Record<string, unknown> = {},
        wait?: number,
    ): Promise<T> {
        const token = await accessToken(context, sessionId);
        if (!token) {
            throw new SsoError(401, 'Sign in first.');
        }

        return call(path, read, { method: 'POST', body: JSON.stringify({ actor_token: token, ...sent }) }, wait);
    }

    const slow = Math.max(timeoutMs, PROVIDER_MS);

    return {
        subscription: async (tenant) => call(`${idOf(tenant)}/subscription`, subscriptionIn),
        invoices: async (sessionId, tenant) => asPerson(sessionId, `${idOf(tenant)}/invoices/list`, invoicesIn),
        createInvoice: async (sessionId, tenant, months) =>
            asPerson(sessionId, `${idOf(tenant)}/invoices`, invoiceIn, { months }),
        pay: async (sessionId, tenant, number, returnTo) =>
            asPerson(
                sessionId,
                `${idOf(tenant)}/invoices/${idOf(number)}/payment`,
                addressIn,
                { return_url: appLink(config, returnTo) },
                slow,
            ),
        check: async (sessionId, tenant, number) =>
            asPerson(sessionId, `${idOf(tenant)}/invoices/${idOf(number)}/status`, invoiceIn, {}, slow),
    };
}

/** Only the platform's own refusals are passed on: a proxy in between answers 4xx too. */
function refusal(status: number, body: any): SsoError {
    const code: string | null = typeof body?.error === 'string' ? body.error : null;
    const message = typeof body?.message === 'string' ? body.message : 'The platform refused the request.';

    if (status === 401 && code === 'invalid_actor') {
        return new SsoError(401, message, code);
    }
    if (status === 403 && code !== null) {
        return new SsoError(403, message, code);
    }
    if (status === 404 && code === 'not_found') {
        return new SsoError(404, message, code);
    }
    if (status === 422 && typeof body?.errors === 'object' && body.errors !== null) {
        return new SsoError(422, message, null, body.errors);
    }
    if (status === 429) {
        return new SsoError(429, message);
    }

    return unreachable();
}

/** It goes into a path, so nothing that could step elsewhere. */
function idOf(value: string): string {
    if (typeof value !== 'string' || !/^[\w-]{1,64}$/.test(value)) {
        throw new SsoError(404, 'Not found.', 'not_found');
    }

    return value;
}

/** `undefined` when it is neither a whole number nor absent. */
const nullable = (value: unknown): number | null | undefined =>
    value === null || value === undefined ? null : Number.isInteger(value) ? (value as number) : undefined;

function quotaIn(value: any): Quota | null | undefined {
    if (value === null || value === undefined) {
        return null;
    }
    const { credits, starts_at: startsAt, ends_at: endsAt } = value;

    return [credits, startsAt, endsAt].every(Number.isInteger) ? { credits, startsAt, endsAt } : undefined;
}

function subscriptionIn(body: any): Subscription | null {
    const status = STATUSES.find((known) => known === body?.status);
    const endsAt = nullable(body?.ends_at);
    const graceEndsAt = nullable(body?.grace_ends_at);
    const monthlyAmount = nullable(body?.monthly_amount);
    const quota = quotaIn(body?.quota);
    if (!status || endsAt === undefined || graceEndsAt === undefined || monthlyAmount === undefined) {
        return null;
    }

    return quota === undefined ? null : { status, endsAt, graceEndsAt, monthlyAmount, quota };
}

function invoiceIn(value: any): Invoice | null {
    const status = INVOICE_STATUSES.find((known) => known === value?.status);
    const paidAt = nullable(value?.paid_at);
    const lines: any[] | null = Array.isArray(value?.lines) ? value.lines : null;
    if (
        !status ||
        paidAt === undefined ||
        !lines?.every((line) => typeof line?.app === 'string' && Number.isInteger(line.monthly_amount)) ||
        typeof value.number !== 'string' ||
        ![value.months, value.amount, value.created_at].every(Number.isInteger)
    ) {
        return null;
    }

    return {
        number: value.number,
        status,
        months: value.months,
        amount: value.amount,
        createdAt: value.created_at,
        paidAt,
        lines: lines.map((line) => ({ app: line.app, monthlyAmount: line.monthly_amount })),
    };
}

function invoicesIn(body: any): Invoice[] | null {
    const invoices: (Invoice | null)[] | null = Array.isArray(body?.invoices) ? body.invoices.map(invoiceIn) : null;

    return invoices?.every((invoice) => invoice !== null) ? (invoices as Invoice[]) : null;
}

/** A page to send a browser to, and so nothing but a web address. */
const addressIn = (body: any): string | null =>
    typeof body?.url === 'string' && /^https?:\/\//i.test(body.url) ? body.url : null;

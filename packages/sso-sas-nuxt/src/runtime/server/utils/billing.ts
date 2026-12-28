import { createError, getCookie, type H3Event } from 'h3';

import type { BillingMonths, Invoice, SsoBilling, Subscription } from '../../core/billing';
import type { SsoContext } from '../../core/types';
import { cookiesOf, httpError, requireSso, useSsoServer, type SsoEvent, type SsoRequestOptions } from './sso';

/** The billing of an organisation, as the person behind this request. */
export interface SsoRequestBilling {
    subscription(tenant: string): Promise<Subscription>;
    invoices(tenant: string): Promise<Invoice[]>;
    createInvoice(tenant: string, months: BillingMonths): Promise<Invoice>;
    /** The address of the payment page; `returnTo` is a path of yours it sends the person back to. */
    pay(tenant: string, number: string, returnTo: string): Promise<string>;
    check(tenant: string, number: string): Promise<Invoice>;
}

type Ask<T> = (billing: SsoBilling, session: string | undefined, person: SsoContext) => Promise<T>;

/**
 * Every call needs someone signed in, from this application (401 and 403 otherwise). An organisation
 * that is not theirs is a 404, and one whose bills they may not pay a 403 with `data.code`: the
 * platform decides, and what the session already knows keeps the others' requests from reaching it,
 * where they would count against one limit for every organisation.
 */
export function useSsoBilling(event: SsoEvent, options: SsoRequestOptions = {}): SsoRequestBilling {
    async function signedIn<T>(ask: Ask<T>): Promise<T> {
        const person = await requireSso(event, options);
        const sso = useSsoServer();
        const session = getCookie(event as H3Event, cookiesOf(sso.config).session);

        return ask(sso.billing, session, person).catch(httpError);
    }

    /** Reading is asked with the client's own secret, which reads any organisation. */
    const member = <T>(tenant: string, ask: Ask<T>) =>
        signedIn((billing, session, person) => {
            if (!person.isMember(tenant)) {
                throw createError({ statusCode: 404, message: 'Not found.' });
            }

            return ask(billing, session, person);
        });

    const payer = <T>(tenant: string, ask: Ask<T>) =>
        member(tenant, (billing, session, person) => {
            // The platform's own rule: a pass named after the application.
            if (!person.tenant(tenant)!.permissions.some((permission) => permission.endsWith('.billing'))) {
                const data = { code: 'actor_not_allowed', fields: null };
                throw createError({ statusCode: 403, message: 'You may not manage this billing.', data });
            }

            return ask(billing, session, person);
        });

    return {
        subscription: (tenant) => member(tenant, (billing) => billing.subscription(tenant)),
        invoices: (tenant) => payer(tenant, (billing, session) => billing.invoices(session, tenant)),
        createInvoice: (tenant, months) =>
            payer(tenant, (billing, session) => billing.createInvoice(session, tenant, months)),
        pay: (tenant, number, returnTo) =>
            payer(tenant, (billing, session) => billing.pay(session, tenant, number, returnTo)),
        check: (tenant, number) => payer(tenant, (billing, session) => billing.check(session, tenant, number)),
    };
}

/**
 * For the application's own use, such as a job or a widget, where nobody is signed in. It checks no
 * one: never pass it an organisation a visitor named.
 */
export function getSsoSubscription(tenant: string): Promise<Subscription> {
    return useSsoServer().billing.subscription(tenant).catch(httpError);
}

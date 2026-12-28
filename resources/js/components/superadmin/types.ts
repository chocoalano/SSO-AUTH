export interface Admin {
    user: { name: string; email: string };
    /** A change is accepted without asking for a code again. */
    confirmed: boolean;
    now: number;
}

export interface Paginated<T> {
    data: T[];
    current_page: number;
    last_page: number;
    per_page: number;
    from: number | null;
    to: number | null;
    total: number;
    prev_page_url: string | null;
    next_page_url: string | null;
    links: { url: string | null; label: string; page: number | null; active: boolean }[];
}

export interface EventRow {
    id: number;
    actor: string | null;
    actorEmail: string | null;
    action: string;
    target: string | null;
    tenant: { name: string; slug: string } | null;
    reason: string | null;
    ip: string | null;
    at: string;
}

export type InvoiceKind = 'pending' | 'paid' | 'failed' | 'expired' | 'refunded';

export interface PageProps {
    admin: Admin;
    [key: string]: unknown;
}

import { StatusBadge } from '@/components/status-badge';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

export type Edition = 'single' | 'saas';

export interface License {
    id: number;
    edition: Edition;
    holderName: string;
    holderEmail: string;
    domain: string | null;
    keyHint: string;
    standing: 'active' | 'expired' | 'revoked';
    startsAt: string;
    endsAt: string;
    revokedAt: string | null;
    lastCheckedAt: string | null;
    lastCheckedHost: string | null;
    lastCheckedVersion: string | null;
    mismatchedAt: string | null;
    mismatchedHost: string | null;
}

/** Whether anything can be bought, and for how much. */
export interface Shop {
    open: boolean;
    /** Paid with Midtrans' play money. */
    sandbox: boolean;
    /** The version of the terms that a buyer agrees to now. */
    terms: number;
    periods: number[];
    prices: Record<Edition, number>;
}

export interface Refund {
    status: 'requested' | 'processing' | 'completed' | 'rejected' | 'withdrawn';
    /** Within the days in which no reason is needed. */
    by_right: boolean;
    buyer_email: string;
    reason: string | null;
    amount: number | null;
    note: string | null;
    decided_at: string | null;
    created_at: string;
}

export const EDITIONS: Record<Edition, { label: string; hint: string }> = {
    single: { label: 'Single', hint: 'Untuk satu usaha. Panel yang dibagi per tenant tidak termasuk.' },
    saas: {
        label: 'SaaS (tenant)',
        hint: 'Untuk aplikasi yang panelnya dibagi per tenant, termasuk domain milik tenantnya.',
    },
};

export const ENV_NAME = 'PANDA_PANEL_LICENSE_KEY';

/** How close to its end a license asks for attention. */
export const ENDING_DAYS = 14;

/** Whole days until the license ends, by the server's clock. */
export const daysLeft = (license: License, now: number) =>
    Math.max(0, Math.ceil((Date.parse(license.endsAt) / 1000 - now) / 86_400));

export function StandingBadge({ license, now }: { license: License; now: number }) {
    if (license.standing === 'revoked') {
        return <StatusBadge tone="neutral">Dicabut</StatusBadge>;
    }
    if (license.standing === 'expired') {
        return <StatusBadge tone="danger">Habis</StatusBadge>;
    }

    const days = daysLeft(license, now);

    return days <= ENDING_DAYS ? (
        <StatusBadge tone="warning">Habis {days} hari lagi</StatusBadge>
    ) : (
        <StatusBadge tone="success">Berlaku</StatusBadge>
    );
}

export function PeriodField({
    periods,
    months,
    onMonths,
    hint,
    error,
}: {
    periods: number[];
    months: string;
    onMonths: (months: string) => void;
    hint: string;
    error?: string;
}) {
    return (
        <Field data-invalid={error ? true : undefined} className="gap-2">
            <FieldLabel htmlFor="license-months">Lama langganan</FieldLabel>
            <Select name="months" value={months} onValueChange={onMonths}>
                <SelectTrigger id="license-months" className="w-full">
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {periods.map((period) => (
                        <SelectItem key={period} value={String(period)}>
                            {period} bulan
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
            <FieldDescription>{hint}</FieldDescription>
            {error && <FieldError>{error}</FieldError>}
        </Field>
    );
}

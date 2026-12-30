import { useState } from 'react';

import { ReasonFields, canSend, proof, useChange } from '@/components/superadmin/change';
import type { Admin } from '@/components/superadmin/types';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Spinner } from '@/components/ui/spinner';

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

export const EDITIONS: Record<Edition, { label: string; hint: string }> = {
    single: { label: 'Single', hint: 'Untuk satu usaha. Panel yang dibagi per tenant tidak termasuk.' },
    saas: { label: 'SaaS (tenant)', hint: 'Untuk aplikasi yang panelnya dibagi per tenant.' },
};

export const ENV_NAME = 'PANDA_PANEL_LICENSE_KEY';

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

    return days <= 14 ? (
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
            <Select value={months} onValueChange={onMonths}>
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

interface LicenseFormProps {
    admin: Admin;
    license?: License;
    periods: number[];
}

/** Issues a license, or changes who holds one and where it is used. */
export function LicenseSheet({
    open,
    onOpenChange,
    ...form
}: LicenseFormProps & { open: boolean; onOpenChange: (open: boolean) => void }) {
    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent className="w-full overflow-y-auto sm:max-w-xl">
                <LicenseForm {...form} onClose={() => onOpenChange(false)} />
            </SheetContent>
        </Sheet>
    );
}

/** Lives only while the sheet is open, so a cancelled edit is not there the next time. */
function LicenseForm({ admin, license, periods, onClose }: LicenseFormProps & { onClose: () => void }) {
    const { send, processing, errors } = useChange();
    const [edition, setEdition] = useState<Edition | ''>(license?.edition ?? '');
    const [name, setName] = useState(license?.holderName ?? '');
    const [email, setEmail] = useState(license?.holderEmail ?? '');
    const [domain, setDomain] = useState(license?.domain ?? '');
    const [months, setMonths] = useState('12');
    const [reason, setReason] = useState('');
    const [otp, setOtp] = useState('');

    const field = (
        id: string,
        label: string,
        value: string,
        set: (value: string) => void,
        placeholder: string,
        hint?: string,
        type = 'text',
    ) => (
        <Field data-invalid={errors[id] ? true : undefined} className="gap-2">
            <FieldLabel htmlFor={`license-${id}`}>{label}</FieldLabel>
            <Input
                id={`license-${id}`}
                type={type}
                value={value}
                onChange={(event) => set(event.target.value)}
                placeholder={placeholder}
                aria-invalid={errors[id] ? true : undefined}
            />
            {hint && <FieldDescription>{hint}</FieldDescription>}
            {errors[id] && <FieldError>{errors[id]}</FieldError>}
        </Field>
    );

    return (
        <form
            noValidate
            className="flex min-h-full flex-col"
            onSubmit={(event) => {
                event.preventDefault();
                send(
                    license ? 'put' : 'post',
                    license ? `/superadmin/panda-licenses/${license.id}` : '/superadmin/panda-licenses',
                    {
                        edition,
                        holder_name: name,
                        holder_email: email,
                        domain,
                        ...(license ? {} : { months: Number(months) }),
                        ...proof(reason, otp),
                    },
                    onClose,
                );
            }}
        >
            <SheetHeader>
                <SheetTitle>{license ? 'Ubah lisensi' : 'Buat key Panda Panel'}</SheetTitle>
                <SheetDescription>
                    {license
                        ? 'Key dan masa berlakunya tidak berubah.'
                        : 'Satu key untuk satu domain production. Masa berlaku mulai hari ini.'}
                </SheetDescription>
            </SheetHeader>
            <FieldGroup className="flex-1 gap-4 px-4">
                <Field data-invalid={errors.edition ? true : undefined} className="gap-2">
                    <FieldLabel htmlFor="license-edition">Varian</FieldLabel>
                    <Select value={edition} onValueChange={(value) => setEdition(value as Edition)}>
                        <SelectTrigger
                            id="license-edition"
                            className="w-full"
                            aria-invalid={errors.edition ? true : undefined}
                        >
                            <SelectValue placeholder="Pilih varian" />
                        </SelectTrigger>
                        <SelectContent>
                            {Object.entries(EDITIONS).map(([value, { label }]) => (
                                <SelectItem key={value} value={value}>
                                    {label}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                    {edition && <FieldDescription>{EDITIONS[edition].hint}</FieldDescription>}
                    {errors.edition && <FieldError>{errors.edition}</FieldError>}
                </Field>
                {field('holder_name', 'Nama pemegang', name, setName, 'Toko Maju')}
                {field('holder_email', 'Email pemegang', email, setEmail, 'budi@tokomaju.id', undefined, 'email')}
                {field(
                    'domain',
                    'Domain production',
                    domain,
                    setDomain,
                    'tokomaju.id',
                    'Mencakup semua subdomainnya. Boleh dikosongkan dulu, tetapi key ditolak di production sampai domainnya diisi.',
                )}
                {!license && (
                    <PeriodField
                        periods={periods}
                        months={months}
                        onMonths={setMonths}
                        hint="Bisa diperpanjang kapan saja tanpa mengganti key."
                        error={errors.months}
                    />
                )}
                <ReasonFields
                    admin={admin}
                    reason={reason}
                    onReason={setReason}
                    code={otp}
                    onCode={setOtp}
                    errors={errors}
                    shown={['edition', 'holder_name', 'holder_email', 'domain', 'months']}
                />
            </FieldGroup>
            <SheetFooter className="flex-row justify-end">
                <Button type="button" variant="outline" onClick={onClose}>
                    Batal
                </Button>
                <Button type="submit" disabled={processing || !canSend(admin, reason, otp)}>
                    {processing && <Spinner />}
                    {license ? 'Simpan perubahan' : 'Buat key'}
                </Button>
            </SheetFooter>
        </form>
    );
}

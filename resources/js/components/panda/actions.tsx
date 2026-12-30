import { CalendarPlus, Eye } from 'lucide-react';
import { useState } from 'react';

import { rupiah } from '@/components/console/money';
import { shortDate } from '@/components/console/time';
import { PasswordField, TextField } from '@/components/fields';
import { Notice } from '@/components/notice';
import { EditionField, FormDialog, TermsField, Total, asOrder } from '@/components/panda/form';
import { PeriodField } from '@/components/panda/license';
import type { Edition, License, Shop } from '@/components/panda/license';
import { Button } from '@/components/ui/button';

const pathOf = (license: License) => `/panda-panel/licenses/${license.id}`;

export function Renew({ license, shop }: { license: License; shop: Shop }) {
    const ended = license.standing === 'expired';

    return (
        <FormDialog
            trigger={
                <Button>
                    <CalendarPlus /> Perpanjang
                </Button>
            }
            title="Perpanjang lisensi"
            description={
                ended
                    ? 'Masa berlaku baru dihitung sejak pembayaran diterima. Key-nya tetap sama.'
                    : `Ditambahkan setelah ${shortDate(license.endsAt)}. Key-nya tetap sama.`
            }
            action={`${pathOf(license)}/renewals`}
            transform={asOrder}
            submit="Buat tagihan"
        >
            {(errors) => <RenewalFields license={license} shop={shop} mayChoose={ended} errors={errors} />}
        </FormDialog>
    );
}

function RenewalFields({
    license,
    shop,
    mayChoose,
    errors,
}: {
    license: License;
    shop: Shop;
    /** Another edition can only be chosen between two periods. */
    mayChoose: boolean;
    errors: Partial<Record<string, string>>;
}) {
    const [edition, setEdition] = useState<Edition>(license.edition);
    const [months, setMonths] = useState('1');

    return (
        <>
            {mayChoose && (
                <EditionField prices={shop.prices} edition={edition} onEdition={setEdition} error={errors.edition} />
            )}
            <PeriodField
                periods={shop.periods}
                months={months}
                onMonths={setMonths}
                hint={`${rupiah(shop.prices[edition])} per bulan.`}
                error={errors.months}
            />
            <Total amount={shop.prices[edition] * Number(months)} />
            <TermsField terms={shop.terms} error={errors.accepted} />
        </>
    );
}

export function Upgrade({ license, shop, amount }: { license: License; shop: Shop; amount: number }) {
    return (
        <FormDialog
            trigger={
                <Button variant="outline" size="sm">
                    Naik ke SaaS
                </Button>
            }
            title="Naik ke SaaS"
            description={`Anda membayar selisih harganya untuk sisa masa berlaku. Key dan tanggal habisnya, ${shortDate(license.endsAt)}, tidak berubah.`}
            action={`${pathOf(license)}/upgrade`}
            transform={asOrder}
            submit="Buat tagihan"
        >
            {(errors) => (
                <>
                    <Total amount={amount} />
                    <TermsField terms={shop.terms} error={errors.accepted} />
                </>
            )}
        </FormDialog>
    );
}

export function ChangeDomain({ license }: { license: License }) {
    return (
        <FormDialog
            trigger={
                <Button variant="outline" size="sm">
                    {license.domain ? 'Ganti domain' : 'Isi domain'}
                </Button>
            }
            title={license.domain ? 'Ganti domain production' : 'Isi domain production'}
            description={
                license.domain
                    ? `Key ini ditolak di ${license.domain} setelah domainnya diganti, dan panel di sana terkunci pada pengecekan berikutnya. Setelah key dipakai di domain baru, penggantian berikutnya baru bisa 14 hari kemudian.`
                    : 'Key ini berlaku di domain itu dan semua subdomainnya. Komputer pengembang dan lingkungan uji tidak perlu didaftarkan.'
            }
            action={`${pathOf(license)}/domain`}
            method="put"
            submit="Simpan domain"
        >
            {(errors) => (
                <TextField
                    label="Domain"
                    name="domain"
                    placeholder="tokomaju.id"
                    autoCapitalize="none"
                    autoComplete="off"
                    spellCheck={false}
                    hint="Tanpa subdomain, supaya semua subdomainnya ikut tercakup."
                    error={errors.domain}
                />
            )}
        </FormDialog>
    );
}

export function RevealKey({ license }: { license: License }) {
    return (
        <FormDialog
            trigger={
                <Button size="sm">
                    <Eye /> Tampilkan key
                </Button>
            }
            title="Tampilkan key lengkap?"
            description="Key ditampilkan satu kali di halaman ini. Siapa pun yang memegangnya bisa mencoba memakainya."
            action={`${pathOf(license)}/key-reveal`}
            submit="Tampilkan key"
        >
            {(errors) => <Password error={errors.current_password} />}
        </FormDialog>
    );
}

export function ReplaceKey({ license }: { license: License }) {
    return (
        <FormDialog
            trigger={
                <Button variant="outline" size="sm">
                    Ganti key
                </Button>
            }
            title="Ganti key?"
            description="Pakai ini bila key bocor atau hilang. Masa berlaku dan domainnya tidak berubah."
            action={`${pathOf(license)}/key`}
            submit="Ganti key"
            destructive
        >
            {(errors) => (
                <>
                    <Notice tone="warning">
                        Key lama langsung tidak dikenal. Panel yang masih memakainya terkunci pada pengecekan berikutnya
                        sampai Anda memasang key baru di berkas .env.
                    </Notice>
                    <Password error={errors.current_password} />
                </>
            )}
        </FormDialog>
    );
}

export function Password({ error }: { error?: string }) {
    return (
        <PasswordField
            label="Password sekarang"
            name="current_password"
            autoComplete="current-password"
            hint="Password yang Anda pakai untuk masuk ke sini."
            error={error}
        />
    );
}

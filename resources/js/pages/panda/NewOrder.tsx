import { Form } from '@inertiajs/react';
import { useState } from 'react';

import type { ConsoleShell } from '@/components/console/types';
import { SubmitButton, TextField } from '@/components/fields';
import { Notice } from '@/components/notice';
import { EditionField, TermsField, Total, asOrder } from '@/components/panda/form';
import { PeriodField } from '@/components/panda/license';
import type { Edition, Shop } from '@/components/panda/license';
import { Card, CardContent } from '@/components/ui/card';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    shop: Shop;
    holderName: string;
}

export default function NewOrder({ shop, holderName }: Props) {
    const [edition, setEdition] = useState<Edition | ''>('');
    const [months, setMonths] = useState('1');

    return (
        <ConsoleLayout
            title="Beli lisensi"
            subtitle="Satu lisensi untuk satu domain production dan semua subdomainnya."
            parent={{ label: 'Panda Panel', href: '/panda-panel' }}
        >
            {shop.open ? (
                <Card className="max-w-2xl">
                    <CardContent>
                        <Form
                            action="/panda-panel/orders"
                            method="post"
                            transform={asOrder}
                            noValidate
                            className="grid gap-6"
                        >
                            {({ errors, processing }) => (
                                <>
                                    <EditionField
                                        prices={shop.prices}
                                        edition={edition}
                                        onEdition={setEdition}
                                        error={errors.edition}
                                    />
                                    <TextField
                                        label="Domain production (boleh diisi nanti)"
                                        name="domain"
                                        placeholder="tokomaju.id"
                                        autoCapitalize="none"
                                        autoComplete="off"
                                        spellCheck={false}
                                        hint="Key ditolak di production sampai domainnya diisi. Komputer pengembang dan lingkungan uji tidak perlu lisensi."
                                        error={errors.domain}
                                    />
                                    <TextField
                                        label="Nama pemegang lisensi"
                                        name="holder_name"
                                        defaultValue={holderName}
                                        hint="Orang atau perusahaan yang tercantum di kontrak."
                                        error={errors.holder_name}
                                    />
                                    <PeriodField
                                        periods={shop.periods}
                                        months={months}
                                        onMonths={setMonths}
                                        hint="Dibayar di muka dan tidak diperpanjang sendiri. Masa berlaku mulai saat pembayaran diterima."
                                        error={errors.months}
                                    />
                                    <Total amount={edition ? shop.prices[edition] * Number(months) : null} />
                                    <TermsField terms={shop.terms} error={errors.accepted} />
                                    {shop.sandbox && <SandboxNotice />}
                                    <div>
                                        <SubmitButton processing={processing}>Buat tagihan</SubmitButton>
                                    </div>
                                </>
                            )}
                        </Form>
                    </CardContent>
                </Card>
            ) : (
                <Notice>Pembelian lisensi Panda Panel belum dibuka.</Notice>
            )}
        </ConsoleLayout>
    );
}

function SandboxNotice() {
    return <Notice tone="warning">Mode uji coba Midtrans: tidak ada uang yang berpindah.</Notice>;
}

import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';

import { AppTile } from '@/components/console/app-tile';
import { rupiah } from '@/components/console/money';
import type { ConsoleShell } from '@/components/console/types';
import { SubmitButton } from '@/components/fields';
import type { GroupKey } from '@/components/landing/catalog';
import { Notice } from '@/components/notice';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { FieldError } from '@/components/ui/field';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    target: string;
    plan: { code: string; area: string; group: GroupKey; active: boolean; price: number | null }[];
    /** Per month, for the steps that have no paid time left. */
    owed: number;
    periods: number[];
}

export default function InstallPlan({ console, target, plan, owed, periods }: Props) {
    const root = `/t/${console.tenant!.slug}`;
    const pending = plan.filter((step) => !step.active);
    const [months, setMonths] = useState(String(periods[0]));
    const back = (
        <Button asChild variant="outline" size="lg">
            <Link href={`${root}/apps`}>Kembali</Link>
        </Button>
    );

    return (
        <ConsoleLayout title={`Aktifkan ${target}`} subtitle="Periksa dulu apa saja yang ikut diaktifkan.">
            <Card className="max-w-xl">
                <CardContent>
                    <ol className="divide-y">
                        {plan.map((step) => (
                            <li key={step.code} className="flex items-center gap-3 py-3 first:pt-0">
                                <AppTile code={step.code} />
                                <span className="min-w-0 flex-1">
                                    <span className="block font-semibold">{step.code}</span>
                                    <span className="block text-sm text-muted-foreground">
                                        {step.area}
                                        {step.price !== null && ` · ${rupiah(step.price)} / bulan`}
                                    </span>
                                </span>
                                <Badge variant={step.active ? 'secondary' : 'default'}>
                                    {step.active ? 'Sudah aktif' : 'Akan diaktifkan'}
                                </Badge>
                            </li>
                        ))}
                    </ol>

                    <Notice className="mt-4">
                        Skema dan hak akses di database tenant disiapkan di latar belakang. Aplikasi bisnisnya masih
                        dibangun, jadi skemanya masih kosong.
                    </Notice>

                    {owed > 0 ? (
                        <Form
                            action={`${root}/billing/invoices`}
                            method="post"
                            noValidate
                            transform={(data) => ({ ...data, app: target, months: Number(months) })}
                            className="mt-5"
                        >
                            {({ processing, errors }) => (
                                <>
                                    <div className="flex flex-wrap items-center justify-between gap-3">
                                        <div className="flex items-center gap-3">
                                            <Label htmlFor="months">Bayar untuk</Label>
                                            <Select value={months} onValueChange={setMonths}>
                                                <SelectTrigger id="months" className="w-32">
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
                                        </div>
                                        <span className="text-xl font-semibold tabular-nums">
                                            {rupiah(owed * Number(months))}
                                        </span>
                                    </div>
                                    {errors.months && <FieldError className="mt-2">{errors.months}</FieldError>}
                                    <div className="mt-5 flex flex-wrap gap-2">
                                        <SubmitButton processing={processing}>Lanjut ke pembayaran</SubmitButton>
                                        {back}
                                    </div>
                                </>
                            )}
                        </Form>
                    ) : (
                        <div className="mt-5 flex flex-wrap gap-2">
                            {pending.length > 0 && (
                                <Button asChild size="lg">
                                    <Link href={`${root}/apps/${target.toLowerCase()}`} method="post" as="button">
                                        Aktifkan {pending.map((step) => step.code).join(' + ')}
                                    </Link>
                                </Button>
                            )}
                            {back}
                        </div>
                    )}
                </CardContent>
            </Card>
        </ConsoleLayout>
    );
}

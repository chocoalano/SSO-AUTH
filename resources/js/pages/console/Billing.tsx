import { Form, Link } from '@inertiajs/react';
import { CalendarClock, Grid2x2, Receipt, Wallet } from 'lucide-react';
import { useState } from 'react';

import { date, invoiceStatuses, rupiah } from '@/components/console/money';
import type { InvoiceStatus } from '@/components/console/money';
import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import type { ConsoleShell } from '@/components/console/types';
import { SubmitButton } from '@/components/fields';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { FieldError } from '@/components/ui/field';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    enabled: boolean;
    payable: boolean;
    subscriptions: { app: string; price: number; endsAt: string; state: 'paid' | 'ending' | 'grace' | 'lapsed' }[];
    invoices: { number: string; status: InvoiceStatus; amount: number; months: number; created_at: string }[];
    periods: number[];
}

const states = {
    paid: { label: 'Aktif', tone: 'success' },
    ending: { label: 'Segera berakhir', tone: 'warning' },
    grace: { label: 'Masa tenggang', tone: 'warning' },
    lapsed: { label: 'Berakhir, akses ditutup', tone: 'danger' },
} as const;

export default function Billing({ console, enabled, payable, subscriptions, invoices, periods }: Props) {
    const root = `/t/${console.tenant!.slug}/billing`;
    const [months, setMonths] = useState('1');

    const running = subscriptions.filter((subscription) => subscription.state !== 'lapsed');
    const nearest = [...running].sort((a, b) => Date.parse(a.endsAt) - Date.parse(b.endsAt))[0];
    const unpaid = invoices.filter((invoice) => invoice.status === 'pending');

    return (
        <ConsoleLayout title="Tagihan" subtitle="Langganan aplikasi dan riwayat pembayaran tenant ini.">
            {!enabled && (
                <Notice className="mb-5">
                    Pembayaran belum diaktifkan, jadi semua aplikasi bisa dipakai tanpa biaya.
                </Notice>
            )}
            {enabled && !payable && (
                <Notice tone="warning" className="mb-5">
                    Pembayaran aktif tetapi Midtrans belum dikonfigurasi. Hubungi pengelola platform.
                </Notice>
            )}

            <Stats>
                <Stat
                    label="Biaya per bulan"
                    value={rupiah(running.reduce((sum, subscription) => sum + subscription.price, 0))}
                    hint="Langganan yang masih berjalan"
                    icon={Wallet}
                />
                <Stat label="Langganan" value={running.length} hint="Aplikasi berbayar" icon={Grid2x2} />
                <Stat
                    label="Berakhir terdekat"
                    value={nearest ? shortDate(nearest.endsAt) : '–'}
                    hint={nearest ? `${nearest.app} · ${states[nearest.state].label}` : 'Belum ada langganan'}
                    icon={CalendarClock}
                    tone={nearest && nearest.state !== 'paid' ? 'warning' : 'default'}
                />
                <Stat
                    label="Belum dibayar"
                    value={rupiah(unpaid.reduce((sum, invoice) => sum + invoice.amount, 0))}
                    hint={unpaid.length === 0 ? 'Tidak ada tagihan terbuka' : `${unpaid.length} tagihan terbuka`}
                    icon={Receipt}
                    tone={unpaid.length === 0 ? 'default' : 'warning'}
                />
            </Stats>

            <Card className="mt-6">
                <CardHeader>
                    <CardTitle>Langganan</CardTitle>
                </CardHeader>
                <CardContent>
                    {subscriptions.length === 0 ? (
                        <p className="text-sm text-muted-foreground">Belum ada aplikasi berbayar.</p>
                    ) : (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Aplikasi</TableHead>
                                    <TableHead className="max-sm:hidden">Harga per bulan</TableHead>
                                    <TableHead>Berlaku sampai</TableHead>
                                    <TableHead className="max-sm:hidden">Status</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {subscriptions.map((subscription) => (
                                    <TableRow key={subscription.app}>
                                        <TableCell className="font-semibold">
                                            {subscription.app}
                                            <span className="block font-normal text-muted-foreground sm:hidden">
                                                {rupiah(subscription.price)}
                                            </span>
                                        </TableCell>
                                        <TableCell className="tabular-nums max-sm:hidden">
                                            {rupiah(subscription.price)}
                                        </TableCell>
                                        <TableCell>
                                            <span className="max-sm:hidden">{date(subscription.endsAt)}</span>
                                            <span className="sm:hidden">{shortDate(subscription.endsAt)}</span>
                                            <StatusBadge
                                                tone={states[subscription.state].tone}
                                                className="mt-1 flex w-fit sm:hidden"
                                            >
                                                {states[subscription.state].label}
                                            </StatusBadge>
                                        </TableCell>
                                        <TableCell className="max-sm:hidden">
                                            <StatusBadge tone={states[subscription.state].tone}>
                                                {states[subscription.state].label}
                                            </StatusBadge>
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    )}
                </CardContent>
                {subscriptions.length > 0 && (
                    <CardFooter>
                        <Form
                            action={`${root}/invoices`}
                            method="post"
                            noValidate
                            transform={(data) => ({ ...data, months: Number(months) })}
                            className="flex flex-wrap items-center gap-3"
                        >
                            {({ processing, errors }) => (
                                <>
                                    <Label htmlFor="months">Perpanjang</Label>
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
                                    <SubmitButton processing={processing} size="default">
                                        Buat tagihan
                                    </SubmitButton>
                                    {errors.months && <FieldError>{errors.months}</FieldError>}
                                </>
                            )}
                        </Form>
                    </CardFooter>
                )}
            </Card>

            <Card className="mt-5">
                <CardHeader>
                    <CardTitle>Riwayat tagihan</CardTitle>
                </CardHeader>
                <CardContent>
                    {invoices.length === 0 ? (
                        <p className="text-sm text-muted-foreground">Belum ada tagihan.</p>
                    ) : (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Nomor</TableHead>
                                    <TableHead className="max-sm:hidden">Tanggal</TableHead>
                                    <TableHead className="text-right">Jumlah</TableHead>
                                    <TableHead className="max-sm:hidden">Status</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {invoices.map((invoice) => (
                                    <TableRow key={invoice.number}>
                                        <TableCell className="max-sm:break-all max-sm:whitespace-normal">
                                            <Link
                                                href={`${root}/invoices/${invoice.number}`}
                                                className="font-medium underline-offset-4 hover:underline"
                                            >
                                                {invoice.number}
                                            </Link>
                                            <span className="block text-muted-foreground sm:hidden">
                                                {shortDate(invoice.created_at)}
                                            </span>
                                        </TableCell>
                                        <TableCell className="max-sm:hidden">{date(invoice.created_at)}</TableCell>
                                        <TableCell className="text-right font-semibold tabular-nums">
                                            {rupiah(invoice.amount)}
                                            <StatusBadge
                                                tone={invoiceStatuses[invoice.status].tone}
                                                className="mt-1 ml-auto flex w-fit sm:hidden"
                                            >
                                                {invoiceStatuses[invoice.status].label}
                                            </StatusBadge>
                                        </TableCell>
                                        <TableCell className="max-sm:hidden">
                                            <StatusBadge tone={invoiceStatuses[invoice.status].tone}>
                                                {invoiceStatuses[invoice.status].label}
                                            </StatusBadge>
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    )}
                </CardContent>
            </Card>

            <Card className="mt-5">
                <CardHeader>
                    <CardTitle>Cara kerja tagihan</CardTitle>
                </CardHeader>
                <CardContent>
                    <dl className="grid gap-5 text-sm sm:grid-cols-2 lg:grid-cols-4">
                        {[
                            ['Prabayar per aplikasi', 'Anda hanya membayar aplikasi berbayar yang dipakai.'],
                            [`Pilihan ${periods.join(', ')} bulan`, 'Tentukan lamanya saat membuat tagihan.'],
                            ['Masa tenggang 7 hari', 'Akses tetap terbuka selama masa ini setelah langganan habis.'],
                            ['Dibayar lewat Midtrans', 'Status tagihan mengikuti konfirmasi dari Midtrans.'],
                        ].map(([term, detail]) => (
                            <div key={term}>
                                <dt className="font-medium">{term}</dt>
                                <dd className="mt-1 text-muted-foreground">{detail}</dd>
                            </div>
                        ))}
                    </dl>
                </CardContent>
            </Card>
        </ConsoleLayout>
    );
}

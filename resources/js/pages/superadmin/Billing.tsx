import { Link } from '@inertiajs/react';
import { CircleDollarSign, Clock, Receipt, Repeat } from 'lucide-react';

import { Stat, Stats } from '@/components/console/stat';
import { invoiceStatuses, rupiah } from '@/components/console/money';
import type { InvoiceStatus } from '@/components/console/money';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { RevenueChart, monthLabel } from '@/components/superadmin/charts';
import { ListToolbar, PageFooter, useServerFilter } from '@/components/superadmin/list';
import { Blank, when } from '@/components/superadmin/parts';
import type { Admin, Paginated } from '@/components/superadmin/types';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Row {
    number: string;
    tenant: { name: string; slug: string } | null;
    status: InvoiceStatus;
    amount: number;
    months: number;
    paymentType: string | null;
    createdAt: string;
    paidAt: string | null;
}

interface Props {
    admin: Admin;
    paymentsEnabled: boolean;
    canPay: boolean;
    invoices: Paginated<Row>;
    revenue: { month: string; amount: number }[];
    revenueByApp: { month: string; app: string; amount: number }[];
    stats: { paid: number; pending: number; pendingAmount: number; subscriptions: number };
    filters: { q: string | null; status: string | null };
}

export default function Billing({ paymentsEnabled, canPay, invoices, revenue, revenueByApp, stats, filters }: Props) {
    const state = useServerFilter('/superadmin/billing', 'status', filters);
    const total = revenue.reduce((sum, row) => sum + row.amount, 0);

    return (
        <SuperadminLayout
            title="Tagihan"
            subtitle="Pemasukan, tagihan tenant, dan langganan aplikasi di seluruh platform."
        >
            <div className="grid gap-6">
                {!paymentsEnabled && (
                    <Notice tone="info">
                        Pembayaran belum diwajibkan, jadi aplikasi diaktifkan tanpa tagihan. Tagihan di bawah hanya yang
                        sempat dibuat.
                    </Notice>
                )}
                {paymentsEnabled && !canPay && (
                    <Notice tone="warning" title="Penyedia pembayaran belum disiapkan">
                        Pembayaran diwajibkan tetapi tenant belum bisa membayar. Lengkapi kunci penyedia pembayaran di
                        konfigurasi server.
                    </Notice>
                )}

                <Stats>
                    <Stat
                        label="Pemasukan setahun"
                        value={rupiah(total)}
                        icon={CircleDollarSign}
                        hint={`${stats.paid} tagihan lunas`}
                    />
                    <Stat
                        label="Menunggu pembayaran"
                        value={rupiah(stats.pendingAmount)}
                        icon={Clock}
                        tone={stats.pending > 0 ? 'warning' : 'default'}
                        hint={`${stats.pending} tagihan`}
                    />
                    <Stat
                        label="Langganan berjalan"
                        value={stats.subscriptions}
                        icon={Repeat}
                        hint="Aplikasi yang sedang dibayar"
                    />
                    <Stat label="Tagihan lunas" value={stats.paid} icon={Receipt} hint="Sepanjang waktu" />
                </Stats>

                <RevenueChart rows={revenue} format={rupiah} />

                {revenueByApp.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Pemasukan per aplikasi</CardTitle>
                            <CardDescription>
                                Baris tagihan lunas setahun terakhir, dibagi menurut aplikasi dan bulan pembayarannya.
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>Bulan</TableHead>
                                        <TableHead>Aplikasi</TableHead>
                                        <TableHead className="text-right">Jumlah</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {revenueByApp.map((row) => (
                                        <TableRow key={`${row.month}-${row.app}`}>
                                            <TableCell>{monthLabel(row.month)}</TableCell>
                                            <TableCell className="font-medium">{row.app}</TableCell>
                                            <TableCell className="text-right tabular-nums">
                                                {rupiah(row.amount)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}

                <ListToolbar
                    state={state}
                    placeholder="Cari nomor tagihan"
                    tabs={[
                        { value: 'all', label: 'Semua' },
                        { value: 'pending', label: 'Belum dibayar' },
                        { value: 'paid', label: 'Lunas' },
                        { value: 'failed', label: 'Gagal' },
                        { value: 'expired', label: 'Kedaluwarsa' },
                        { value: 'refunded', label: 'Dikembalikan' },
                    ]}
                />

                {invoices.data.length === 0 ? (
                    <Blank icon={Receipt} title="Tidak ada tagihan yang cocok">
                        Ubah kata kunci atau filter di atas.
                    </Blank>
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Nomor</TableHead>
                                        <TableHead>Tenant</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="text-right">Jumlah</TableHead>
                                        <TableHead className="hidden pr-4 text-right lg:table-cell">Dibuat</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {invoices.data.map((invoice) => (
                                        <TableRow key={invoice.number}>
                                            <TableCell className="pl-4">
                                                <span className="font-mono text-xs">{invoice.number}</span>
                                                <span className="block text-xs text-muted-foreground">
                                                    {invoice.months} bulan
                                                </span>
                                            </TableCell>
                                            <TableCell>
                                                {invoice.tenant ? (
                                                    <Link
                                                        href={`/superadmin/tenants/${invoice.tenant.slug}`}
                                                        className="underline-offset-4 hover:underline"
                                                    >
                                                        {invoice.tenant.name}
                                                    </Link>
                                                ) : (
                                                    '—'
                                                )}
                                            </TableCell>
                                            <TableCell>
                                                <StatusBadge tone={invoiceStatuses[invoice.status].tone}>
                                                    {invoiceStatuses[invoice.status].label}
                                                </StatusBadge>
                                            </TableCell>
                                            <TableCell className="text-right tabular-nums">
                                                {rupiah(invoice.amount)}
                                            </TableCell>
                                            <TableCell className="hidden pr-4 text-right text-muted-foreground lg:table-cell">
                                                {when(invoice.createdAt)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
                <PageFooter page={invoices} noun="tagihan" />
            </div>
        </SuperadminLayout>
    );
}

import { Link } from '@inertiajs/react';

import { date, invoiceStatuses, rupiah } from '@/components/console/money';
import type { InvoiceStatus } from '@/components/console/money';
import type { ConsoleShell } from '@/components/console/types';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableFooter, TableRow } from '@/components/ui/table';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    invoice: { number: string; status: InvoiceStatus; amount: number; months: number; created_at: string };
    lines: { app_code: string; monthly_amount: number }[];
    payable: boolean;
    sandbox: boolean;
}

export default function Invoice({ console, invoice, lines, payable, sandbox }: Props) {
    const root = `/t/${console.tenant!.slug}/billing`;
    const status = invoiceStatuses[invoice.status];

    return (
        <ConsoleLayout title="Tagihan" subtitle={`${invoice.number} · ${date(invoice.created_at)}`}>
            <Card className="max-w-xl">
                <CardHeader>
                    <CardTitle>{invoice.number}</CardTitle>
                    <CardDescription>{date(invoice.created_at)}</CardDescription>
                    <CardAction>
                        <StatusBadge tone={status.tone}>{status.label}</StatusBadge>
                    </CardAction>
                </CardHeader>
                <CardContent>
                    <Table>
                        <TableBody>
                            {lines.map((line) => (
                                <TableRow key={line.app_code}>
                                    <TableCell className="pl-0">
                                        <span className="font-semibold">{line.app_code}</span>{' '}
                                        <span className="text-muted-foreground">
                                            {rupiah(line.monthly_amount)} × {invoice.months} bulan
                                        </span>
                                    </TableCell>
                                    <TableCell className="pr-0 text-right tabular-nums">
                                        {rupiah(line.monthly_amount * invoice.months)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                        <TableFooter className="bg-transparent">
                            <TableRow>
                                <TableCell className="pl-0 font-semibold">Total</TableCell>
                                <TableCell className="pr-0 text-right text-lg font-semibold tabular-nums">
                                    {rupiah(invoice.amount)}
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    </Table>

                    {invoice.status === 'pending' && sandbox && payable && (
                        <Notice tone="warning" className="mt-4">
                            Mode uji coba Midtrans: tidak ada uang yang berpindah.
                        </Notice>
                    )}

                    <div className="mt-5 flex flex-wrap gap-2">
                        {invoice.status === 'pending' && (
                            <>
                                {payable && (
                                    <Button asChild>
                                        <Link
                                            href={`${root}/invoices/${invoice.number}/payment`}
                                            method="post"
                                            as="button"
                                        >
                                            Bayar dengan Midtrans
                                        </Link>
                                    </Button>
                                )}
                                <Button asChild variant="secondary">
                                    <Link
                                        href={`${root}/invoices/${invoice.number}/status`}
                                        method="post"
                                        as="button"
                                        preserveScroll
                                    >
                                        Cek status
                                    </Link>
                                </Button>
                            </>
                        )}
                        <Button asChild variant="outline">
                            <Link href={root}>Semua tagihan</Link>
                        </Button>
                    </div>
                </CardContent>
            </Card>
        </ConsoleLayout>
    );
}

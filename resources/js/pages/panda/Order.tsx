import { Link } from '@inertiajs/react';
import { Download } from 'lucide-react';

import { date, rupiah } from '@/components/console/money';
import { clock, shortDate } from '@/components/console/time';
import type { ConsoleShell } from '@/components/console/types';
import { Notice } from '@/components/notice';
import type { Shop } from '@/components/panda/license';
import { OrderBadge } from '@/components/panda/order';
import type { Order as OrderRow } from '@/components/panda/order';
import { Button } from '@/components/ui/button';
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    shop: Shop;
    order: OrderRow;
}

export default function Order({ shop, order }: Props) {
    const path = `/panda-panel/orders/${order.number}`;
    const license = order.licenseId === null ? null : `/panda-panel/licenses/${order.licenseId}`;
    const applied = order.status === 'paid' && !order.review;
    /** Only part of the money went back, so the license is still there. */
    const reduced = order.status === 'paid' && order.review === 'reversed';
    const payable = order.payable && shop.open;
    const unpaid = !order.review && order.status !== 'paid' && order.status !== 'refunded';

    return (
        <ConsoleLayout
            title="Tagihan"
            subtitle={order.description}
            parent={{ label: 'Panda Panel', href: '/panda-panel' }}
        >
            <Card className="max-w-xl">
                <CardHeader>
                    <CardTitle className="break-all">{order.number}</CardTitle>
                    <CardDescription>{date(order.createdAt)}</CardDescription>
                    <CardAction>
                        <OrderBadge order={order} />
                    </CardAction>
                </CardHeader>
                <CardContent className="grid gap-5">
                    <dl className="grid gap-3 text-sm">
                        <Line label="Untuk">{order.description}</Line>
                        <Line label="Domain">{order.domain ?? 'Diisi nanti'}</Line>
                        <Line label="Pemegang lisensi">{order.buyerName}</Line>
                        {order.paidAt && (
                            <Line label="Dibayar">
                                {shortDate(order.paidAt)}, {clock(order.paidAt)}
                            </Line>
                        )}
                        {order.returnedAmount > 0 && order.status !== 'refunded' && (
                            <Line label="Sudah dikembalikan">{rupiah(order.returnedAmount)}</Line>
                        )}
                        <div className="flex items-baseline justify-between gap-4 border-t pt-3">
                            <dt className="font-semibold">Total</dt>
                            <dd className="text-lg font-semibold tabular-nums">{rupiah(order.amount)}</dd>
                        </div>
                    </dl>

                    {applied && (
                        <Notice tone="success" title="Pembayaran diterima">
                            {license
                                ? 'Key dan masa berlakunya ada di halaman lisensi.'
                                : 'Lisensinya sudah diperbarui.'}
                        </Notice>
                    )}
                    {reduced && (
                        <Notice tone="warning" title="Sebagian uangnya dikembalikan">
                            Midtrans mengembalikan sebagian pembayaran ini. Kami sedang memeriksanya, dan lisensinya
                            tetap berlaku selama itu.
                        </Notice>
                    )}
                    {order.review && !reduced && order.status !== 'refunded' && (
                        <Notice tone="warning" title="Pembayaran sedang kami periksa">
                            Uangnya sudah masuk, tetapi belum bisa diterapkan ke lisensi. Kami kabari lewat email; Anda
                            tidak perlu membayar lagi.
                        </Notice>
                    )}
                    {payable && (
                        <p className="text-sm text-muted-foreground">
                            Bayar sebelum {shortDate(order.payableUntil)}, {clock(order.payableUntil)}. Lewat dari itu
                            tagihannya batal sendiri.
                        </p>
                    )}
                    {order.payable && !shop.open && (
                        <Notice tone="warning" title="Pembayaran sedang ditutup">
                            Tagihan ini belum bisa dibayar. Bila pembayaran dibuka lagi sebelum{' '}
                            {shortDate(order.payableUntil)}, {clock(order.payableUntil)}, Anda bisa membayarnya di sini;
                            setelah itu tagihannya batal sendiri.
                        </Notice>
                    )}
                    {unpaid && !order.payable && (
                        <Notice>
                            Tagihan ini sudah tidak bisa dibayar. Kalau Anda sudah terlanjur membayarnya, tekan “Cek
                            status”.
                        </Notice>
                    )}
                    {order.sandbox && (
                        <Notice tone="warning">Mode uji coba Midtrans: tidak ada uang yang berpindah.</Notice>
                    )}

                    <div className="flex flex-wrap gap-2">
                        {(applied || reduced) && license && (
                            <Button asChild>
                                <Link href={license}>Buka lisensi</Link>
                            </Button>
                        )}
                        {payable && (
                            <Button asChild>
                                <Link href={`${path}/payment`} method="post" as="button">
                                    Bayar dengan Midtrans
                                </Link>
                            </Button>
                        )}
                        {unpaid && (
                            <Button asChild variant="secondary">
                                <Link href={`${path}/status`} method="post" as="button" preserveScroll>
                                    Cek status
                                </Link>
                            </Button>
                        )}
                        {unpaid && !order.payable && shop.open && (
                            <Button asChild variant="outline">
                                <Link href={license ?? '/panda-panel/orders/create'}>
                                    {license ? 'Buka lisensi' : 'Buat tagihan baru'}
                                </Link>
                            </Button>
                        )}
                        <Button asChild variant="outline">
                            <a href={`${path}/contract`} download>
                                <Download /> Unduh kontrak
                            </a>
                        </Button>
                    </div>
                </CardContent>
            </Card>
        </ConsoleLayout>
    );
}

function Line({ label, children }: { label: string; children: React.ReactNode }) {
    return (
        <div className="flex items-baseline justify-between gap-4">
            <dt className="shrink-0 text-muted-foreground">{label}</dt>
            <dd className="min-w-0 text-right font-medium break-words">{children}</dd>
        </div>
    );
}

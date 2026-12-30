import { Link } from '@inertiajs/react';
import { ArrowRight, KeyRound, Plus } from 'lucide-react';

import { rupiah } from '@/components/console/money';
import { clock, shortDate } from '@/components/console/time';
import type { ConsoleShell } from '@/components/console/types';
import { Notice } from '@/components/notice';
import { EDITIONS, StandingBadge } from '@/components/panda/license';
import type { License, Shop } from '@/components/panda/license';
import { OrderBadge } from '@/components/panda/order';
import type { Order } from '@/components/panda/order';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    shop: Shop;
    now: number;
    licenses: License[];
    /** Only the ones that wait for the buyer or the seller. */
    orders: Order[];
}

export default function Licenses({ console, shop, now, licenses, orders }: Props) {
    const buy = shop.open && (
        <Button asChild>
            <Link href="/panda-panel/orders/create">
                <Plus /> Beli lisensi
            </Link>
        </Button>
    );

    return (
        <ConsoleLayout
            title="Panda Panel"
            subtitle="Lisensi untuk aplikasi Laravel Anda yang memakai package Panda Panel."
            actions={licenses.length > 0 && buy}
        >
            <div className="grid gap-5">
                {orders.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Tagihan terbuka</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <ul className="divide-y">
                                {orders.map((order) => {
                                    const payable = order.payable && shop.open;

                                    return (
                                        <li
                                            key={order.number}
                                            className="flex flex-wrap items-center justify-between gap-3 py-3 first:pt-0 last:pb-0"
                                        >
                                            <div className="min-w-0 text-sm">
                                                <p className="font-medium">
                                                    {order.description}
                                                    {order.domain && ` · ${order.domain}`}
                                                </p>
                                                <p className="text-muted-foreground">
                                                    {rupiah(order.amount)}
                                                    {payable &&
                                                        ` · bayar sebelum ${shortDate(order.payableUntil)}, ${clock(order.payableUntil)}`}
                                                </p>
                                            </div>
                                            <div className="flex items-center gap-2">
                                                <OrderBadge order={order} />
                                                <Button asChild size="sm" variant={payable ? 'default' : 'outline'}>
                                                    <Link href={`/panda-panel/orders/${order.number}`}>
                                                        {payable ? 'Bayar' : 'Lihat'}
                                                    </Link>
                                                </Button>
                                            </div>
                                        </li>
                                    );
                                })}
                            </ul>
                        </CardContent>
                    </Card>
                )}

                {!shop.open && licenses.length > 0 && (
                    <Notice>
                        Pembelian dan perpanjangan belum dibuka. Lisensi yang ada tetap bisa diurus di sini.
                    </Notice>
                )}

                {licenses.length === 0 ? (
                    <Empty className="border border-dashed">
                        <EmptyHeader>
                            <EmptyMedia variant="icon">
                                <KeyRound />
                            </EmptyMedia>
                            <EmptyTitle>Belum ada lisensi</EmptyTitle>
                            <EmptyDescription>
                                {shop.open
                                    ? 'Satu lisensi untuk satu domain production dan semua subdomainnya. Komputer pengembang dan lingkungan uji tidak perlu lisensi.'
                                    : `Pembelian belum dibuka. Lisensi yang dibuatkan untuk ${console.user.email} muncul di sini.`}
                            </EmptyDescription>
                        </EmptyHeader>
                        {buy && <EmptyContent>{buy}</EmptyContent>}
                    </Empty>
                ) : (
                    <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                        {licenses.map((license) => (
                            <li key={license.id}>
                                <Link
                                    href={`/panda-panel/licenses/${license.id}`}
                                    className="group block h-full rounded-xl"
                                >
                                    <Card className="h-full gap-5 transition group-hover:border-primary/40 group-hover:shadow-md">
                                        <CardHeader className="flex items-start justify-between gap-3">
                                            <div className="min-w-0">
                                                <h2 className="truncate font-semibold">
                                                    {license.domain ?? 'Domain belum diisi'}
                                                </h2>
                                                <p className="truncate text-sm text-muted-foreground">
                                                    {license.holderName}
                                                </p>
                                            </div>
                                            <StandingBadge license={license} now={now} />
                                        </CardHeader>
                                        <CardContent className="mt-auto flex-row items-center justify-between border-t pt-4 text-sm">
                                            <span className="text-muted-foreground">
                                                {EDITIONS[license.edition].label}, sampai {shortDate(license.endsAt)}
                                            </span>
                                            <ArrowRight className="size-4 shrink-0 transition group-hover:translate-x-1" />
                                        </CardContent>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
        </ConsoleLayout>
    );
}

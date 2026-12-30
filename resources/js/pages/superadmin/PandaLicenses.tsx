import { Link } from '@inertiajs/react';
import { Ban, CalendarX, Clock, KeyRound, Plus } from 'lucide-react';
import { useState } from 'react';

import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import { Notice } from '@/components/notice';
import { EDITIONS, StandingBadge } from '@/components/panda/license';
import type { License, Refund } from '@/components/panda/license';
import { ListToolbar, PageFooter, useServerFilter } from '@/components/superadmin/list';
import { LicenseSheet } from '@/components/superadmin/panda-license';
import { OrderList } from '@/components/superadmin/panda-orders';
import type { ReviewedOrder } from '@/components/superadmin/panda-orders';
import { Blank } from '@/components/superadmin/parts';
import type { Admin, Paginated } from '@/components/superadmin/types';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    licenses: Paginated<License>;
    /** The licenses on this page that were paid for with play money. */
    trials: number[];
    counts: { all: number; active: number; ending: number; expired: number; revoked: number };
    /** Payments that could not be applied by themselves. */
    reviews: ReviewedOrder[];
    /** The ones that still have to be sent. */
    refunds: (Refund & { id: number; panda_license_id: number })[];
    periods: number[];
    filters: { q: string | null; status: string | null };
}

export default function PandaLicenses({ admin, licenses, trials, counts, reviews, refunds, periods, filters }: Props) {
    const [adding, setAdding] = useState(false);
    const state = useServerFilter('/superadmin/panda-licenses', 'status', filters);

    return (
        <SuperadminLayout
            title="Panda Panel Key"
            subtitle="License key untuk aplikasi Laravel yang memakai package Panda Panel: pemegang, domain, dan masa berlakunya."
            actions={
                <Button size="sm" onClick={() => setAdding(true)}>
                    <Plus /> Buat key
                </Button>
            }
        >
            <div className="grid gap-6">
                <Stats>
                    <Stat label="Berlaku" value={counts.active} icon={KeyRound} hint={`${counts.all} pernah dibuat`} />
                    <Stat
                        label="Segera habis"
                        value={counts.ending}
                        icon={Clock}
                        tone={counts.ending > 0 ? 'warning' : 'default'}
                        hint="Dalam 14 hari ke depan"
                    />
                    <Stat
                        label="Habis"
                        value={counts.expired}
                        icon={CalendarX}
                        tone={counts.expired > 0 ? 'danger' : 'default'}
                        hint="Perlu diperpanjang"
                    />
                    <Stat label="Dicabut" value={counts.revoked} icon={Ban} hint="Dihentikan superadmin" />
                </Stats>

                {refunds.length > 0 && (
                    <Notice tone="warning" title={`${refunds.length} refund menunggu`}>
                        <ul className="grid gap-1">
                            {refunds.map((refund) => (
                                <li key={refund.id}>
                                    <Link
                                        href={`/superadmin/panda-licenses/${refund.panda_license_id}`}
                                        className="underline underline-offset-4"
                                    >
                                        Lisensi #{refund.panda_license_id}
                                    </Link>{' '}
                                    dari {refund.buyer_email}, diajukan {shortDate(refund.created_at)}
                                </li>
                            ))}
                        </ul>
                    </Notice>
                )}

                {reviews.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Pembayaran perlu ditinjau</CardTitle>
                            <CardDescription>
                                Uangnya masuk atau kembali, tetapi lisensinya belum disesuaikan.
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
                            <OrderList admin={admin} orders={reviews} />
                        </CardContent>
                    </Card>
                )}

                <ListToolbar
                    state={state}
                    placeholder="Cari pemegang atau domain"
                    tabs={[
                        { value: 'all', label: 'Semua', count: counts.all },
                        { value: 'active', label: 'Berlaku', count: counts.active },
                        { value: 'ending', label: 'Segera habis', count: counts.ending },
                        { value: 'expired', label: 'Habis', count: counts.expired },
                        { value: 'revoked', label: 'Dicabut', count: counts.revoked },
                    ]}
                />

                {licenses.data.length === 0 ? (
                    counts.all === 0 ? (
                        <Blank icon={KeyRound} title="Belum ada key">
                            Buat key pertama, lalu kirimkan ke pembeli untuk dipasang di berkas .env aplikasinya.
                        </Blank>
                    ) : (
                        <Blank icon={KeyRound} title="Tidak ada key yang cocok">
                            Ubah kata kunci atau filter di atas.
                        </Blank>
                    )
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Pemegang</TableHead>
                                        <TableHead className="hidden md:table-cell">Domain</TableHead>
                                        <TableHead className="hidden sm:table-cell">Varian</TableHead>
                                        <TableHead className="hidden lg:table-cell">Key</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="hidden text-right sm:table-cell">Sampai</TableHead>
                                        <TableHead className="hidden text-right xl:table-cell">Dicek</TableHead>
                                        <TableHead className="pr-4">
                                            <span className="sr-only">Buka</span>
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {licenses.data.map((license) => (
                                        <TableRow key={license.id}>
                                            <TableCell className="max-w-44 pl-4 sm:max-w-64">
                                                <Link
                                                    href={`/superadmin/panda-licenses/${license.id}`}
                                                    className="block min-w-0"
                                                >
                                                    <span className="block truncate font-medium">
                                                        {license.holderName}
                                                    </span>
                                                    <span className="block truncate text-xs text-muted-foreground">
                                                        {license.holderEmail}
                                                    </span>
                                                </Link>
                                            </TableCell>
                                            <TableCell className="hidden max-w-56 truncate md:table-cell">
                                                {license.domain ?? (
                                                    <span className="text-muted-foreground">Belum diisi</span>
                                                )}
                                            </TableCell>
                                            <TableCell className="hidden sm:table-cell">
                                                {EDITIONS[license.edition].label}
                                            </TableCell>
                                            <TableCell className="hidden font-mono text-xs text-muted-foreground lg:table-cell">
                                                …{license.keyHint}
                                            </TableCell>
                                            <TableCell>
                                                <div className="flex flex-wrap gap-1.5">
                                                    <StandingBadge license={license} now={admin.now} />
                                                    {trials.includes(license.id) && (
                                                        <StatusBadge tone="neutral">Uji coba</StatusBadge>
                                                    )}
                                                    {license.mismatchedAt && (
                                                        <StatusBadge tone="warning">Dipakai di domain lain</StatusBadge>
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell className="hidden text-right tabular-nums sm:table-cell">
                                                {shortDate(license.endsAt)}
                                            </TableCell>
                                            <TableCell className="hidden text-right text-muted-foreground xl:table-cell">
                                                {license.lastCheckedAt ? shortDate(license.lastCheckedAt) : 'Belum'}
                                            </TableCell>
                                            <TableCell className="pr-4 text-right">
                                                <Button asChild variant="outline" size="sm">
                                                    <Link
                                                        href={`/superadmin/panda-licenses/${license.id}`}
                                                        aria-label={`Lihat lisensi ${license.holderName}`}
                                                    >
                                                        Lihat
                                                    </Link>
                                                </Button>
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
                <PageFooter page={licenses} noun="key" />
            </div>

            <LicenseSheet admin={admin} periods={periods} open={adding} onOpenChange={setAdding} />
        </SuperadminLayout>
    );
}

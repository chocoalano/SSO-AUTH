import { Link, usePage } from '@inertiajs/react';
import { Ban, CalendarPlus, CircleCheck, Eye, Pencil, RefreshCw } from 'lucide-react';
import { useState } from 'react';

import { Notice } from '@/components/notice';
import { EDITIONS, ENV_NAME, PeriodField, StandingBadge, daysLeft } from '@/components/panda/license';
import type { License, Refund } from '@/components/panda/license';
import type { Order } from '@/components/panda/order';
import { Change, ChangeDialog } from '@/components/superadmin/change';
import { CodeBlock } from '@/components/superadmin/code';
import { LicenseSheet } from '@/components/superadmin/panda-license';
import { OrderList, RefundPanel } from '@/components/superadmin/panda-orders';
import type { BankAccount } from '@/components/superadmin/panda-orders';
import { Fact, Facts, Timeline, when } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    license: License;
    /** The account that looks after it, once its holder has opened it. */
    owner: { id: number; name: string; email: string } | null;
    orders: Order[];
    refund: Refund | null;
    destination: BankAccount | null;
    history: EventRow[];
    periods: number[];
}

export default function PandaLicense({ admin, license, owner, orders, refund, destination, history, periods }: Props) {
    /** Only right after the key was made or asked for. */
    const { licenseKey } = usePage().flash;
    const [editing, setEditing] = useState(false);
    const [extending, setExtending] = useState(false);
    const [unit, setUnit] = useState<'months' | 'days'>('months');
    const [months, setMonths] = useState('12');
    const [days, setDays] = useState('');
    const path = `/superadmin/panda-licenses/${license.id}`;

    return (
        <SuperadminLayout
            title={license.holderName}
            subtitle={license.domain ?? 'Domain belum diisi'}
            parent={{ label: 'Panda Panel Key', href: '/superadmin/panda-licenses' }}
            actions={
                <>
                    <Button variant="outline" size="sm" onClick={() => setEditing(true)}>
                        <Pencil /> Ubah
                    </Button>
                    <Button
                        variant="outline"
                        size="sm"
                        onClick={() => {
                            setUnit('months');
                            setMonths('12');
                            setDays('');
                            setExtending(true);
                        }}
                    >
                        <CalendarPlus /> Perpanjang
                    </Button>
                    <Change
                        admin={admin}
                        everyTime
                        label="Tampilkan key"
                        icon={Eye}
                        title="Tampilkan key lengkap?"
                        description="Key ditampilkan satu kali di halaman ini. Pastikan yang memintanya memang pemegang lisensi."
                        method="post"
                        url={`${path}/key-reveal`}
                    />
                    <Change
                        admin={admin}
                        label="Ganti key"
                        icon={RefreshCw}
                        title="Ganti key lisensi ini?"
                        description="Key lama langsung tidak dikenal. Situs yang memakainya terkunci pada pengecekan berikutnya, paling lambat 24 jam bila bisa menghubungi server ini, sampai pembeli memasang key baru."
                        method="post"
                        url={`${path}/key`}
                    />
                    {license.revokedAt ? (
                        <Change
                            admin={admin}
                            label="Pulihkan"
                            icon={CircleCheck}
                            title="Pulihkan key ini?"
                            description="Key diterima lagi sampai masa berlakunya habis. Tanggal habisnya tidak berubah."
                            method="delete"
                            url={`${path}/revocation`}
                        />
                    ) : (
                        <Change
                            admin={admin}
                            label="Cabut"
                            icon={Ban}
                            destructive
                            title="Cabut key ini?"
                            description="Panel production pembeli terkunci pada pengecekan berikutnya: paling lambat 24 jam, atau 14 hari bila situsnya tidak bisa menghubungi server ini."
                            method="post"
                            url={`${path}/revocation`}
                        />
                    )}
                </>
            }
        >
            <div className="grid gap-6">
                {license.revokedAt && (
                    <Notice tone="danger" title="Key dicabut">
                        Sejak {when(license.revokedAt)}. Key ini ditolak di semua domain.
                    </Notice>
                )}
                {!license.domain && (
                    <Notice tone="warning" title="Domain belum diisi">
                        Key ini ditolak di production sampai domainnya diisi lewat tombol Ubah.
                    </Notice>
                )}
                {license.mismatchedAt && (
                    <Notice tone="warning" title="Key pernah dipakai di domain lain">
                        Terakhir di {license.mismatchedHost} pada {when(license.mismatchedAt)}, dan ditolak. Bila
                        pemegangnya tidak mengenal domain itu, key mungkin bocor: ganti key.
                    </Notice>
                )}

                {refund && <RefundPanel admin={admin} path={path} refund={refund} destination={destination} />}

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle>Lisensi</CardTitle>
                            <CardDescription>Siapa yang memakai key ini dan sampai kapan.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <Facts>
                                <Fact label="Status">
                                    <StandingBadge license={license} now={admin.now} />
                                </Fact>
                                <Fact label="Varian">{EDITIONS[license.edition].label}</Fact>
                                <Fact label="Email pemegang">{license.holderEmail}</Fact>
                                <Fact label="Akun yang mengurus">
                                    {owner ? (
                                        <Link
                                            href={`/superadmin/users/${owner.id}`}
                                            className="underline underline-offset-4"
                                        >
                                            {owner.name}
                                        </Link>
                                    ) : (
                                        'Belum ada'
                                    )}
                                </Fact>
                                <Fact label="Mulai">{when(license.startsAt)}</Fact>
                                <Fact label="Berlaku sampai">{when(license.endsAt)}</Fact>
                                <Fact label="Domain production">{license.domain ?? '—'}</Fact>
                                <Fact label="Terakhir dicek">{when(license.lastCheckedAt)}</Fact>
                                <Fact label="Dicek dari">{license.lastCheckedHost ?? '—'}</Fact>
                                <Fact label="Versi package">{license.lastCheckedVersion ?? '—'}</Fact>
                            </Facts>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle>Untuk pembeli</CardTitle>
                            <CardDescription>
                                Baris yang dipasang di berkas .env aplikasi Laravel yang memakai Panda Panel.
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="grid gap-3">
                            {typeof licenseKey === 'string' ? (
                                <>
                                    <CodeBlock file=".env" code={`${ENV_NAME}=${licenseKey}`} />
                                    <p className="text-sm text-muted-foreground">
                                        Salin sekarang. Key lengkap hilang begitu halaman ini ditinggalkan atau dimuat
                                        ulang.
                                    </p>
                                </>
                            ) : (
                                <>
                                    <p className="rounded-lg border bg-muted/40 p-3 font-mono text-xs break-all">
                                        {ENV_NAME}=panda_••••••••{license.keyHint}
                                    </p>
                                    <p className="text-sm text-muted-foreground">
                                        Pilih “Tampilkan key” untuk menyalin key lengkapnya.
                                    </p>
                                </>
                            )}
                        </CardContent>
                    </Card>
                </div>

                {orders.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Tagihan</CardTitle>
                            <CardDescription>Yang dibuat pembeli untuk lisensi ini.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <OrderList admin={admin} orders={orders} />
                        </CardContent>
                    </Card>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle>Riwayat</CardTitle>
                        <CardDescription>Sepuluh tindakan terakhir, lengkap dengan alasannya.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <Timeline events={history} />
                    </CardContent>
                </Card>
            </div>

            <LicenseSheet admin={admin} license={license} periods={periods} open={editing} onOpenChange={setEditing} />
            <ChangeDialog
                admin={admin}
                open={extending}
                onOpenChange={setExtending}
                title="Perpanjang lisensi?"
                description="Pembeli tidak perlu mengganti apa pun di aplikasinya."
                action="Perpanjang"
                method="post"
                url={`${path}/extension`}
                data={unit === 'days' ? { days: Number(days) } : { months: Number(months) }}
                ready={unit === 'months' || (Number(days) >= 1 && Number(days) <= 90)}
            >
                <Tabs value={unit} onValueChange={(value) => setUnit(value as typeof unit)} className="gap-4">
                    <TabsList className="w-full">
                        <TabsTrigger value="months">Per bulan</TabsTrigger>
                        <TabsTrigger value="days">Per hari</TabsTrigger>
                    </TabsList>
                    <TabsContent value="months">
                        <PeriodField
                            periods={periods}
                            months={months}
                            onMonths={setMonths}
                            hint={
                                daysLeft(license, admin.now) === 0
                                    ? 'Dihitung dari hari ini, karena masa berlakunya sudah habis.'
                                    : `Ditambahkan setelah ${when(license.endsAt)}.`
                            }
                        />
                    </TabsContent>
                    <TabsContent value="days">
                        <Field className="gap-2">
                            <FieldLabel htmlFor="license-days">Jumlah hari</FieldLabel>
                            <Input
                                id="license-days"
                                inputMode="numeric"
                                value={days}
                                onChange={(event) => setDays(event.target.value.replace(/\D/g, ''))}
                                placeholder="1 sampai 90"
                            />
                            <FieldDescription>
                                Pengganti waktu saat panel pembeli terkunci karena gangguan di pihak kita.
                            </FieldDescription>
                        </Field>
                    </TabsContent>
                </Tabs>
            </ChangeDialog>
        </SuperadminLayout>
    );
}

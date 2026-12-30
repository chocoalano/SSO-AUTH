import { usePage } from '@inertiajs/react';
import { Ban, CalendarPlus, CircleCheck, Eye, Pencil, RefreshCw } from 'lucide-react';
import { useState } from 'react';

import { Notice } from '@/components/notice';
import { Change, ChangeDialog } from '@/components/superadmin/change';
import { CodeBlock } from '@/components/superadmin/code';
import {
    EDITIONS,
    ENV_NAME,
    LicenseSheet,
    PeriodField,
    StandingBadge,
    daysLeft,
} from '@/components/superadmin/panda-license';
import type { License } from '@/components/superadmin/panda-license';
import { Fact, Facts, Timeline, when } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    license: License;
    history: EventRow[];
    periods: number[];
}

export default function PandaLicense({ admin, license, history, periods }: Props) {
    /** Only right after the key was made or asked for. */
    const { licenseKey } = usePage().flash;
    const [editing, setEditing] = useState(false);
    const [extending, setExtending] = useState(false);
    const [months, setMonths] = useState('12');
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
                            setMonths('12');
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
                data={{ months: Number(months) }}
            >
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
            </ChangeDialog>
        </SuperadminLayout>
    );
}

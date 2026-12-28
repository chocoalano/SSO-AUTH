import { Ban, CircleCheck, KeyRound, LogOut, Pencil, Plug, Send, Users, Zap } from 'lucide-react';
import { useState } from 'react';

import { CopyButton } from '@/components/console/copy-button';
import { Stat, Stats } from '@/components/console/stat';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { Change, ChangeDialog } from '@/components/superadmin/change';
import { DeliveryChart } from '@/components/superadmin/charts';
import { ClientSheet } from '@/components/superadmin/client-form';
import type { ClientSettings } from '@/components/superadmin/client-form';
import { Blank, Fact, Facts, Timeline, when } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    client: ClientSettings & {
        clientId: string;
        disabledAt: string | null;
        createdAt: string;
        secretRotatedAt: string | null;
        previousSecretExpiresAt: string | null;
    };
    stats: { people: number; sessions: number; delivered: number; failed: number };
    deliveries: { id: number; event: string; delivered: boolean; error: string | null; subject: string; at: string }[];
    trend: { day: string; delivered: number; failed: number }[];
    history: EventRow[];
    applications: { code: string; area: string }[];
    discovery: string;
    issuer: string;
    secret: string | null;
}

export default function Client({
    admin,
    client,
    stats,
    deliveries,
    trend,
    history,
    applications,
    discovery,
    issuer,
    secret,
}: Props) {
    const path = `/superadmin/clients/${client.id}`;
    const [editing, setEditing] = useState(false);
    const [rotating, setRotating] = useState(false);
    const [revokeOld, setRevokeOld] = useState(false);

    return (
        <SuperadminLayout
            title={client.name}
            subtitle={client.clientId}
            parent={{ label: 'Klien SSO', href: '/superadmin/clients' }}
            actions={
                <>
                    <Button variant="outline" size="sm" onClick={() => setEditing(true)}>
                        <Pencil /> Ubah
                    </Button>
                    {client.eventsUri && (
                        <Change
                            admin={admin}
                            label="Uji pemberitahuan"
                            icon={Send}
                            title="Kirim pemberitahuan uji?"
                            description="Aplikasi menerima satu peristiwa ping yang tidak mengubah apa pun, dan hasilnya langsung terlihat."
                            method="post"
                            url={`${path}/test-notice`}
                        />
                    )}
                    {!client.public && (
                        <Button variant="outline" size="sm" onClick={() => setRotating(true)}>
                            <KeyRound /> Ganti secret
                        </Button>
                    )}
                    <Change
                        admin={admin}
                        label="Cabut semua token"
                        icon={LogOut}
                        title="Cabut semua token aplikasi ini?"
                        description={`${stats.sessions} sesi berjalan akan berakhir dan semua orang harus masuk lagi ke aplikasi ini.`}
                        method="delete"
                        url={`${path}/tokens`}
                    />
                    {client.disabledAt ? (
                        <Change
                            admin={admin}
                            label="Aktifkan"
                            icon={CircleCheck}
                            title="Aktifkan klien ini?"
                            description="Aplikasi bisa memakai SSO lagi."
                            method="delete"
                            url={`${path}/suspension`}
                        />
                    ) : (
                        <Change
                            admin={admin}
                            label="Nonaktifkan"
                            icon={Ban}
                            destructive
                            title="Nonaktifkan klien ini?"
                            description="Semua token dicabut dan aplikasi tidak bisa masuk atau meminta data akun sampai diaktifkan lagi."
                            method="post"
                            url={`${path}/suspension`}
                        />
                    )}
                </>
            }
        >
            <div className="grid gap-6">
                {secret && (
                    <Notice tone="warning" title="Simpan secret ini sekarang">
                        <p>Hanya ditampilkan sekali. Setelah halaman ini ditutup, secret tidak bisa dilihat lagi.</p>
                        <p className="mt-2 flex items-center gap-1 rounded-md border bg-background px-3 py-2 font-mono text-xs break-all">
                            {secret}
                            <CopyButton text={secret} label="Salin secret" />
                        </p>
                    </Notice>
                )}
                {client.disabledAt && (
                    <Notice tone="danger" title="Klien dinonaktifkan">
                        Sejak {when(client.disabledAt)}. Aplikasi ini tidak bisa memakai SSO.
                    </Notice>
                )}
                {client.previousSecretExpiresAt && (
                    <Notice tone="info">
                        Secret lama masih berlaku sampai {when(client.previousSecretExpiresAt)}.
                    </Notice>
                )}

                <Stats>
                    <Stat label="Orang tersambung" value={stats.people} icon={Users} hint="Sudah memberi izin" />
                    <Stat label="Sesi berjalan" value={stats.sessions} icon={Plug} hint="Token yang masih berlaku" />
                    <Stat label="Terkirim (7 hari)" value={stats.delivered} icon={Zap} hint="Pemberitahuan akun" />
                    <Stat
                        label="Gagal (7 hari)"
                        value={stats.failed}
                        icon={Ban}
                        tone={stats.failed > 0 ? 'warning' : 'default'}
                        hint={stats.failed > 0 ? 'Periksa alamat pemberitahuan' : 'Semua sampai'}
                    />
                </Stats>

                <Tabs defaultValue="setup">
                    <TabsList>
                        <TabsTrigger value="setup">Konfigurasi</TabsTrigger>
                        <TabsTrigger value="deliveries">Pemberitahuan</TabsTrigger>
                        <TabsTrigger value="history">Riwayat</TabsTrigger>
                    </TabsList>

                    <TabsContent value="setup" className="mt-4 grid gap-6 lg:grid-cols-2">
                        <Card>
                            <CardHeader>
                                <CardTitle>Pengaturan klien</CardTitle>
                                <CardDescription>Yang diketahui platform tentang aplikasi ini.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <Facts>
                                    <Fact label="Jenis">{client.public ? 'Publik (tanpa secret)' : 'Rahasia'}</Fact>
                                    <Fact label="Aplikasi katalog">
                                        {client.appCode ? <Badge variant="secondary">{client.appCode}</Badge> : 'Bukan'}
                                    </Fact>
                                    <Fact label="Halaman tagihan">{client.billingPage ? 'Ada' : 'Tidak ada'}</Fact>
                                    <Fact label="Terdaftar">{when(client.createdAt)}</Fact>
                                    <Fact label="Secret diganti">{when(client.secretRotatedAt)}</Fact>
                                    <Fact label="Alamat peluncuran">{client.launchUrl ?? '—'}</Fact>
                                    <Fact label="Setelah keluar">{client.postLogoutRedirectUri ?? '—'}</Fact>
                                    <Fact label="Logout back-channel">{client.backchannelLogoutUri ?? '—'}</Fact>
                                    <Fact label="Pemberitahuan akun">{client.eventsUri ?? '—'}</Fact>
                                </Facts>
                                <div className="mt-4">
                                    <p className="text-xs text-muted-foreground">Alamat kembali</p>
                                    <ul className="mt-1 grid gap-1">
                                        {client.redirectUris.map((uri) => (
                                            <li key={uri} className="font-mono text-xs break-all">
                                                {uri}
                                            </li>
                                        ))}
                                    </ul>
                                </div>
                            </CardContent>
                        </Card>

                        <Card>
                            <CardHeader>
                                <CardTitle>Untuk pengembang aplikasi</CardTitle>
                                <CardDescription>
                                    Nilai yang dimasukkan ke pustaka OIDC di aplikasi ini.
                                </CardDescription>
                            </CardHeader>
                            <CardContent className="grid gap-3">
                                {(
                                    [
                                        ['Client ID', client.clientId],
                                        ['Issuer', issuer],
                                        ['Discovery', discovery],
                                    ] as const
                                ).map(([label, value]) => (
                                    <div key={label} className="rounded-lg border p-3">
                                        <p className="text-xs text-muted-foreground">{label}</p>
                                        <p className="flex items-center gap-1 font-mono text-xs break-all">
                                            {value}
                                            <CopyButton text={value} label={`Salin ${label}`} />
                                        </p>
                                    </div>
                                ))}
                                <p className="text-xs text-muted-foreground">
                                    Secret tidak pernah ditampilkan lagi. Bila hilang, ganti dengan yang baru.
                                </p>
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="deliveries" className="mt-4 grid gap-6">
                        <DeliveryChart rows={trend} now={admin.now} title="Pemberitahuan ke aplikasi ini" />
                        <Card className="py-0">
                            <CardHeader className="pt-6">
                                <CardTitle>Pengiriman terakhir</CardTitle>
                                <CardDescription>
                                    Dua puluh percobaan terakhir beserta jawaban aplikasi.
                                </CardDescription>
                            </CardHeader>
                            <CardContent className="px-0 pb-2">
                                {deliveries.length === 0 ? (
                                    <div className="px-6 pb-4">
                                        <Blank icon={Send} title="Belum ada pengiriman">
                                            Isi alamat pemberitahuan lalu kirim pemberitahuan uji.
                                        </Blank>
                                    </div>
                                ) : (
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead className="pl-6">Peristiwa</TableHead>
                                                <TableHead>Hasil</TableHead>
                                                <TableHead className="pr-6 text-right">Waktu</TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {deliveries.map((delivery) => (
                                                <TableRow key={delivery.id}>
                                                    <TableCell className="pl-6 font-mono text-xs">
                                                        {delivery.event.replace(/^urn:[^:]+:event:/, '')}
                                                    </TableCell>
                                                    <TableCell>
                                                        <StatusBadge tone={delivery.delivered ? 'success' : 'danger'}>
                                                            {delivery.delivered ? 'Terkirim' : 'Gagal'}
                                                        </StatusBadge>
                                                        {delivery.error && (
                                                            <span className="mt-1 block max-w-80 truncate text-xs text-destructive">
                                                                {delivery.error}
                                                            </span>
                                                        )}
                                                    </TableCell>
                                                    <TableCell className="pr-6 text-right text-muted-foreground">
                                                        {when(delivery.at)}
                                                    </TableCell>
                                                </TableRow>
                                            ))}
                                        </TableBody>
                                    </Table>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="history" className="mt-4">
                        <Card>
                            <CardHeader>
                                <CardTitle>Yang dilakukan operator pada klien ini</CardTitle>
                                <CardDescription>Sepuluh catatan terakhir, lengkap dengan alasannya.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <Timeline events={history} empty="Belum ada tindakan operator pada klien ini." />
                            </CardContent>
                        </Card>
                    </TabsContent>
                </Tabs>
            </div>

            <ClientSheet
                admin={admin}
                client={client}
                applications={applications}
                open={editing}
                onOpenChange={setEditing}
            />
            <ChangeDialog
                admin={admin}
                open={rotating}
                onOpenChange={setRotating}
                title="Ganti secret?"
                description="Secret baru ditampilkan satu kali. Secret lama tetap berlaku sehari agar aplikasi sempat diperbarui, kecuali dicabut sekarang."
                action="Buat secret baru"
                method="post"
                url={`${path}/secret`}
                data={{ revoke_old: revokeOld }}
            >
                <Field orientation="horizontal" className="items-center justify-between gap-4 rounded-lg border p-3">
                    <div>
                        <FieldLabel htmlFor="revoke-old">Cabut secret lama sekarang</FieldLabel>
                        <FieldDescription>
                            Pilih bila secret lama bocor. Aplikasi langsung gagal masuk sampai diperbarui.
                        </FieldDescription>
                    </div>
                    <Switch id="revoke-old" checked={revokeOld} onCheckedChange={setRevokeOld} />
                </Field>
            </ChangeDialog>
        </SuperadminLayout>
    );
}

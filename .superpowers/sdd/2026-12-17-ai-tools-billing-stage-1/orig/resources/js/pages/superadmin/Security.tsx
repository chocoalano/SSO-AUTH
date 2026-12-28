import { BadgeCheck, Fingerprint, KeyRound, RefreshCw, ShieldAlert, ShieldCheck, Terminal } from 'lucide-react';
import { useState } from 'react';

import { CopyButton } from '@/components/console/copy-button';
import { Stat, Stats } from '@/components/console/stat';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { ChangeDialog } from '@/components/superadmin/change';
import { TrendChart } from '@/components/superadmin/charts';
import { Blank, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Switch } from '@/components/ui/switch';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    keys: { kid: string; createdAt: string; signing: boolean }[];
    admins: { name: string; email: string; twoFactor: boolean; since: string; you: boolean }[];
    posture: {
        users: number;
        twoFactor: number;
        passkeys: number;
        unprotectedManagers: number;
        requiredForAdmins: boolean;
    };
    failedLogins: { day: string; count: number }[];
    targeted: { target: string; count: number }[];
}

const age = (value: string) => Math.floor((Date.now() - Date.parse(value)) / 86_400_000);

export default function Security({ admin, keys, admins, posture, failedLogins, targeted }: Props) {
    const [rotating, setRotating] = useState(false);
    const [revokeOld, setRevokeOld] = useState(false);
    const share = posture.users === 0 ? 0 : Math.round((posture.twoFactor / posture.users) * 100);
    const signing = keys.find((key) => key.signing);

    return (
        <SuperadminLayout
            title="Keamanan"
            subtitle="Kunci tanda tangan SSO, siapa yang memegang akses penuh, dan seberapa terlindung akun di platform."
        >
            <div className="grid gap-6">
                <Stats>
                    <Stat
                        label="Verifikasi 2 langkah"
                        value={`${share}%`}
                        icon={ShieldCheck}
                        meter={share}
                        hint={`${posture.twoFactor} dari ${posture.users} akun`}
                    />
                    <Stat
                        label="Memakai passkey"
                        value={posture.passkeys}
                        icon={Fingerprint}
                        hint="Akun dengan minimal satu passkey"
                    />
                    <Stat
                        label="Pengelola tanpa 2 langkah"
                        value={posture.unprotectedManagers}
                        icon={ShieldAlert}
                        tone={posture.unprotectedManagers > 0 ? 'warning' : 'default'}
                        hint={posture.requiredForAdmins ? 'Wajib bagi pemilik dan admin' : 'Belum diwajibkan'}
                    />
                    <Stat
                        label="Umur kunci aktif"
                        value={signing ? `${age(signing.createdAt)} hari` : '—'}
                        icon={KeyRound}
                        tone={signing && age(signing.createdAt) > 90 ? 'warning' : 'default'}
                        hint="Disarankan diganti tiap 90 hari"
                    />
                </Stats>

                <div className="grid gap-6 xl:grid-cols-3">
                    <div className="xl:col-span-2">
                        <TrendChart
                            title="Percobaan masuk yang gagal"
                            now={admin.now}
                            series={[{ id: 'failed', label: 'Percobaan gagal', rows: failedLogins }]}
                        />
                    </div>
                    <Card>
                        <CardHeader>
                            <CardTitle>Akun paling diincar</CardTitle>
                            <CardDescription>Gagal masuk terbanyak dalam 7 hari.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            {targeted.length === 0 ? (
                                <Blank icon={ShieldCheck} title="Tenang">
                                    Tidak ada percobaan masuk yang gagal.
                                </Blank>
                            ) : (
                                <ol className="divide-y">
                                    {targeted.map((row) => (
                                        <li
                                            key={row.target}
                                            className="flex items-center justify-between gap-3 py-2.5 text-sm first:pt-0 last:pb-0"
                                        >
                                            <span className="truncate">{row.target}</span>
                                            <Badge variant={row.count >= 10 ? 'destructive' : 'secondary'}>
                                                {row.count}×
                                            </Badge>
                                        </li>
                                    ))}
                                </ol>
                            )}
                        </CardContent>
                    </Card>
                </div>

                <Card className="py-0">
                    <CardHeader className="pt-6">
                        <CardTitle>Kunci tanda tangan</CardTitle>
                        <CardDescription>
                            Menandatangani token SSO. Kunci lama tetap dipublikasikan sehari agar token yang sudah
                            terbit tetap sah.
                        </CardDescription>
                        <div className="col-start-2 row-span-2 row-start-1 self-start justify-self-end">
                            <Button variant="outline" size="sm" onClick={() => setRotating(true)}>
                                <RefreshCw /> Ganti kunci
                            </Button>
                        </div>
                    </CardHeader>
                    <CardContent className="px-0 pb-2">
                        {keys.length === 0 ? (
                            <div className="px-6 pb-4">
                                <Blank icon={KeyRound} title="Belum ada kunci">
                                    Kunci pertama dibuat otomatis saat token SSO pertama diterbitkan, atau sekarang
                                    lewat “Ganti kunci”.
                                </Blank>
                            </div>
                        ) : (
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-6">Kid</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="pr-6 text-right">Dibuat</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {keys.map((key) => (
                                        <TableRow key={key.kid}>
                                            <TableCell className="pl-6 font-mono text-xs">
                                                {key.kid}
                                                <CopyButton text={key.kid} label="Salin kid" />
                                            </TableCell>
                                            <TableCell>
                                                <StatusBadge tone={key.signing ? 'success' : 'neutral'}>
                                                    {key.signing ? 'Menandatangani' : 'Hanya memverifikasi'}
                                                </StatusBadge>
                                            </TableCell>
                                            <TableCell className="pr-6 text-right text-muted-foreground">
                                                {when(key.createdAt)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        )}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>Superadmin</CardTitle>
                        <CardDescription>
                            Hanya diangkat dan dicabut dari terminal server, tidak dari panel ini.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="grid gap-4">
                        {admins.length < 2 && (
                            <Notice tone="warning">
                                Hanya ada satu superadmin. Angkat satu lagi agar tidak terkunci bila perangkat
                                authenticator hilang.
                            </Notice>
                        )}
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Nama</TableHead>
                                    <TableHead>2 langkah</TableHead>
                                    <TableHead className="text-right">Sejak</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {admins.map((item) => (
                                    <TableRow key={item.email}>
                                        <TableCell>
                                            <span className="flex items-center gap-2 font-medium">
                                                {item.name}
                                                {item.you && (
                                                    <Badge>
                                                        <BadgeCheck /> Anda
                                                    </Badge>
                                                )}
                                            </span>
                                            <span className="block text-xs text-muted-foreground">{item.email}</span>
                                        </TableCell>
                                        <TableCell>
                                            <StatusBadge tone={item.twoFactor ? 'success' : 'danger'}>
                                                {item.twoFactor ? 'Aktif' : 'Belum'}
                                            </StatusBadge>
                                        </TableCell>
                                        <TableCell className="text-right text-muted-foreground">
                                            {when(item.since)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                        <div className="grid gap-2 rounded-lg border bg-muted/40 p-3 text-sm">
                            <p className="flex items-center gap-2 font-medium">
                                <Terminal className="size-4" /> Perintah terminal
                            </p>
                            {['admins:grant email@contoh.id', 'admins:revoke email@contoh.id', 'admins:list'].map(
                                (command) => (
                                    <p key={command} className="flex items-center gap-1 font-mono text-xs">
                                        laravel {command}
                                        <CopyButton text={`laravel ${command}`} label="Salin perintah" />
                                    </p>
                                ),
                            )}
                        </div>
                    </CardContent>
                </Card>
            </div>

            <ChangeDialog
                admin={admin}
                open={rotating}
                onOpenChange={setRotating}
                title="Ganti kunci tanda tangan?"
                description="Token baru ditandatangani dengan kunci baru. Aplikasi mengambil kunci publik dari alamat JWKS secara otomatis."
                action="Ganti kunci"
                method="post"
                url="/superadmin/security/signing-keys"
                data={{ revoke_old: revokeOld }}
            >
                <Field orientation="horizontal" className="items-center justify-between gap-4 rounded-lg border p-3">
                    <div>
                        <FieldLabel htmlFor="revoke-old-key">Hentikan kunci lama sekarang</FieldLabel>
                        <FieldDescription>
                            Pilih bila kunci lama bocor. Semua token yang sudah terbit langsung tidak sah.
                        </FieldDescription>
                    </div>
                    <Switch id="revoke-old-key" checked={revokeOld} onCheckedChange={setRevokeOld} />
                </Field>
            </ChangeDialog>
        </SuperadminLayout>
    );
}

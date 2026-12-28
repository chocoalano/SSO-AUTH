import { Link } from '@inertiajs/react';
import {
    BadgeCheck,
    Fingerprint,
    KeyRound,
    LifeBuoy,
    Network,
    ShieldAlert,
    ShieldCheck,
    Trash2,
    UserCheck,
    UserX,
} from 'lucide-react';
import { useState } from 'react';

import { Stat, Stats } from '@/components/console/stat';
import { roleLabels } from '@/components/console/types';
import { initials } from '@/components/console/person';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { Change, ChangeDialog } from '@/components/superadmin/change';
import { Blank, Fact, Facts, TenantStatusBadge, Timeline, when } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { describeAction } from '@/components/superadmin/labels';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Item, ItemContent, ItemDescription, ItemGroup, ItemMedia, ItemTitle } from '@/components/ui/item';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    person: {
        id: number;
        publicId: string;
        name: string;
        email: string;
        pendingEmail: string | null;
        verified: boolean;
        twoFactor: boolean;
        suspendedAt: string | null;
        superadmin: boolean;
        hasPassword: boolean;
        createdAt: string;
    };
    stats: { sessions: number; failedAttempts: number };
    organizations: { name: string; slug: string; role: 'owner' | 'admin' | 'member'; status: string }[];
    applications: { name: string; code: string | null; url: string | null; lastUsedAt: string }[];
    passkeys: { id: number; name: string; lastUsedAt: string | null; createdAt: string }[];
    social: string[];
    activity: { id: number; action: string; ip: string | null; at: string }[];
    history: EventRow[];
    deletion: { blockedBy: string[]; closing: string[] };
}

export default function User({
    admin,
    person,
    stats,
    organizations,
    applications,
    passkeys,
    social,
    activity,
    history,
    deletion,
}: Props) {
    const path = `/superadmin/users/${person.id}`;
    const [securing, setSecuring] = useState(false);
    const [email, setEmail] = useState('');
    const locked = person.superadmin;

    return (
        <SuperadminLayout
            title={person.name}
            subtitle={person.email}
            parent={{ label: 'Pengguna', href: '/superadmin/users' }}
            actions={
                locked ? undefined : (
                    <>
                        {person.suspendedAt ? (
                            <Change
                                admin={admin}
                                label="Aktifkan kembali"
                                icon={UserCheck}
                                title="Aktifkan akun ini?"
                                description="Orang ini bisa masuk lagi dan memakai aplikasinya."
                                method="delete"
                                url={`${path}/suspension`}
                            />
                        ) : (
                            <Change
                                admin={admin}
                                label="Tangguhkan"
                                icon={UserX}
                                title="Tangguhkan akun ini?"
                                description="Semua sesi dan token aplikasi orang ini dicabut, dan ia tidak bisa masuk sampai diaktifkan lagi."
                                method="post"
                                url={`${path}/suspension`}
                            />
                        )}
                        <Button variant="outline" size="sm" onClick={() => setSecuring(true)}>
                            <ShieldAlert /> Amankan
                        </Button>
                        <ChangeDialog
                            admin={admin}
                            open={securing}
                            onOpenChange={setSecuring}
                            title="Amankan akun ini?"
                            description="Untuk akun yang diambil orang lain. Password diganti acak, 2 langkah, passkey, dan akun sosial dilepas, semua sesi dicabut. Pemilik membuat password baru lewat “Lupa password”."
                            action="Amankan akun"
                            method="post"
                            url={`${path}/securing`}
                            data={email ? { email } : {}}
                        >
                            <Field className="gap-2">
                                <FieldLabel htmlFor="secure-email">Email asli pemilik (opsional)</FieldLabel>
                                <Input
                                    id="secure-email"
                                    type="email"
                                    value={email}
                                    onChange={(event) => setEmail(event.target.value)}
                                    placeholder="pemilik@contoh.id"
                                />
                                <FieldDescription>
                                    Isi bila penyerang mengganti alamat email. Alamat harus diverifikasi ulang.
                                </FieldDescription>
                            </Field>
                        </ChangeDialog>
                        <Change
                            admin={admin}
                            label="Hapus akun"
                            icon={Trash2}
                            destructive
                            title="Hapus akun ini?"
                            description={
                                deletion.blockedBy.length > 0
                                    ? `Tidak bisa: orang ini satu-satunya pemilik ${deletion.blockedBy.join(', ')}. Tenant itu perlu pemilik lain dulu.`
                                    : deletion.closing.length > 0
                                      ? `Akun dihapus permanen. Tenant yang hanya dimilikinya ikut ditutup: ${deletion.closing.join(', ')}.`
                                      : 'Akun dihapus permanen beserta keanggotaan dan tokennya. Tindakan ini tidak bisa dibatalkan.'
                            }
                            method="delete"
                            url={path}
                        />
                    </>
                )
            }
        >
            <div className="grid gap-6">
                {locked && (
                    <Notice tone="info" title="Akun superadmin">
                        Akun ini hanya diubah lewat terminal. Cabut statusnya dengan <code>admins:revoke</code> bila
                        perlu menindaknya.
                    </Notice>
                )}
                {person.suspendedAt && (
                    <Notice tone="danger" title="Akun ditangguhkan">
                        Sejak {when(person.suspendedAt)}. Orang ini tidak bisa masuk.
                    </Notice>
                )}

                <Card>
                    <CardContent className="flex-row flex-wrap items-center gap-4">
                        <Avatar className="size-14">
                            <AvatarFallback className="text-base font-semibold">{initials(person.name)}</AvatarFallback>
                        </Avatar>
                        <div className="min-w-0 flex-1">
                            <p className="truncate text-lg font-semibold">{person.name}</p>
                            <p className="truncate text-sm text-muted-foreground">{person.email}</p>
                            <div className="mt-2 flex flex-wrap gap-1.5">
                                {person.superadmin && (
                                    <Badge>
                                        <BadgeCheck /> Superadmin
                                    </Badge>
                                )}
                                <StatusBadge tone={person.verified ? 'success' : 'warning'}>
                                    {person.verified ? 'Email terverifikasi' : 'Email belum diverifikasi'}
                                </StatusBadge>
                                <StatusBadge tone={person.twoFactor ? 'success' : 'neutral'}>
                                    {person.twoFactor ? 'Verifikasi 2 langkah' : 'Tanpa verifikasi 2 langkah'}
                                </StatusBadge>
                            </div>
                        </div>
                        <Facts className="w-full sm:w-auto sm:min-w-72">
                            <Fact label="Bergabung">{when(person.createdAt)}</Fact>
                            <Fact label="ID publik">
                                <span className="font-mono text-xs">{person.publicId}</span>
                            </Fact>
                            {person.pendingEmail && <Fact label="Menunggu ganti email">{person.pendingEmail}</Fact>}
                        </Facts>
                    </CardContent>
                </Card>

                <Stats>
                    <Stat label="Sesi aplikasi" value={stats.sessions} icon={Network} hint="Token yang masih berlaku" />
                    <Stat
                        label="Percobaan gagal"
                        value={stats.failedAttempts}
                        icon={ShieldAlert}
                        tone={stats.failedAttempts >= 5 ? 'danger' : 'default'}
                        hint="Password atau kode salah, 30 hari"
                    />
                    <Stat label="Tenant" value={organizations.length} icon={ShieldCheck} hint="Keanggotaan aktif" />
                    <Stat
                        label="Passkey"
                        value={passkeys.length}
                        icon={Fingerprint}
                        hint={`${social.length} akun sosial tertaut`}
                    />
                </Stats>

                <Tabs defaultValue="memberships">
                    <TabsList>
                        <TabsTrigger value="memberships">Keanggotaan</TabsTrigger>
                        <TabsTrigger value="security">Keamanan</TabsTrigger>
                        <TabsTrigger value="history">Tindakan operator</TabsTrigger>
                    </TabsList>

                    <TabsContent value="memberships" className="mt-4 grid gap-6 lg:grid-cols-2">
                        <Card className="py-0">
                            <CardHeader className="pt-6">
                                <CardTitle>Tenant</CardTitle>
                                <CardDescription>Organisasi tempat orang ini menjadi anggota.</CardDescription>
                            </CardHeader>
                            <CardContent className="px-0 pb-2">
                                {organizations.length === 0 ? (
                                    <p className="px-6 pb-4 text-sm text-muted-foreground">
                                        Belum bergabung ke tenant mana pun.
                                    </p>
                                ) : (
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead className="pl-6">Tenant</TableHead>
                                                <TableHead>Peran</TableHead>
                                                <TableHead className="pr-6">Status</TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {organizations.map((tenant) => (
                                                <TableRow key={tenant.slug}>
                                                    <TableCell className="pl-6">
                                                        <Link
                                                            href={`/superadmin/tenants/${tenant.slug}`}
                                                            className="font-medium underline-offset-4 hover:underline"
                                                        >
                                                            {tenant.name}
                                                        </Link>
                                                    </TableCell>
                                                    <TableCell>{roleLabels[tenant.role]}</TableCell>
                                                    <TableCell className="pr-6">
                                                        <TenantStatusBadge status={tenant.status} />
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
                                <CardTitle>Aplikasi tersambung</CardTitle>
                                <CardDescription>Aplikasi yang sedang bertindak atas nama orang ini.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                {applications.length === 0 ? (
                                    <Blank icon={Network} title="Tidak ada sesi aplikasi" />
                                ) : (
                                    <ItemGroup className="gap-2">
                                        {applications.map((app) => (
                                            <Item key={`${app.name}-${app.lastUsedAt}`} variant="outline" size="sm">
                                                <ItemContent>
                                                    <ItemTitle>
                                                        {app.name}{' '}
                                                        {app.code && <Badge variant="secondary">{app.code}</Badge>}
                                                    </ItemTitle>
                                                    <ItemDescription className="line-clamp-none">
                                                        Terakhir dipakai {when(app.lastUsedAt)}
                                                    </ItemDescription>
                                                </ItemContent>
                                            </Item>
                                        ))}
                                    </ItemGroup>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="security" className="mt-4 grid gap-6 lg:grid-cols-2">
                        <Card>
                            <CardHeader>
                                <CardTitle>Cara masuk</CardTitle>
                                <CardDescription>Apa saja yang bisa dipakai orang ini untuk masuk.</CardDescription>
                            </CardHeader>
                            <CardContent className="grid gap-4">
                                <ItemGroup className="gap-2">
                                    <Item variant="outline" size="sm">
                                        <ItemMedia variant="icon">
                                            <KeyRound />
                                        </ItemMedia>
                                        <ItemContent>
                                            <ItemTitle>Password</ItemTitle>
                                            <ItemDescription className="line-clamp-none">
                                                {person.hasPassword
                                                    ? 'Ada'
                                                    : 'Tidak ada: hanya akun sosial atau passkey.'}
                                            </ItemDescription>
                                        </ItemContent>
                                    </Item>
                                    <Item variant="outline" size="sm">
                                        <ItemMedia variant="icon">
                                            <ShieldCheck />
                                        </ItemMedia>
                                        <ItemContent>
                                            <ItemTitle>Verifikasi 2 langkah</ItemTitle>
                                            <ItemDescription className="line-clamp-none">
                                                {person.twoFactor
                                                    ? 'Aktif dengan aplikasi authenticator.'
                                                    : 'Belum aktif.'}
                                            </ItemDescription>
                                        </ItemContent>
                                        {person.twoFactor && !locked && (
                                            <Change
                                                admin={admin}
                                                label="Reset"
                                                icon={LifeBuoy}
                                                title="Reset verifikasi 2 langkah?"
                                                description="Untuk orang yang kehilangan perangkat dan kode pemulihan. 2 langkah dimatikan; orang ini perlu mengaktifkannya lagi sendiri."
                                                method="delete"
                                                url={`${path}/two-factor`}
                                            />
                                        )}
                                    </Item>
                                    <Item variant="outline" size="sm">
                                        <ItemMedia variant="icon">
                                            <Fingerprint />
                                        </ItemMedia>
                                        <ItemContent>
                                            <ItemTitle>Passkey</ItemTitle>
                                            <ItemDescription className="line-clamp-none">
                                                {passkeys.length === 0
                                                    ? 'Belum ada.'
                                                    : passkeys.map((passkey) => passkey.name).join(', ')}
                                            </ItemDescription>
                                        </ItemContent>
                                    </Item>
                                    <Item variant="outline" size="sm">
                                        <ItemMedia variant="icon">
                                            <Network />
                                        </ItemMedia>
                                        <ItemContent>
                                            <ItemTitle>Akun sosial</ItemTitle>
                                            <ItemDescription className="line-clamp-none">
                                                {social.length === 0 ? 'Tidak ada.' : social.join(', ')}
                                            </ItemDescription>
                                        </ItemContent>
                                    </Item>
                                </ItemGroup>
                            </CardContent>
                        </Card>

                        <Card>
                            <CardHeader>
                                <CardTitle>Aktivitas keamanan</CardTitle>
                                <CardDescription>Lima belas kejadian terakhir pada akun ini.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                {activity.length === 0 ? (
                                    <Blank icon={ShieldCheck} title="Belum ada aktivitas" />
                                ) : (
                                    <ol className="divide-y">
                                        {activity.map((event) => (
                                            <li
                                                key={event.id}
                                                className="flex items-center justify-between gap-3 py-2.5 text-sm first:pt-0 last:pb-0"
                                            >
                                                <span>
                                                    <span className="font-medium">
                                                        {describeAction(event.action).label}
                                                    </span>
                                                    {event.ip && (
                                                        <span className="block font-mono text-xs text-muted-foreground">
                                                            {event.ip}
                                                        </span>
                                                    )}
                                                </span>
                                                <time
                                                    dateTime={event.at}
                                                    className="shrink-0 text-xs text-muted-foreground"
                                                >
                                                    {when(event.at)}
                                                </time>
                                            </li>
                                        ))}
                                    </ol>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="history" className="mt-4">
                        <Card>
                            <CardHeader>
                                <CardTitle>Yang dilakukan operator pada akun ini</CardTitle>
                                <CardDescription>Sepuluh catatan terakhir, lengkap dengan alasannya.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <Timeline events={history} empty="Belum ada tindakan operator pada akun ini." />
                            </CardContent>
                        </Card>
                    </TabsContent>
                </Tabs>
            </div>
        </SuperadminLayout>
    );
}

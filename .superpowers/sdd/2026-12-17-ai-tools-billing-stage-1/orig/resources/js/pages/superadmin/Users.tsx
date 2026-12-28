import { Link } from '@inertiajs/react';
import { BadgeCheck, MailWarning, ShieldCheck, Users as UsersIcon, UserX } from 'lucide-react';

import { Stat, Stats } from '@/components/console/stat';
import { initials } from '@/components/console/person';
import { shortDate } from '@/components/console/time';
import { ListToolbar, PageFooter, useServerFilter } from '@/components/superadmin/list';
import { Blank } from '@/components/superadmin/parts';
import type { Admin, Paginated } from '@/components/superadmin/types';
import { StatusBadge } from '@/components/status-badge';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Row {
    id: number;
    name: string;
    email: string;
    verified: boolean;
    twoFactor: boolean;
    suspended: boolean;
    superadmin: boolean;
    tenants: number;
    createdAt: string;
}

interface Props {
    admin: Admin;
    users: Paginated<Row>;
    counts: {
        all: number;
        suspended: number;
        unverified: number;
        twoFactor: number;
        superadmin: number;
        newThisWeek: number;
    };
    filters: { q: string | null; status: string | null };
}

export default function Users({ users, counts, filters }: Props) {
    const state = useServerFilter('/superadmin/users', 'status', filters);
    const share = counts.all === 0 ? 0 : Math.round((counts.twoFactor / counts.all) * 100);

    return (
        <SuperadminLayout
            title="Pengguna"
            subtitle="Semua akun di platform. Buka satu akun untuk melihat dan mengelolanya."
        >
            <div className="grid gap-6">
                <Stats>
                    <Stat
                        label="Semua akun"
                        value={counts.all}
                        icon={UsersIcon}
                        hint={`${counts.newThisWeek} baru dalam 7 hari`}
                    />
                    <Stat
                        label="Verifikasi 2 langkah"
                        value={`${share}%`}
                        icon={ShieldCheck}
                        meter={share}
                        hint={`${counts.twoFactor} akun`}
                    />
                    <Stat
                        label="Email belum diverifikasi"
                        value={counts.unverified}
                        icon={MailWarning}
                        tone={counts.unverified > 0 ? 'warning' : 'default'}
                        hint="Belum bisa memakai aplikasi"
                    />
                    <Stat
                        label="Ditangguhkan"
                        value={counts.suspended}
                        icon={UserX}
                        tone={counts.suspended > 0 ? 'danger' : 'default'}
                        hint="Tidak bisa masuk"
                    />
                </Stats>

                <ListToolbar
                    state={state}
                    placeholder="Cari nama atau email"
                    tabs={[
                        { value: 'all', label: 'Semua', count: counts.all },
                        { value: 'two_factor', label: '2 langkah', count: counts.twoFactor },
                        { value: 'unverified', label: 'Belum verifikasi', count: counts.unverified },
                        { value: 'suspended', label: 'Ditangguhkan', count: counts.suspended },
                        { value: 'superadmin', label: 'Superadmin', count: counts.superadmin },
                    ]}
                />

                {users.data.length === 0 ? (
                    <Blank icon={UsersIcon} title="Tidak ada akun yang cocok">
                        Ubah kata kunci atau filter di atas.
                    </Blank>
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Akun</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="hidden text-right md:table-cell">Tenant</TableHead>
                                        <TableHead className="hidden pr-4 text-right lg:table-cell">
                                            Bergabung
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {users.data.map((user) => (
                                        <TableRow key={user.id}>
                                            <TableCell className="max-w-44 pl-4 sm:max-w-none">
                                                <Link
                                                    href={`/superadmin/users/${user.id}`}
                                                    className="flex min-w-0 items-center gap-3"
                                                >
                                                    <Avatar className="size-9">
                                                        <AvatarFallback className="text-xs font-medium">
                                                            {initials(user.name)}
                                                        </AvatarFallback>
                                                    </Avatar>
                                                    <span className="min-w-0">
                                                        <span className="block truncate font-medium">{user.name}</span>
                                                        <span className="block truncate text-xs text-muted-foreground">
                                                            {user.email}
                                                        </span>
                                                    </span>
                                                </Link>
                                            </TableCell>
                                            <TableCell>
                                                <div className="flex flex-wrap gap-1.5">
                                                    {user.superadmin && (
                                                        <Badge>
                                                            <BadgeCheck /> Superadmin
                                                        </Badge>
                                                    )}
                                                    {user.suspended && (
                                                        <StatusBadge tone="danger">Ditangguhkan</StatusBadge>
                                                    )}
                                                    {!user.verified && (
                                                        <StatusBadge tone="warning">
                                                            Email belum diverifikasi
                                                        </StatusBadge>
                                                    )}
                                                    {user.twoFactor ? (
                                                        <StatusBadge tone="success">2 langkah</StatusBadge>
                                                    ) : (
                                                        <StatusBadge tone="neutral">Tanpa 2 langkah</StatusBadge>
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell className="hidden text-right tabular-nums md:table-cell">
                                                {user.tenants}
                                            </TableCell>
                                            <TableCell className="hidden pr-4 text-right text-muted-foreground lg:table-cell">
                                                {shortDate(user.createdAt)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
                <PageFooter page={users} noun="akun" />
            </div>
        </SuperadminLayout>
    );
}

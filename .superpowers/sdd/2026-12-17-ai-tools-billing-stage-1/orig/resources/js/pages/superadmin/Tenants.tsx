import { Link } from '@inertiajs/react';
import { Building2, CircleCheck, Hourglass, PauseCircle, TriangleAlert } from 'lucide-react';

import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import { ListToolbar, PageFooter, useServerFilter } from '@/components/superadmin/list';
import { Blank, TenantStatusBadge } from '@/components/superadmin/parts';
import type { Admin, Paginated } from '@/components/superadmin/types';
import { Card, CardContent } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Row {
    name: string;
    slug: string;
    status: string;
    error: string | null;
    members: number;
    applications: number;
    createdAt: string;
}

interface Props {
    admin: Admin;
    tenants: Paginated<Row>;
    counts: { all: number; active: number; provisioning: number; failed: number; suspended: number };
    filters: { q: string | null; status: string | null };
}

export default function Tenants({ tenants, counts, filters }: Props) {
    const state = useServerFilter('/superadmin/tenants', 'status', filters);

    return (
        <SuperadminLayout
            title="Tenant"
            subtitle="Organisasi pelanggan beserta database dan aplikasinya. Isi bisnis mereka tidak dibaca dari sini."
        >
            <div className="grid gap-6">
                <Stats>
                    <Stat label="Semua tenant" value={counts.all} icon={Building2} hint="Terdaftar di platform" />
                    <Stat label="Aktif" value={counts.active} icon={CircleCheck} hint="Database siap dipakai" />
                    <Stat
                        label="Sedang disiapkan"
                        value={counts.provisioning}
                        icon={Hourglass}
                        tone={counts.provisioning > 0 ? 'warning' : 'default'}
                        hint="Menunggu pekerja antrean"
                    />
                    <Stat
                        label="Gagal disiapkan"
                        value={counts.failed}
                        icon={TriangleAlert}
                        tone={counts.failed > 0 ? 'danger' : 'default'}
                        hint="Perlu diulang"
                    />
                </Stats>

                <ListToolbar
                    state={state}
                    placeholder="Cari nama atau slug"
                    tabs={[
                        { value: 'all', label: 'Semua', count: counts.all },
                        { value: 'active', label: 'Aktif', count: counts.active },
                        { value: 'provisioning', label: 'Disiapkan', count: counts.provisioning },
                        { value: 'failed', label: 'Gagal', count: counts.failed },
                        { value: 'suspended', label: 'Ditangguhkan', count: counts.suspended },
                    ]}
                />

                {tenants.data.length === 0 ? (
                    <Blank icon={PauseCircle} title="Tidak ada tenant yang cocok">
                        Ubah kata kunci atau filter di atas.
                    </Blank>
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Tenant</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="text-right">Anggota</TableHead>
                                        <TableHead className="hidden text-right sm:table-cell">Aplikasi</TableHead>
                                        <TableHead className="hidden pr-4 text-right lg:table-cell">Dibuat</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {tenants.data.map((tenant) => (
                                        <TableRow key={tenant.slug}>
                                            <TableCell className="pl-4">
                                                <Link href={`/superadmin/tenants/${tenant.slug}`} className="block">
                                                    <span className="block font-medium">{tenant.name}</span>
                                                    <span className="block font-mono text-xs text-muted-foreground">
                                                        {tenant.slug}
                                                    </span>
                                                </Link>
                                            </TableCell>
                                            <TableCell>
                                                <TenantStatusBadge status={tenant.status} />
                                                {tenant.error && (
                                                    <span className="mt-1 block max-w-64 truncate text-xs text-destructive">
                                                        {tenant.error}
                                                    </span>
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right tabular-nums">{tenant.members}</TableCell>
                                            <TableCell className="hidden text-right tabular-nums sm:table-cell">
                                                {tenant.applications}
                                            </TableCell>
                                            <TableCell className="hidden pr-4 text-right text-muted-foreground lg:table-cell">
                                                {shortDate(tenant.createdAt)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
                <PageFooter page={tenants} noun="tenant" />
            </div>
        </SuperadminLayout>
    );
}

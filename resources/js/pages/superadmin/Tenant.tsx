import { Link, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { Database, Grid2x2, LifeBuoy, PauseCircle, PlayCircle, RotateCw, Users } from 'lucide-react';

import { Stat, Stats } from '@/components/console/stat';
import { invoiceStatuses, rupiah } from '@/components/console/money';
import type { InvoiceStatus } from '@/components/console/money';
import { roleLabels } from '@/components/console/types';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';
import { Change } from '@/components/superadmin/change';
import { SupportOperations } from '@/components/superadmin/support-operations';
import type { OperationApproval, OperationRun, OperationSpec } from '@/components/superadmin/support-operations';
import { Blank, Fact, Facts, TenantStatusBadge, Timeline, when } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    tenant: {
        name: string;
        slug: string;
        publicId: string;
        status: string;
        step: string | null;
        error: string | null;
        database: string | null;
        createdAt: string;
    };
    members: {
        id: number;
        userId: number | null;
        name: string | null;
        email: string;
        role: 'owner' | 'admin' | 'member';
        status: 'active' | 'invited' | 'suspended';
    }[];
    applications: {
        code: string;
        area: string;
        status: string;
        error: string | null;
        disabledAt: string | null;
        price: number | null;
        paidUntil: string | null;
    }[];
    invoices: { number: string; status: InvoiceStatus; amount: number; createdAt: string; paidAt: string | null }[];
    history: EventRow[];
    /** The person is on the support team, which the superadmin panel alone does not make them. */
    support: boolean;
    /** What the support team may order here, and the last runs in this tenant. Empty for anyone else. */
    operations: OperationSpec[];
    operationRuns: OperationRun[];
    operationApprovals: OperationApproval[];
}

const usableForSupport = (tenant: { status: string; database: string | null }) =>
    tenant.status === 'active' && tenant.database !== null;

const memberTone: Record<string, [Tone, string]> = {
    active: ['success', 'Aktif'],
    invited: ['warning', 'Diundang'],
    suspended: ['neutral', 'Ditangguhkan'],
};
const appTone: Record<string, [Tone, string]> = {
    active: ['success', 'Aktif'],
    provisioning: ['warning', 'Disiapkan'],
    failed: ['danger', 'Gagal'],
    disabled: ['neutral', 'Nonaktif'],
};

export default function Tenant({
    admin,
    tenant,
    members,
    applications,
    invoices,
    history,
    support,
    operations,
    operationRuns,
    operationApprovals,
}: Props) {
    const path = `/superadmin/tenants/${tenant.slug}`;
    const asked = new URLSearchParams(usePage().url.split('?')[1] ?? '').get('tab');
    const [tab, setTab] = useState(asked === 'support' && support ? 'support' : 'applications');
    const active = members.filter((member) => member.status === 'active').length;

    return (
        <SuperadminLayout
            title={tenant.name}
            subtitle={tenant.slug}
            parent={{ label: 'Tenant', href: '/superadmin/tenants' }}
            actions={
                <>
                    {tenant.status !== 'suspended' && (
                        <Change
                            admin={admin}
                            label={tenant.status === 'failed' ? 'Coba lagi' : 'Jalankan ulang penyiapan'}
                            icon={RotateCw}
                            title="Jalankan ulang penyiapan database?"
                            description="Langkah yang belum selesai dilanjutkan oleh pekerja antrean. Data yang sudah ada tidak disentuh."
                            method="post"
                            url={`${path}/provisioning`}
                        />
                    )}
                    {tenant.status === 'suspended' ? (
                        <Change
                            admin={admin}
                            label="Aktifkan tenant"
                            icon={PlayCircle}
                            title="Aktifkan tenant ini?"
                            description="Anggota bisa membuka aplikasinya lagi. Database disiapkan ulang bila perlu."
                            method="delete"
                            url={`${path}/suspension`}
                        />
                    ) : (
                        <Change
                            admin={admin}
                            label="Tangguhkan"
                            icon={PauseCircle}
                            destructive
                            title="Tangguhkan tenant ini?"
                            description="Semua anggota kehilangan akses ke aplikasinya dan login database ditutup. Data tidak dihapus."
                            method="post"
                            url={`${path}/suspension`}
                        />
                    )}
                </>
            }
        >
            <div className="grid gap-6">
                {tenant.status === 'failed' && (
                    <Notice tone="danger" title="Penyiapan gagal">
                        {tenant.error ?? 'Database tenant gagal disiapkan.'}
                    </Notice>
                )}
                {(tenant.status === 'requested' || tenant.status === 'provisioning') && (
                    <Notice tone="warning" title="Sedang disiapkan">
                        {tenant.step ? `Langkah: ${tenant.step}. ` : ''}Bila terlalu lama, pastikan pekerja antrean
                        berjalan.
                    </Notice>
                )}
                {tenant.status === 'suspended' && (
                    <Notice tone="info" title="Tenant ditangguhkan">
                        Anggota tidak bisa memakai aplikasinya sampai tenant diaktifkan lagi.
                    </Notice>
                )}

                <Card>
                    <CardContent>
                        <Facts className="lg:grid-cols-4">
                            <Fact label="Status">
                                <TenantStatusBadge status={tenant.status} />
                            </Fact>
                            <Fact label="Dibuat">{when(tenant.createdAt)}</Fact>
                            <Fact label="Database">
                                <span className="font-mono text-xs">{tenant.database ?? 'Belum dibuat'}</span>
                            </Fact>
                            <Fact label="ID publik">
                                <span className="font-mono text-xs">{tenant.publicId}</span>
                            </Fact>
                        </Facts>
                    </CardContent>
                </Card>

                <Stats>
                    <Stat
                        label="Anggota aktif"
                        value={active}
                        icon={Users}
                        hint={`${members.length} termasuk undangan`}
                    />
                    <Stat
                        label="Aplikasi"
                        value={applications.filter((app) => !app.disabledAt).length}
                        icon={Grid2x2}
                        hint={`${applications.length} pernah diaktifkan`}
                    />
                    <Stat
                        label="Database"
                        value={tenant.database ? 'Ada' : 'Belum'}
                        icon={Database}
                        hint="Terpisah per tenant"
                    />
                </Stats>

                <Tabs value={tab} onValueChange={setTab}>
                    <TabsList>
                        <TabsTrigger value="applications">Aplikasi</TabsTrigger>
                        <TabsTrigger value="members">Anggota</TabsTrigger>
                        <TabsTrigger value="invoices">Tagihan</TabsTrigger>
                        <TabsTrigger value="history">Riwayat</TabsTrigger>
                        <TabsTrigger value="support">Dukungan</TabsTrigger>
                    </TabsList>

                    <TabsContent value="applications" className="mt-4">
                        <Card className="py-0">
                            <CardContent className="px-0">
                                {applications.length === 0 ? (
                                    <div className="p-6">
                                        <Blank icon={Grid2x2} title="Belum ada aplikasi aktif" />
                                    </div>
                                ) : (
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead className="pl-4">Aplikasi</TableHead>
                                                <TableHead>Status</TableHead>
                                                <TableHead className="hidden text-right sm:table-cell">Harga</TableHead>
                                                <TableHead className="hidden pr-4 text-right md:table-cell">
                                                    Berlaku sampai
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {applications.map((app) => {
                                                const [tone, text] = appTone[
                                                    app.disabledAt ? 'disabled' : app.status
                                                ] ?? ['neutral' as Tone, app.status];

                                                return (
                                                    <TableRow key={app.code}>
                                                        <TableCell className="pl-4">
                                                            <span className="font-medium">{app.code}</span>{' '}
                                                            <span className="text-muted-foreground">{app.area}</span>
                                                        </TableCell>
                                                        <TableCell>
                                                            <StatusBadge tone={tone}>{text}</StatusBadge>
                                                            {app.error && (
                                                                <span className="mt-1 block max-w-64 truncate text-xs text-destructive">
                                                                    {app.error}
                                                                </span>
                                                            )}
                                                        </TableCell>
                                                        <TableCell className="hidden text-right tabular-nums sm:table-cell">
                                                            {app.price === null ? 'Gratis' : `${rupiah(app.price)}/bln`}
                                                        </TableCell>
                                                        <TableCell className="hidden pr-4 text-right text-muted-foreground md:table-cell">
                                                            {app.paidUntil ? when(app.paidUntil) : '—'}
                                                        </TableCell>
                                                    </TableRow>
                                                );
                                            })}
                                        </TableBody>
                                    </Table>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="members" className="mt-4">
                        <Card className="py-0">
                            <CardContent className="px-0">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead className="pl-4">Anggota</TableHead>
                                            <TableHead>Peran</TableHead>
                                            <TableHead className="pr-4">Status</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {members.map((member) => {
                                            const [tone, text] = memberTone[member.status] ?? [
                                                'neutral' as Tone,
                                                member.status,
                                            ];

                                            return (
                                                <TableRow key={member.id}>
                                                    <TableCell className="pl-4">
                                                        {member.userId ? (
                                                            <Link
                                                                href={`/superadmin/users/${member.userId}`}
                                                                className="block underline-offset-4 hover:underline"
                                                            >
                                                                <span className="block font-medium">{member.name}</span>
                                                                <span className="block text-xs text-muted-foreground">
                                                                    {member.email}
                                                                </span>
                                                            </Link>
                                                        ) : (
                                                            <span className="block">
                                                                <span className="block font-medium">
                                                                    {member.email}
                                                                </span>
                                                                <span className="block text-xs text-muted-foreground">
                                                                    Belum punya akun
                                                                </span>
                                                            </span>
                                                        )}
                                                    </TableCell>
                                                    <TableCell>
                                                        <Badge variant="secondary">{roleLabels[member.role]}</Badge>
                                                    </TableCell>
                                                    <TableCell className="pr-4">
                                                        <StatusBadge tone={tone}>{text}</StatusBadge>
                                                    </TableCell>
                                                </TableRow>
                                            );
                                        })}
                                    </TableBody>
                                </Table>
                            </CardContent>
                        </Card>
                    </TabsContent>

                    <TabsContent value="invoices" className="mt-4">
                        <Card className="py-0">
                            <CardContent className="px-0">
                                {invoices.length === 0 ? (
                                    <div className="p-6">
                                        <Blank title="Belum ada tagihan" />
                                    </div>
                                ) : (
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead className="pl-4">Nomor</TableHead>
                                                <TableHead>Status</TableHead>
                                                <TableHead className="text-right">Jumlah</TableHead>
                                                <TableHead className="hidden pr-4 text-right sm:table-cell">
                                                    Dibuat
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {invoices.map((invoice) => (
                                                <TableRow key={invoice.number}>
                                                    <TableCell className="pl-4 font-mono text-xs">
                                                        {invoice.number}
                                                    </TableCell>
                                                    <TableCell>
                                                        <StatusBadge tone={invoiceStatuses[invoice.status].tone}>
                                                            {invoiceStatuses[invoice.status].label}
                                                        </StatusBadge>
                                                    </TableCell>
                                                    <TableCell className="text-right tabular-nums">
                                                        {rupiah(invoice.amount)}
                                                    </TableCell>
                                                    <TableCell className="hidden pr-4 text-right text-muted-foreground sm:table-cell">
                                                        {when(invoice.createdAt)}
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
                                <CardTitle>Riwayat tenant</CardTitle>
                                <CardDescription>
                                    Dua puluh catatan terakhir, termasuk tindakan operator.
                                </CardDescription>
                            </CardHeader>
                            <CardContent>
                                <Timeline events={history} />
                            </CardContent>
                        </Card>
                    </TabsContent>
                    <TabsContent value="support" className="mt-4">
                        <Card>
                            <CardHeader>
                                <CardTitle>Akses dukungan ke database</CardTitle>
                                <CardDescription>
                                    Membaca database tenant ini lewat sesi dengan tiket dan alasan. Tidak ada kredensial
                                    yang dibagikan; setiap pernyataan tercatat di platform dan di database tenant.
                                </CardDescription>
                            </CardHeader>
                            <CardContent>
                                {support && tenant.database && tenant.status === 'active' ? (
                                    <Button asChild size="sm">
                                        <Link href={`/superadmin/support-sessions?tenant=${tenant.slug}`}>
                                            <LifeBuoy />
                                            Buka sesi dukungan
                                        </Link>
                                    </Button>
                                ) : (
                                    <p className="text-sm text-muted-foreground">
                                        {support
                                            ? 'Database tenant ini belum siap atau tenant tidak aktif.'
                                            : 'Akses dukungan hanya untuk anggota tim dukungan. Perannya diberikan dari terminal dengan support:grant.'}
                                    </p>
                                )}
                            </CardContent>
                        </Card>
                        {support && usableForSupport(tenant) && (
                            <div className="mt-4">
                                <SupportOperations
                                    admin={admin}
                                    tenant={tenant}
                                    operations={operations}
                                    runs={operationRuns}
                                    approvals={operationApprovals}
                                />
                            </div>
                        )}
                    </TabsContent>
                </Tabs>
            </div>
        </SuperadminLayout>
    );
}

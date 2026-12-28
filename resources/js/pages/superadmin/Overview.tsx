import { Link } from '@inertiajs/react';
import {
    ArrowRight,
    Building2,
    CircleAlert,
    CircleCheck,
    Info,
    Network,
    ShieldCheck,
    TriangleAlert,
    UserPlus,
    Users,
} from 'lucide-react';

import { Stat, Stats } from '@/components/console/stat';
import { rupiah } from '@/components/console/money';
import { DeliveryChart, RevenueChart, TrendChart } from '@/components/superadmin/charts';
import { Blank, TenantStatusBadge, Timeline } from '@/components/superadmin/parts';
import type { Admin, EventRow } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemMedia, ItemTitle } from '@/components/ui/item';
import { Progress } from '@/components/ui/progress';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    stats: {
        users: number;
        newUsers: number;
        protectedUsers: number;
        tenants: number;
        activeTenants: number;
        clients: number;
        disabledClients: number;
        sessions: number;
    };
    signIns: { day: string; count: number }[];
    registrations: { day: string; count: number }[];
    tenantStatus: { status: string; count: number }[];
    adoption: { code: string; area: string; tenants: number }[];
    deliveries: { day: string; delivered: number; failed: number }[];
    revenue: { month: string; amount: number }[];
    attention: {
        key: string;
        tone: 'danger' | 'warning' | 'info';
        title: string;
        detail: string;
        href: string | null;
    }[];
    recent: EventRow[];
}

const toneIcon = { danger: CircleAlert, warning: TriangleAlert, info: Info } as const;
const toneColor = {
    danger: 'text-destructive',
    warning: 'text-amber-600 dark:text-amber-500',
    info: 'text-muted-foreground',
} as const;

export default function Overview({
    admin,
    stats,
    signIns,
    registrations,
    tenantStatus,
    adoption,
    deliveries,
    revenue,
    attention,
    recent,
}: Props) {
    const protectedShare = stats.users === 0 ? 0 : Math.round((stats.protectedUsers / stats.users) * 100);
    const busiest = Math.max(1, ...adoption.map((app) => app.tenants));

    return (
        <SuperadminLayout
            title="Ringkasan"
            subtitle="Keadaan seluruh platform: orang, tenant, aplikasi yang tersambung, dan hal yang perlu ditangani."
        >
            <div className="grid gap-6">
                <Card
                    className={attention.some((item) => item.tone === 'danger') ? 'border-destructive/40' : undefined}
                >
                    <CardHeader>
                        <CardTitle>Perlu perhatian</CardTitle>
                        <CardDescription>
                            {attention.length === 0
                                ? 'Tidak ada yang perlu ditangani sekarang.'
                                : `${attention.length} hal terdeteksi, yang paling mendesak di atas.`}
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        {attention.length === 0 ? (
                            <div className="flex items-center gap-2 text-sm text-muted-foreground">
                                <CircleCheck className="size-4 text-emerald-600 dark:text-emerald-500" />
                                Scheduler, antrean, penyiapan tenant, dan pemberitahuan ke aplikasi berjalan baik.
                            </div>
                        ) : (
                            <ItemGroup className="gap-2">
                                {attention.map((item) => {
                                    const Icon = toneIcon[item.tone];

                                    return (
                                        <Item key={item.key} variant="outline" size="sm">
                                            <ItemMedia variant="icon">
                                                <Icon className={toneColor[item.tone]} />
                                            </ItemMedia>
                                            <ItemContent>
                                                <ItemTitle>{item.title}</ItemTitle>
                                                <ItemDescription className="line-clamp-none">
                                                    {item.detail}
                                                </ItemDescription>
                                            </ItemContent>
                                            {item.href && (
                                                <ItemActions>
                                                    <Button asChild variant="outline" size="sm">
                                                        <Link href={item.href}>
                                                            Buka <ArrowRight />
                                                        </Link>
                                                    </Button>
                                                </ItemActions>
                                            )}
                                        </Item>
                                    );
                                })}
                            </ItemGroup>
                        )}
                    </CardContent>
                </Card>

                <Stats>
                    <Stat
                        label="Pengguna"
                        value={stats.users}
                        icon={Users}
                        href="/superadmin/users"
                        hint={`${stats.newUsers} baru dalam 30 hari`}
                    />
                    <Stat
                        label="Memakai verifikasi 2 langkah"
                        value={`${protectedShare}%`}
                        icon={ShieldCheck}
                        meter={protectedShare}
                        href="/superadmin/security"
                        hint={`${stats.protectedUsers} dari ${stats.users} akun`}
                    />
                    <Stat
                        label="Tenant"
                        value={stats.tenants}
                        icon={Building2}
                        href="/superadmin/tenants"
                        tone={stats.activeTenants < stats.tenants ? 'warning' : 'default'}
                        hint={`${stats.activeTenants} aktif`}
                    />
                    <Stat
                        label="Klien SSO"
                        value={stats.clients}
                        icon={Network}
                        href="/superadmin/clients"
                        hint={`${stats.sessions} sesi aplikasi berjalan${stats.disabledClients ? ` · ${stats.disabledClients} nonaktif` : ''}`}
                    />
                </Stats>

                <div className="grid gap-6 xl:grid-cols-3">
                    <div className="xl:col-span-2 *:h-full">
                        <TrendChart
                            title="Masuk dan pendaftaran"
                            now={admin.now}
                            series={[
                                { id: 'signins', label: 'Masuk', rows: signIns },
                                { id: 'registrations', label: 'Pendaftaran', rows: registrations },
                            ]}
                        />
                    </div>
                    <Card>
                        <CardHeader>
                            <CardTitle>Status tenant</CardTitle>
                            <CardDescription>Seberapa banyak yang siap dipakai.</CardDescription>
                            <CardAction>
                                <UserPlus className="size-4 text-muted-foreground" />
                            </CardAction>
                        </CardHeader>
                        <CardContent className="grid gap-4">
                            {tenantStatus.map((row) => (
                                <div key={row.status} className="grid gap-1.5">
                                    <div className="flex items-center justify-between text-sm">
                                        <TenantStatusBadge status={row.status} />
                                        <span className="font-medium tabular-nums">{row.count}</span>
                                    </div>
                                    <Progress
                                        value={stats.tenants === 0 ? 0 : (row.count / stats.tenants) * 100}
                                        aria-label={`Tenant ${row.status}`}
                                        className="h-1.5"
                                    />
                                </div>
                            ))}
                            <Button asChild variant="outline" size="sm" className="mt-1">
                                <Link href="/superadmin/tenants">Lihat semua tenant</Link>
                            </Button>
                        </CardContent>
                    </Card>
                </div>

                <div className="grid gap-6 xl:grid-cols-3">
                    <Card className="xl:col-span-1">
                        <CardHeader>
                            <CardTitle>Aplikasi paling dipakai</CardTitle>
                            <CardDescription>Jumlah tenant yang mengaktifkan tiap aplikasi.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            {adoption.length === 0 ? (
                                <Blank title="Katalog kosong" />
                            ) : (
                                <ol className="grid gap-3">
                                    {adoption.map((app) => (
                                        <li key={app.code} className="grid gap-1">
                                            <div className="flex items-baseline justify-between gap-2 text-sm">
                                                <span className="font-medium">
                                                    {app.code}{' '}
                                                    <span className="font-normal text-muted-foreground">
                                                        {app.area}
                                                    </span>
                                                </span>
                                                <span className="tabular-nums">{app.tenants}</span>
                                            </div>
                                            <Progress
                                                value={(app.tenants / busiest) * 100}
                                                aria-label={`${app.code}: ${app.tenants} tenant`}
                                                className="h-1.5"
                                            />
                                        </li>
                                    ))}
                                </ol>
                            )}
                        </CardContent>
                    </Card>
                    <div className="xl:col-span-2 *:h-full">
                        <DeliveryChart rows={deliveries} now={admin.now} />
                    </div>
                </div>

                <div className="grid gap-6 xl:grid-cols-3">
                    <div className="xl:col-span-2 *:h-full">
                        <RevenueChart rows={revenue} format={rupiah} />
                    </div>
                    <Card>
                        <CardHeader>
                            <CardTitle>Terbaru dari jejak audit</CardTitle>
                            <CardDescription>Delapan catatan terakhir di seluruh platform.</CardDescription>
                            <CardAction>
                                <Button asChild variant="ghost" size="sm">
                                    <Link href="/superadmin/audit">Semua</Link>
                                </Button>
                            </CardAction>
                        </CardHeader>
                        <CardContent>
                            <Timeline events={recent} />
                        </CardContent>
                    </Card>
                </div>
            </div>
        </SuperadminLayout>
    );
}

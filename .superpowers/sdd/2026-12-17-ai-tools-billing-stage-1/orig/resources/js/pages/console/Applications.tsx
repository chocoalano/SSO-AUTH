import { Link, router } from '@inertiajs/react';
import { CircleAlert, Grid2x2, Link2, LoaderCircle, Wallet } from 'lucide-react';
import { useState } from 'react';

import { Confirm } from '@/components/confirm';
import { AppTile } from '@/components/console/app-tile';
import { rupiah } from '@/components/console/money';
import { Stat, Stats } from '@/components/console/stat';
import { Toolbar } from '@/components/console/toolbar';
import type { ConsoleShell } from '@/components/console/types';
import type { BusinessApp } from '@/components/landing/catalog';
import { groups } from '@/components/landing/catalog';
import { StatusBadge } from '@/components/status-badge';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter } from '@/components/ui/card';
import { Empty, EmptyHeader, EmptyTitle } from '@/components/ui/empty';
import { Switch } from '@/components/ui/switch';
import ConsoleLayout from '@/layouts/ConsoleLayout';
import { useAppName } from '@/hooks/use-app-name';

type Application = BusinessApp & {
    status: 'provisioning' | 'active' | 'failed' | null;
    error: string | null;
    price: number | null;
    unpaid: boolean;
    /** Absent for an application that has no way to ask for it. */
    managesAccess: boolean | null;
};

const badges = {
    provisioning: { label: 'Disiapkan', tone: 'warning' },
    active: { label: 'Aktif', tone: 'success' },
    failed: { label: 'Gagal', tone: 'danger' },
} as const;

export default function Applications({
    console,
    applications,
}: {
    console: ConsoleShell;
    applications: Application[];
}) {
    const appName = useAppName();
    const root = `/t/${console.tenant!.slug}/apps`;
    const [filter, setFilter] = useState('all');
    const [query, setQuery] = useState('');

    const active = applications.filter((app) => app.status === 'active');
    const preparing = applications.filter((app) => app.status === 'provisioning').length;
    const troubled = applications.filter((app) => app.status === 'failed' || app.unpaid).length;
    const needle = query.trim().toLowerCase();
    const shown = applications.filter(
        (app) =>
            (filter === 'all' || (filter === 'installed') === (app.status !== null)) &&
            `${app.code} ${app.area} ${app.summary}`.toLowerCase().includes(needle),
    );
    const installed = applications.filter((app) => app.status !== null).length;

    return (
        <ConsoleLayout
            busy={preparing > 0}
            title="Aplikasi"
            subtitle={`Aplikasi yang aktif bisa dimasuki anggota tenant lewat akun ${appName} mereka.`}
        >
            <Stats>
                <Stat
                    label="Aktif"
                    value={active.length}
                    hint={`dari ${applications.length} di katalog`}
                    meter={(active.length / applications.length) * 100}
                    icon={Grid2x2}
                />
                <Stat
                    label="Sedang disiapkan"
                    value={preparing}
                    hint={preparing === 0 ? 'Tidak ada antrean' : 'Halaman ini diperbarui sendiri'}
                    icon={LoaderCircle}
                />
                <Stat
                    label="Perlu perhatian"
                    value={troubled}
                    hint={troubled === 0 ? 'Semua berjalan normal' : 'Gagal disiapkan atau belum dibayar'}
                    icon={CircleAlert}
                    tone={troubled === 0 ? 'default' : 'warning'}
                />
                {applications.some((app) => app.price !== null) && (
                    <Stat
                        label="Biaya per bulan"
                        value={rupiah(active.reduce((sum, app) => sum + (app.price ?? 0), 0))}
                        hint="Untuk aplikasi yang aktif"
                        icon={Wallet}
                    />
                )}
            </Stats>

            <div className="mt-6">
                <Toolbar
                    filters={[
                        { value: 'all', label: 'Semua', count: applications.length },
                        { value: 'installed', label: 'Terpasang', count: installed },
                        { value: 'available', label: 'Belum dipasang', count: applications.length - installed },
                    ]}
                    filter={filter}
                    onFilter={setFilter}
                    query={query}
                    onQuery={setQuery}
                    placeholder="Cari aplikasi atau fungsi"
                />
            </div>

            {shown.length === 0 && (
                <Empty className="mt-4 border bg-background">
                    <EmptyHeader>
                        <EmptyTitle>Tidak ada aplikasi yang cocok.</EmptyTitle>
                    </EmptyHeader>
                </Empty>
            )}

            {groups
                .filter((group) => shown.some((app) => app.group === group.key))
                .map((group) => (
                    <section key={group.key} className="mt-8">
                        <h2 className="font-semibold">{group.title}</h2>
                        <p className="text-sm text-muted-foreground">{group.note}</p>

                        <ul className="mt-4 grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                            {shown
                                .filter((app) => app.group === group.key)
                                .map((app) => {
                                    const neededBy = applications
                                        .filter((other) => other.requires.includes(app.code))
                                        .map((other) => other.code);

                                    return (
                                        <li key={app.code} data-app={app.code}>
                                            <Card
                                                className={`h-full gap-4 ${app.status === 'active' ? 'border-primary' : ''}`}
                                            >
                                                <CardContent className="flex-1">
                                                    <div className="flex items-center gap-3">
                                                        <AppTile code={app.code} />
                                                        <div className="min-w-0 flex-1">
                                                            <h3 className="font-semibold">{app.code}</h3>
                                                            <p className="text-sm text-muted-foreground">{app.area}</p>
                                                        </div>
                                                        {app.status && !app.unpaid && (
                                                            <StatusBadge tone={badges[app.status].tone}>
                                                                {badges[app.status].label}
                                                            </StatusBadge>
                                                        )}
                                                        {app.unpaid && (
                                                            <Badge asChild variant="destructive">
                                                                <Link
                                                                    href={`${root}/${app.code.toLowerCase()}/install-plan`}
                                                                >
                                                                    Perlu pembayaran
                                                                </Link>
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    <p className="mt-3 text-sm leading-relaxed">{app.summary}</p>
                                                    <dl className="mt-4 grid gap-1.5 text-xs">
                                                        <div className="flex gap-2">
                                                            <dt className="w-24 shrink-0 text-muted-foreground">
                                                                Prasyarat
                                                            </dt>
                                                            <dd className="font-medium">
                                                                {app.requires.join(', ') || 'Tidak ada'}
                                                            </dd>
                                                        </div>
                                                        {neededBy.length > 0 && (
                                                            <div className="flex gap-2">
                                                                <dt className="flex w-24 shrink-0 items-center gap-1 text-muted-foreground">
                                                                    <Link2 className="size-3" /> Dipakai
                                                                </dt>
                                                                <dd className="font-medium">
                                                                    {neededBy.length > 3
                                                                        ? `${neededBy.length} aplikasi lain`
                                                                        : neededBy.join(', ')}
                                                                </dd>
                                                            </div>
                                                        )}
                                                    </dl>
                                                    {console.canManage && app.managesAccess !== null && (
                                                        <label className="mt-4 flex items-start gap-3 rounded-lg border p-3 text-sm">
                                                            <span className="min-w-0 flex-1">
                                                                <span className="block font-medium">
                                                                    Izinkan {app.code} mengelola akses karyawan
                                                                </span>
                                                                <span className="mt-1 block text-muted-foreground">
                                                                    {app.code} bisa mengundang karyawan dan mencabut
                                                                    aksesnya tanpa lewat halaman Anggota.
                                                                </span>
                                                            </span>
                                                            <Switch
                                                                checked={app.managesAccess}
                                                                onCheckedChange={(enabled) =>
                                                                    router.put(
                                                                        `${root}/${app.code.toLowerCase()}/access-management`,
                                                                        { enabled },
                                                                        { preserveScroll: true },
                                                                    )
                                                                }
                                                            />
                                                        </label>
                                                    )}
                                                    {app.error && (
                                                        <p className="mt-3 text-sm text-destructive">
                                                            {app.error}{' '}
                                                            {console.canManage && (
                                                                <Button
                                                                    asChild
                                                                    variant="link"
                                                                    className="h-auto p-0 text-current underline"
                                                                >
                                                                    <Link
                                                                        href={`/t/${console.tenant!.slug}/provisioning`}
                                                                        method="post"
                                                                        as="button"
                                                                        preserveScroll
                                                                    >
                                                                        Coba lagi
                                                                    </Link>
                                                                </Button>
                                                            )}
                                                        </p>
                                                    )}
                                                </CardContent>
                                                <CardFooter className="min-h-14 justify-between gap-3 border-t [.border-t]:pt-4">
                                                    <span className="text-sm font-semibold">
                                                        {app.price !== null ? (
                                                            `${rupiah(app.price)} / bulan`
                                                        ) : (
                                                            <span className="font-normal text-muted-foreground">
                                                                {app.status === 'active'
                                                                    ? 'Terbuka untuk anggota'
                                                                    : 'Belum dipasang'}
                                                            </span>
                                                        )}
                                                    </span>
                                                    {console.canManage &&
                                                        (app.status ? (
                                                            <Confirm
                                                                title={`Nonaktifkan ${app.code}?`}
                                                                description="Anggota tidak bisa masuk lagi. Datanya tetap disimpan."
                                                                action="Ya, nonaktifkan"
                                                                onConfirm={() =>
                                                                    router.delete(`${root}/${app.code.toLowerCase()}`, {
                                                                        preserveScroll: true,
                                                                    })
                                                                }
                                                                trigger={
                                                                    <Button
                                                                        variant="ghost"
                                                                        size="sm"
                                                                        className="text-destructive"
                                                                    >
                                                                        Nonaktifkan
                                                                    </Button>
                                                                }
                                                            />
                                                        ) : (
                                                            <Button asChild size="sm">
                                                                <Link
                                                                    href={`${root}/${app.code.toLowerCase()}/install-plan`}
                                                                >
                                                                    Aktifkan
                                                                </Link>
                                                            </Button>
                                                        ))}
                                                </CardFooter>
                                            </Card>
                                        </li>
                                    );
                                })}
                        </ul>
                    </section>
                ))}
        </ConsoleLayout>
    );
}
